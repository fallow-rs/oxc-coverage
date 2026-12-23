//! LCOV `tracefile` reporter.
//!
//! [`write()`] produces the same record layout as istanbul-reports' `lcovonly` output:
//! one `SF:`/`end_of_record` block per file, with `FN:`/`FNDA:`/`FNF:`/`FNH:`
//! for function coverage, `DA:`/`LF:`/`LH:` for line coverage, and
//! `BRDA:`/`BRF:`/`BRH:` for branch coverage. [`write_dialect`] with
//! [`LcovDialect::Istanbul`] writes the output of `lcovonly` itself instead.
//!
//! Compatibility constraints of the default dialect:
//!
//! - `SF:` paths are relative to a caller-supplied `root_dir` (the `--root` CLI
//!   flag, defaulting to the cwd). Absolute paths break Codecov self-hosted
//!   runners; consumers expect repo-relative paths.
//! - `BRDA:<line>,<block>,<branch>,<taken>` sets `<block>` from the
//!   [`BranchEntry`][be] map key (the istanbul branch ID), not the line number.
//!   Putting every arm in `block=0` makes Codecov merge branches across
//!   unrelated `if` statements that share a line.
//! - Both `DA:` (line hits) AND `BRDA:` (branch hits) are emitted. Coveralls
//!   ignores `BRDA:` entirely and reports 0% branch coverage if a tracefile
//!   ships branches but no lines.
//! - `FN:` / `FNDA:` names are stripped of surrounding parens, so
//!   `(anonymous_0)` becomes `anonymous_0`. Codecov's function-coverage parser
//!   rejects names containing parens.
//! - When a branch's block was never entered (the sum of all arm counts is
//!   zero), every arm emits `-` for `<taken>` rather than `0`. `0` means
//!   "block entered, arm not taken", which is nonsensical for an `if` whose
//!   condition never evaluated.
//!
//! The emitter never panics on coverage data; missing or malformed entries are
//! treated as zero hits.
//!
//! [be]: oxc_coverage_types::BranchEntry

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use cow_utils::CowUtils as _;
use oxc_coverage_types::{FileCoverage, FnEntry};

use crate::projection::{branch_line, in_id_order, relative_source_path};
use crate::{NodeKind, ReportNode, Visitor, walk};

/// Which LCOV dialect [`write_dialect`] writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum LcovDialect {
    /// The dialect of [`write()`], described in the [module documentation](self).
    #[default]
    Default,
    /// What `istanbul-reports` `lcovonly` writes: function names as they are,
    /// `BRDA:` on the line of the branch's `loc` with the counts of `b` (`0`,
    /// never `-`), ids in numeric order, and files in the order of the `pkg`
    /// summarizer of `istanbul-lib-report` (by parent directory, then by the
    /// path of the map key).
    ///
    /// Intentional differences from `lcovonly`:
    ///
    /// - `SF:` always uses `/`, and a file outside `root_dir` keeps its path
    ///   instead of becoming `../`.
    /// - A relative `path` is not resolved against the working directory. A
    ///   relative `root_dir` is, unless it names the file system root.
    /// - The comparison of `path` with `root_dir` is case-sensitive, also on
    ///   Windows. Only the drive letter ignores case there.
    /// - A line break in a `path` becomes `_`.
    /// - The parser clamps a count to the range of [`u32`], so a negative count is
    ///   `0` and a count above [`u32::MAX`] is `u32::MAX`.
    /// - The order of the records can differ when two map keys normalize to one
    ///   path (`/project//a.js` and `/project/a.js`), when a map key has a `.`
    ///   segment, when a POSIX file name contains `\`, or when the map keys are
    ///   on more than one Windows drive.
    /// - A `null` counter is stored as `0`. `DA:`, `FNDA:` and `BRDA:` print
    ///   `0` where `lcovonly` leaves the count empty.
    /// - An unknown line is stored as `0`. `FN:` and `BRDA:` print `0`, and a
    ///   statement on line `0` has no `DA:` record.
    /// - Ids that are not canonical 32-bit integers (`01`, `+1`, `x`) come
    ///   after the integers in string order, because a coverage map does not keep
    ///   their insertion order.
    /// - A `b` counter without `branchMap` entry is skipped without a warning.
    Istanbul,
}

