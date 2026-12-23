//! Build a [`ReportNode`] tree from a coverage map.
//!
//! The tree is rooted at the longest path prefix shared by every file. Folders
//! nest below it, each leaf is a file, and every folder's summary is the merge
//! of its children's.
//!
//! Both `/` and `\` are separators, as in the source paths of the lcov and
//! cobertura reporters. Istanbul tools on Windows write keys with `\`.
//!
//! A path is the list of its segments without the empty and the `.` segments, so
//! two keys such as `/src/x.js` and `./src/x.js` can give the same path. Each key
//! still gets its own leaf: see [`summarize`] for the names of these leaves.

use std::collections::BTreeMap;

use oxc_coverage_types::{CoverageMap, FileCoverage};

use crate::summary::CoverageSummary;
use crate::tree::{NodeKind, ReportNode};

/// Name of the leaf for a key without a path segment, such as `""` or `"/"`.
const UNNAMED: &str = "(unnamed)";

/// Build a folder/file tree from a flat [`CoverageMap`].
///
/// Every key of `map` becomes one leaf and counts in the totals. When several
/// keys normalize to one path, the first key in map order keeps the plain name.
/// The others get a number: `/src/x.js` shows as `x.js`, and `src/x.js` shows as
/// `x.js (2)`. The number skips a name that another file or subfolder of the
/// folder owns. So `relative_path` is unique among the files of the tree. The
/// [`FileCoverage::path`] of each leaf stays as recorded. A key without a path
/// segment shows as `(unnamed)`.
///
/// The returned root has `name = ""` and `relative_path = ""`, and each
/// [`FileCoverage`] is cloned into its leaf node. An empty input yields a
/// childless root whose metrics are all zero-total, so `pct = 100.0`. Only
/// the Cobertura reporter writes that value. The other reporters show that the
/// percentage is not known, because nothing was measured.
pub fn summarize(map: &CoverageMap) -> ReportNode {
    if map.is_empty() {
        return ReportNode {
            name: String::new(),
            relative_path: String::new(),
            summary: CoverageSummary::default(),
            kind: NodeKind::Folder { children: Vec::new() },
        };
    }

    let paths: Vec<Vec<&str>> = map.keys().map(|key| split_path(key)).collect();
    let prefix_len = common_prefix_len(&paths);

    let mut root = FolderBuilder::default();
    for (segments, file) in paths.iter().zip(map.values()) {
        insert(&mut root, &segments[prefix_len..], file);
    }

    build_node(String::new(), String::new(), root)
}

/// Segments of `path` that name a folder or a file, or `..`. The result has at
/// least one segment.
fn split_path(path: &str) -> Vec<&str> {
    let segments: Vec<&str> = path.split(['/', '\\']).filter(|s| !matches!(*s, "" | ".")).collect();
    if segments.is_empty() { vec![UNNAMED] } else { segments }
}

/// Number of leading folder segments that all `paths` share.
///
/// The shortest path sets the limit, so each path keeps its leaf segment. The
/// first path is not always the shortest: `/a/b/x.js` sorts before `a/b`.
fn common_prefix_len(paths: &[Vec<&str>]) -> usize {
    let Some(first) = paths.first() else {
        return 0;
    };
    let max_prefix = paths.iter().map(Vec::len).min().unwrap_or(0).saturating_sub(1);
    (0..max_prefix)
        .take_while(|&index| paths.iter().all(|path| path[index] == first[index]))
        .count()
}

#[derive(Default)]
struct FolderBuilder<'a> {
    subfolders: BTreeMap<String, FolderBuilder<'a>>,
    /// Files by leaf name. Keys that normalize to one path share an entry, in
    /// map order.
    files: BTreeMap<String, Vec<&'a FileCoverage>>,
}

fn insert<'a>(root: &mut FolderBuilder<'a>, segments: &[&str], file: &'a FileCoverage) {
    let (leaf, folders) =
        segments.split_last().expect("the common prefix excludes the leaf segment of every path");
    let mut folder = root;
    for name in folders {
        folder = folder.subfolders.entry((*name).to_owned()).or_default();
    }
    folder.files.entry((*leaf).to_owned()).or_default().push(file);
}

