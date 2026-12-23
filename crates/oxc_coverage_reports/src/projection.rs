//! The rules that read line hits and branch arms from the raw Istanbul
//! counters. The summary metrics and the lcov, cobertura and html reporters use
//! these functions, so they read a malformed counter array in one way.
//! [`CoverageSummary`](crate::CoverageSummary) states which map sets each total.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use cow_utils::CowUtils as _;
use oxc_coverage_types::{BranchEntry, FileCoverage};

/// Narrow a container length to the `u32` width Istanbul counters use.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a coverage map with u32::MAX entries cannot be held by the parser that produced it"
)]
pub fn count(len: usize) -> u32 {
    len as u32
}

/// The entries of `map` in the order that istanbul-reports writes them. It
/// enumerates a JavaScript object, which has its integer keys first, in
/// ascending order. The map itself is in string order, where `"10"` comes
/// before `"2"`.
///
/// The other keys, such as `"br_0"` or `"01"`, follow in string order. JavaScript
/// has them in insertion order, which the map does not keep.
pub fn in_id_order<T>(map: &BTreeMap<String, T>) -> Vec<(&String, &T)> {
    let mut entries: Vec<(&String, &T)> = map.iter().collect();
    entries.sort_by_key(|(id, _)| integer_key(id).unwrap_or(u32::MAX));
    entries
}

/// The value of `id` when JavaScript sees it as an integer key, so without a sign
/// or a leading zero.
fn integer_key(id: &str) -> Option<u32> {
    let is_canonical = id == "0" || id.starts_with(|first: char| matches!(first, '1'..='9'));
    is_canonical.then(|| id.parse().ok()).flatten()
}

/// Hit counts for `entry`, one per declared arm location.
///
/// The `b` array is authoritative only up to the arm count declared in
/// `branchMap`: a short array leaves the remaining arms at zero, and arms
/// beyond the declared locations are dropped. Reading the array length
/// instead would let a damaged coverage map change the branch denominator.
fn arm_hits<'a>(
    file: &'a FileCoverage,
    id: &str,
    entry: &BranchEntry,
) -> impl Iterator<Item = u32> + use<'a> {
    let stored = file.b.get(id).map(Vec::as_slice).unwrap_or_default();
    (0..entry.locations.len()).map(|index| stored.get(index).copied().unwrap_or(0))
}

/// The [`arm_hits`] of `entry` as a list.
pub fn aligned_branch_hits(file: &FileCoverage, id: &str, entry: &BranchEntry) -> Vec<u32> {
    arm_hits(file, id, entry).collect()
}

/// `(total_arms, covered_arms)` of one branch.
fn arm_counts(file: &FileCoverage, id: &str, entry: &BranchEntry) -> (u32, u32) {
    let covered = arm_hits(file, id, entry).filter(|&hits| hits > 0).count();
    (count(entry.locations.len()), count(covered))
}

/// `(total_arms, covered_arms)` across every branch in `file`.
pub fn branch_counts(file: &FileCoverage) -> (u32, u32) {
    file.branch_map.iter().fold((0, 0), |(total, covered), (id, entry)| {
        let (entry_total, entry_covered) = arm_counts(file, id, entry);
        (total + entry_total, covered + entry_covered)
    })
}

/// Hit counts keyed by the source line a statement starts on.
///
/// A line is covered when any statement starting on it ran, so overlapping
/// statements collapse to their maximum rather than their sum. The lines come
/// from the `s` counter map. Statements at the `line == 0` unknown-position
/// sentinel are skipped.
pub fn line_hits(file: &FileCoverage) -> BTreeMap<u32, u32> {
    let mut by_line: BTreeMap<u32, u32> = BTreeMap::new();
    for (id, &hits) in &file.s {
        let Some(loc) = file.statement_map.get(id) else {
            continue;
        };
        let line = loc.start.line;
        if line == 0 {
            continue;
        }
        by_line
            .entry(line)
            .and_modify(|existing| *existing = (*existing).max(hits))
            .or_insert(hits);
    }
    by_line
}

/// Source line that a branch and all its arms are reported on, or `0` when the
/// entry has no known position.
///
/// `istanbul-lib-source-maps` writes entries without `line`, so the start of
/// `loc` comes next, as in `getBranchCoverageByLine` of istanbul-lib-coverage.
/// The first arm with a known position is the last choice, for an entry with an
/// unknown `loc`.
pub fn branch_line(entry: &BranchEntry) -> u32 {
    [entry.line, entry.loc.start.line]
        .into_iter()
        .chain(entry.locations.iter().map(|arm| arm.start.line))
        .find(|&line| line > 0)
        .unwrap_or(0)
}

/// `(total_arms, covered_arms)` keyed by the source line a branch is
/// reported on.
///
/// Several branches can share a line (a chained ternary, a `switch` header),
/// so the arm counts sum per line. Branches at the `line == 0`
/// unknown-position sentinel are skipped: they belong to no source line.
pub fn branched_lines(file: &FileCoverage) -> BTreeMap<u32, (u32, u32)> {
    let mut out: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for (id, entry) in &file.branch_map {
        let line = branch_line(entry);
        if line == 0 {
            continue;
        }
        let (total, covered) = arm_counts(file, id, entry);
        let summary = out.entry(line).or_insert((0, 0));
        summary.0 += total;
        summary.1 += covered;
    }
    out
}