/// Write an LCOV report to `out`. `root_dir` is used to relativize `SF:` paths.
///
/// # Errors
/// Returns [`io::Error`] if `out` fails to accept a write.
pub fn write<W: io::Write>(root: &ReportNode, root_dir: &Path, out: &mut W) -> io::Result<()> {
    let mut emitter = LcovEmitter { out, root_dir };
    walk(root, &mut emitter)
}

/// Write an LCOV report in the given dialect. `root_dir` is used to relativize
/// `SF:` paths.
///
/// ```
/// use std::path::Path;
///
/// use oxc_coverage_reports::lcov::{LcovDialect, write_dialect};
/// use oxc_coverage_reports::summarize;
///
/// let map = oxc_coverage_types::parse_coverage_map(
///     r#"{"/repo/a.js":{"path":"/repo/a.js","statementMap":{},"branchMap":{},
///         "fnMap":{"0":{"name":"(anonymous_0)","line":1,
///             "decl":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},
///             "loc":{"start":{"line":1,"column":2},"end":{"line":1,"column":9}}}},
///         "s":{},"f":{"0":1},"b":{}}}"#,
/// )?;
/// let mut out = Vec::new();
/// write_dialect(&summarize(&map), Path::new("/repo"), LcovDialect::Istanbul, &mut out)?;
/// assert!(String::from_utf8(out)?.contains("SF:a.js\nFN:1,(anonymous_0)\n"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// Returns [`io::Error`] if `out` fails to accept a write.
pub fn write_dialect<W: io::Write>(
    root: &ReportNode,
    root_dir: &Path,
    dialect: LcovDialect,
    out: &mut W,
) -> io::Result<()> {
    match dialect {
        LcovDialect::Default => write(root, root_dir, out),
        LcovDialect::Istanbul => istanbul::write_report(root, root_dir, out),
    }
}

struct LcovEmitter<'a, W: io::Write> {
    out: &'a mut W,
    root_dir: &'a Path,
}

impl<W: io::Write> Visitor for LcovEmitter<'_, W> {
    fn on_detail(&mut self, node: &ReportNode) -> io::Result<()> {
        if let NodeKind::File { coverage } = &node.kind {
            write_file_record(self.out, coverage, node, self.root_dir)?;
        }
        Ok(())
    }
}

fn write_file_record<W: io::Write>(
    out: &mut W,
    file: &FileCoverage,
    node: &ReportNode,
    root_dir: &Path,
) -> io::Result<()> {
    let sf = source_path(file, node, root_dir);
    writeln!(out, "TN:")?;
    writeln!(out, "SF:{sf}")?;

    write_functions(out, file)?;
    write_lines(out, file)?;
    write_branches(out, file)?;

    writeln!(out, "end_of_record")?;
    Ok(())
}

fn source_path(file: &FileCoverage, node: &ReportNode, root_dir: &Path) -> String {
    let raw = if file.path.is_empty() { node.relative_path.as_str() } else { file.path.as_str() };
    // LCOV has no escape syntax, and a line break ends the record.
    relative_source_path(raw, root_dir).cow_replace(&['\r', '\n'][..], "_").into_owned()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "istanbul counters are u32 on the wire, so a function count that does not fit is already outside the format"
)]
fn write_functions<W: io::Write>(out: &mut W, file: &FileCoverage) -> io::Result<()> {
    // istanbul-reports/lib/lcovonly emits FN x N, then FNF / FNH, then FNDA x N.
    // Codecov, Coveralls and genhtml accept any order; matching the reference
    // implementation keeps a diff against its output minimal.
    let entries: Vec<(&FnEntry, u32)> = in_id_order(&file.fn_map)
        .into_iter()
        .map(|(id, entry)| (entry, file.f.get(id).copied().unwrap_or(0)))
        .collect();

    let total = entries.len() as u32;
    let hit = entries.iter().filter(|(_, count)| *count > 0).count() as u32;

    for (entry, _count) in &entries {
        writeln!(out, "FN:{},{}", entry.decl.start.line, sanitize_fn_name(&entry.name))?;
    }
    writeln!(out, "FNF:{total}")?;
    writeln!(out, "FNH:{hit}")?;
    for (entry, count) in &entries {
        writeln!(out, "FNDA:{},{}", count, sanitize_fn_name(&entry.name))?;
    }
    Ok(())
}