/// Give each file of one folder its own name, in the order of the names. A
/// numbered name never equals the name of another file or of a subfolder.
fn name_files<'a>(
    mut files: BTreeMap<String, Vec<&'a FileCoverage>>,
    subfolders: &BTreeMap<String, FolderBuilder<'a>>,
) -> Vec<(String, &'a FileCoverage)> {
    let mut named = Vec::with_capacity(files.len());
    let mut has_numbered_name = false;
    while let Some((name, coverages)) = files.pop_first() {
        let mut coverages = coverages.into_iter();
        let first = coverages.next().expect("a leaf name has at least one file");
        let mut ordinals = 2_u32..;
        for coverage in coverages {
            // A numbered name sorts after `name`, so a file that owns it is
            // still in `files`.
            let unique = ordinals
                .by_ref()
                .map(|ordinal| format!("{name} ({ordinal})"))
                .find(|candidate| {
                    !files.contains_key(candidate) && !subfolders.contains_key(candidate)
                })
                .expect("a finite folder leaves a number free");
            named.push((unique, coverage));
            has_numbered_name = true;
        }
        named.push((name, first));
    }
    // `files` gives the plain names in order. Only a numbered name breaks it.
    if has_numbered_name {
        named.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    }
    named
}

fn join(parent: &str, segment: &str) -> String {
    if parent.is_empty() { segment.to_owned() } else { format!("{parent}/{segment}") }
}

fn build_node(name: String, rel: String, folder: FolderBuilder<'_>) -> ReportNode {
    let mut children: Vec<ReportNode> =
        Vec::with_capacity(folder.subfolders.len() + folder.files.len());
    let mut summary = CoverageSummary::default();
    let files = name_files(folder.files, &folder.subfolders);

    for (sub_name, sub_folder) in folder.subfolders {
        let sub_rel = join(&rel, &sub_name);
        let child = build_node(sub_name, sub_rel, sub_folder);
        summary.merge(&child.summary);
        children.push(child);
    }
    for (file_name, coverage) in files {
        let file_rel = join(&rel, &file_name);
        let file_summary = CoverageSummary::from_file(coverage);
        summary.merge(&file_summary);
        children.push(ReportNode {
            name: file_name,
            relative_path: file_rel,
            summary: file_summary,
            kind: NodeKind::File { coverage: Box::new(coverage.clone()) },
        });
    }

    ReportNode { name, relative_path: rel, summary, kind: NodeKind::Folder { children } }
}

#[cfg(test)]
mod tests {
    use oxc_coverage_types::parse_coverage_map;

    use super::*;

    fn empty_file(path: &str, hit: bool) -> String {
        let s_val = u32::from(hit);
        format!(
            r#"{{"path":"{path}","statementMap":{{"0":{{"start":{{"line":1,"column":0}},"end":{{"line":1,"column":1}}}}}},"fnMap":{{}},"branchMap":{{}},"s":{{"0":{s_val}}},"f":{{}},"b":{{}}}}"#
        )
    }

    #[test]
    fn empty_map_returns_empty_root() {
        let map: CoverageMap = BTreeMap::new();
        let root = summarize(&map);
        assert!(root.is_folder());
        assert!(root.children().is_empty());
        assert_eq!(root.summary.statements.total, 0);
        assert_eq!(root.summary.statements.pct, 100.0);
    }

    #[test]
    fn single_file_has_no_extra_folder_wrapper() {
        let json = format!("{{\"a.js\":{}}}", empty_file("a.js", true));
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        assert_eq!(root.children().len(), 1);
        let leaf = &root.children()[0];
        assert_eq!(leaf.name, "a.js");
        assert_eq!(leaf.relative_path, "a.js");
        assert!(leaf.is_file());
    }