/// `path` relative to `root_dir` with `\` separators normalised to `/`.
///
/// A path that does not sit under `root_dir` is kept verbatim (minus the
/// separator normalisation): the reporters emit whatever the coverage map
/// recorded rather than inventing a relative path.
///
/// A relative `root_dir` such as `.` starts at the working directory when `path`
/// is absolute.
pub fn relative_source_path(path: &str, root_dir: &Path) -> String {
    let relative = Path::new(path)
        .strip_prefix(root_dir)
        .ok()
        .or_else(|| Path::new(path).strip_prefix(absolute_root(root_dir)?).ok())
        .map_or_else(|| path.to_owned(), |stripped| stripped.to_string_lossy().into());
    relative.cow_replace('\\', "/").into_owned()
}

/// `root_dir` as an absolute path without `..` segments. [`None`] for the file
/// system root: a WebAssembly host reports it as the working directory, and it is
/// a prefix of every path.
fn absolute_root(root_dir: &Path) -> Option<PathBuf> {
    let mut root = PathBuf::new();
    for component in std::path::absolute(root_dir).ok()?.components() {
        if component == Component::ParentDir {
            root.pop();
        } else {
            root.push(component);
        }
    }
    root.parent().is_some().then_some(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxc_coverage_types::parse_coverage_map;

    const BRANCH_FIXTURE: &str = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{"0":{"loc":{"start":{"line":1,"column":0},"end":{"line":1,"column":3}},"line":1,"type":"if","locations":[{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},{"start":{"line":1,"column":2},"end":{"line":1,"column":3}}]}},"s":{},"f":{},"b":{"0":[4,0,9]}}}"#;

    #[test]
    fn alignment_defaults_missing_arms_and_ignores_extra_arms() {
        let map = parse_coverage_map(BRANCH_FIXTURE).unwrap();
        let file = &map["a.js"];
        let entry = &file.branch_map["0"];
        assert_eq!(aligned_branch_hits(file, "0", entry), vec![4, 0]);
        assert_eq!(branch_counts(file), (2, 1));
    }

    #[test]
    fn a_branch_without_line_uses_the_start_of_its_location() {
        // The shape of istanbul-lib-source-maps: a ternary on line 7 with its
        // arms on lines 8 and 9, and no `line`.
        let json = r#"{"a.ts":{"path":"a.ts","statementMap":{},"fnMap":{},"branchMap":{"0":{"loc":{"start":{"line":7,"column":0},"end":{"line":9,"column":5}},"type":"cond-expr","locations":[{"start":{"line":8,"column":2},"end":{"line":8,"column":3}},{"start":{"line":9,"column":2},"end":{"line":9,"column":3}}]}},"s":{},"f":{},"b":{"0":[1,0]}}}"#;
        let map = parse_coverage_map(json).unwrap();
        assert_eq!(branched_lines(&map["a.ts"]), BTreeMap::from([(7, (2, 1))]));
    }

    #[test]
    fn a_branch_without_a_location_uses_the_first_known_arm() {
        let json = r#"{"a.ts":{"path":"a.ts","statementMap":{},"fnMap":{},"branchMap":{"0":{"loc":{"start":{},"end":{}},"type":"if","locations":[{"start":{},"end":{}},{"start":{"line":4,"column":2},"end":{"line":4,"column":3}}]}},"s":{},"f":{},"b":{"0":[1,0]}}}"#;
        let map = parse_coverage_map(json).unwrap();
        assert_eq!(branched_lines(&map["a.ts"]), BTreeMap::from([(4, (2, 1))]));
    }

    #[test]
    fn a_relative_root_dir_starts_at_the_working_directory() {
        let cwd = std::env::current_dir().unwrap();
        let path = cwd.join("src").join("a.js");
        let path = path.to_str().unwrap();
        assert_eq!(relative_source_path(path, Path::new(".")), "src/a.js");
        assert_eq!(relative_source_path(path, Path::new("lib/../src")), "a.js");
        assert_eq!(relative_source_path(path, &cwd.join("lib/..")), "src/a.js");
        assert_eq!(relative_source_path("src/a.js", Path::new(".")), "src/a.js");
        let verbatim = path.cow_replace('\\', "/");
        assert_eq!(relative_source_path(path, Path::new("lib")), verbatim);
        assert_eq!(relative_source_path(path, Path::new("")), verbatim);
    }

    #[test]
    fn line_hits_ignore_statement_map_entries_without_counters() {
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":5}},"1":{"start":{"line":7,"column":0},"end":{"line":7,"column":5}}},"fnMap":{},"branchMap":{},"s":{"0":3},"f":{},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        assert_eq!(line_hits(&map["a.js"]), BTreeMap::from([(1, 3)]));
    }
}