fn sanitize_fn_name(name: &str) -> String {
    // Strip exactly one matched outer pair of parens. `trim_*_matches` would
    // eat every leading `(` and trailing `)` and could mangle names like
    // `(<anonymous>)` into `<anonymous>`, leaving angle brackets that some
    // LCOV parsers treat as delimiters.
    let stripped = name.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(name);
    if stripped.is_empty() {
        return "anonymous".to_owned();
    }
    // Replace residual parens (asymmetric inputs like `(` alone, or names
    // containing internal parens from minified output) with `_`; lcov 2.x's
    // genhtml treats `(` and `)` as delimiters in FN: records. A line
    // break in the name, as in `{ "a\nb"() {} }`, ends the record.
    stripped.cow_replace(&['(', ')', '\r', '\n'][..], "_").into_owned()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "istanbul counters are u32 on the wire, so a line count that does not fit is already outside the format"
)]
fn write_lines<W: io::Write>(out: &mut W, file: &FileCoverage) -> io::Result<()> {
    let by_line = crate::projection::line_hits(file);

    let total = by_line.len() as u32;
    let hit = by_line.values().filter(|&&v| v > 0).count() as u32;
    for (line, count) in &by_line {
        writeln!(out, "DA:{line},{count}")?;
    }
    writeln!(out, "LF:{total}")?;
    writeln!(out, "LH:{hit}")?;
    Ok(())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "istanbul counters are u32 on the wire, so a branch index that does not fit is already outside the format"
)]
fn write_branches<W: io::Write>(out: &mut W, file: &FileCoverage) -> io::Result<()> {
    let mut total: u32 = 0;
    let mut hit: u32 = 0;
    // The `block` field of `BRDA:` must be a stable per-file discriminator so
    // Codecov does not merge unrelated branches on the same line. Istanbul
    // ids are numeric strings, which keeps the diff against istanbul-reports
    // small. If any id is non-numeric or two strings parse to the same number,
    // use iteration indexes for the whole file so blocks cannot collide.
    let branches = in_id_order(&file.branch_map);
    let numeric_blocks: Option<Vec<u32>> =
        branches.iter().map(|(id, _)| id.parse::<u32>().ok()).collect();
    let numeric_blocks = numeric_blocks
        .filter(|blocks| blocks.iter().copied().collect::<BTreeSet<_>>().len() == blocks.len());
    for (block_idx, (id, entry)) in branches.into_iter().enumerate() {
        let block = numeric_blocks
            .as_ref()
            .and_then(|blocks| blocks.get(block_idx))
            .copied()
            .unwrap_or(block_idx as u32);
        let arms = crate::projection::aligned_branch_hits(file, id, entry);
        let line = branch_line(entry);
        let block_entered = arms.iter().any(|&c| c > 0);
        for (idx, count) in arms.iter().enumerate() {
            total += 1;
            if *count > 0 {
                hit += 1;
            }
            let taken: String = if block_entered { count.to_string() } else { "-".to_owned() };
            writeln!(out, "BRDA:{line},{block},{idx},{taken}")?;
        }
    }
    writeln!(out, "BRF:{total}")?;
    writeln!(out, "BRH:{hit}")?;
    Ok(())
}

mod istanbul;

#[cfg(test)]
mod tests;
