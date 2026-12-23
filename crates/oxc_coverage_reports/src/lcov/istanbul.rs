//! [`LcovDialect::Istanbul`](super::LcovDialect::Istanbul): the records of
//! `istanbul-reports` `lcovonly`, in the file order of `istanbul-lib-report`.

use std::io;
use std::path::Path;

use cow_utils::CowUtils as _;
use oxc_coverage_types::FileCoverage;

use super::{source_path, write_lines};
use crate::projection::{in_id_order, relative_source_path};
use crate::{NodeKind, ReportNode};

pub(super) fn write_report<W: io::Write>(
    root: &ReportNode,
    root_dir: &Path,
    out: &mut W,
) -> io::Result<()> {
    let mut files = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match &node.kind {
            NodeKind::Folder { children } => pending.extend(children),
            NodeKind::File { coverage } => files.push((node, coverage)),
        }
    }
    // The tree path comes from the map key, which `istanbul-lib-report` sorts
    // by. `SF:` comes from the `path` of the file, which can differ from it.
    files.sort_by_cached_key(|(node, _)| package_order_key(&node.relative_path));
    let mut root_dir = resolve_dot_segments(&root_dir.to_string_lossy());
    if root_dir.is_empty() {
        // An empty prefix matches each path, so an absolute path would stay absolute.
        root_dir.push('.');
    }
    for (node, coverage) in files {
        let path = resolve_dot_segments(&source_path(coverage, node, Path::new("")));
        write_file_record(out, coverage, &relative_source_path(&path, Path::new(&root_dir)))?;
    }
    Ok(())
}

/// Sort key of the `pkg` summarizer, the `istanbul-lib-report` default: files
/// are grouped by parent directory, directories and then files are compared as
/// JavaScript strings (UTF-16 code units).
fn package_order_key(path: &str) -> (Vec<u16>, Vec<u16>) {
    let normalized = path.cow_replace('\\', "/");
    let segments: Vec<&str> = normalized.split('/').filter(|segment| !segment.is_empty()).collect();
    let parent = segments[..segments.len().saturating_sub(1)].join("/");
    (parent.encode_utf16().collect(), segments.join("/").encode_utf16().collect())
}

/// `path` with `/` separators and without `.`, `..` and empty segments, as
/// `path.relative` of Node.js reads both of its arguments.
fn resolve_dot_segments(path: &str) -> String {
    let path = path.cow_replace('\\', "/");
    let absolute = path.starts_with('/');
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." if segments.last().is_some_and(|&last| last != "..") => {
                segments.pop();
            }
            ".." if absolute => {}
            _ => segments.push(segment),
        }
    }
    let joined = segments.join("/");
    if absolute { format!("/{joined}") } else { joined }
}

fn write_file_record<W: io::Write>(out: &mut W, file: &FileCoverage, sf: &str) -> io::Result<()> {
    writeln!(out, "TN:")?;
    writeln!(out, "SF:{sf}")?;
    write_functions(out, file)?;
    write_lines(out, file)?;
    write_branches(out, file)?;
    writeln!(out, "end_of_record")
}

/// `FN:` follows `fnMap` while `FNF:` and `FNH:` count the `f` counters.
fn write_functions<W: io::Write>(out: &mut W, file: &FileCoverage) -> io::Result<()> {
    let functions = in_id_order(&file.fn_map);
    for (_, entry) in &functions {
        writeln!(out, "FN:{},{}", entry.decl.start.line, entry.name)?;
    }
    writeln!(out, "FNF:{}", file.f.len())?;
    writeln!(out, "FNH:{}", file.f.values().filter(|&&hits| hits > 0).count())?;
    for (id, entry) in functions {
        match file.f.get(id) {
            Some(hits) => writeln!(out, "FNDA:{hits},{}", entry.name)?,
            None => writeln!(out, "FNDA:,{}", entry.name)?,
        }
    }
    Ok(())
}

/// `BRDA:` and the totals follow the `b` counters, not `branchMap`: a counter
/// without metadata counts towards `BRF:` but has no record.
fn write_branches<W: io::Write>(out: &mut W, file: &FileCoverage) -> io::Result<()> {
    let mut total = 0;
    let mut covered = 0;
    for (id, arms) in in_id_order(&file.b) {
        total += arms.len();
        covered += arms.iter().filter(|&&hits| hits > 0).count();
        let Some(entry) = file.branch_map.get(id) else {
            continue;
        };
        for (arm, hits) in arms.iter().enumerate() {
            writeln!(out, "BRDA:{},{id},{arm},{hits}", entry.loc.start.line)?;
        }
    }
    writeln!(out, "BRF:{total}")?;
    writeln!(out, "BRH:{covered}")
}