    #[test]
    fn shared_prefix_is_stripped() {
        let json = format!(
            "{{\"src/a.js\":{},\"src/b.js\":{}}}",
            empty_file("src/a.js", true),
            empty_file("src/b.js", false)
        );
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        let names: Vec<_> = root.children().iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["a.js", "b.js"]);
        assert_eq!(root.summary.statements.total, 2);
        assert_eq!(root.summary.statements.covered, 1);
        assert_eq!(root.summary.statements.pct, 50.0);
    }

    #[test]
    fn divergent_paths_build_subfolders() {
        let json = format!(
            "{{\"src/a/x.js\":{},\"src/b/y.js\":{}}}",
            empty_file("src/a/x.js", true),
            empty_file("src/b/y.js", true)
        );
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        let names: Vec<_> = root.children().iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b"]);
        assert!(root.children().iter().all(ReportNode::is_folder));
        for child in root.children() {
            assert_eq!(child.children().len(), 1);
            assert!(child.children()[0].is_file());
        }
    }

    #[test]
    fn rollup_sums_across_subfolders() {
        let json = format!(
            "{{\"src/a/x.js\":{},\"src/b/y.js\":{}}}",
            empty_file("src/a/x.js", true),
            empty_file("src/b/y.js", false)
        );
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        assert_eq!(root.summary.statements, crate::Metric::new(2, 1));
    }

    /// Relative path, coverage path, and covered statements of each file.
    fn leaves(node: &ReportNode) -> Vec<(&str, &str, u32)> {
        node.file_coverage().map_or_else(
            || node.children().iter().flat_map(leaves).collect(),
            |coverage| {
                vec![(
                    node.relative_path.as_str(),
                    coverage.path.as_str(),
                    node.summary.statements.covered,
                )]
            },
        )
    }

    #[test]
    fn keys_with_one_normalized_path_stay_separate_files() {
        let paths = ["/a/x.js", "a//x.js", "a/x.js", "a/x.js (2)", "a/x.js (3)/z.js", "b/y.js"];
        let entries: Vec<String> = paths
            .iter()
            .map(|path| format!("\"{path}\":{}", empty_file(path, path.starts_with("a//"))))
            .collect();
        let map = parse_coverage_map(&format!("{{{}}}", entries.join(","))).unwrap();
        let root = summarize(&map);
        assert_eq!(
            leaves(&root),
            [
                ("a/x.js (3)/z.js", "a/x.js (3)/z.js", 0),
                ("a/x.js", "/a/x.js", 0),
                ("a/x.js (2)", "a/x.js (2)", 0),
                ("a/x.js (4)", "a//x.js", 1),
                ("a/x.js (5)", "a/x.js", 0),
                ("b/y.js", "b/y.js", 0),
            ]
        );
        assert_eq!(root.summary.lines, crate::Metric::new(6, 1));
    }

    #[test]
    fn a_path_shorter_than_the_first_one_keeps_its_leaf() {
        let json = format!(
            "{{\"/a/b/x.js\":{},\"a/b\":{}}}",
            empty_file("/a/b/x.js", false),
            empty_file("a/b", true)
        );
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        assert_eq!(leaves(&root), [("b/x.js", "/a/b/x.js", 0), ("b", "a/b", 1)]);
        assert_eq!(root.summary.lines, crate::Metric::new(2, 1));
    }

    #[test]
    fn backslashes_and_dot_segments_build_the_same_tree_as_plain_paths() {
        let paths = [r"C:\\p\\src\\a.js", r"C:\\p\\.\\lib\\b.js", "C:/p/src/a.js"];
        let entries: Vec<String> =
            paths.iter().map(|path| format!("\"{path}\":{}", empty_file(path, true))).collect();
        let map = parse_coverage_map(&format!("{{{}}}", entries.join(","))).unwrap();
        let root = summarize(&map);
        assert_eq!(
            leaves(&root),
            [
                ("lib/b.js", r"C:\p\.\lib\b.js", 1),
                ("src/a.js", "C:/p/src/a.js", 1),
                ("src/a.js (2)", r"C:\p\src\a.js", 1),
            ]
        );
    }

    #[test]
    fn keys_without_a_path_segment_count_in_the_totals() {
        let json = format!("{{\"\":{},\"/\":{}}}", empty_file("", false), empty_file("/", true));
        let map = parse_coverage_map(&json).unwrap();
        let root = summarize(&map);
        assert_eq!(leaves(&root), [("(unnamed)", "", 0), ("(unnamed) (2)", "/", 1)]);
        assert_eq!(root.summary.lines, crate::Metric::new(2, 1));
    }
}
