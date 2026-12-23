//! `coverage-summary.json` reporter.
//!
//! Matches the istanbul-reports `json-summary` shape field for field:
//!
//! ```json
//! {
//!   "total":   { "lines": {...}, "statements": {...}, "functions": {...}, "branches": {...} },
//!   "path/a.js": { "lines": {...}, ... },
//!   "path/b.js": { "lines": {...}, ... }
//! }
//! ```
//!
//! Each per-metric object has `total`, `covered`, `skipped`, `pct`. `pct` is a
//! JSON number truncated to two decimal places, as istanbul-lib-coverage
//! computes it. For a map without files, each `pct` is the string `"Unknown"`.
//!
//! Output ordering is stable: `total` first, then files in alphabetical order
//! (via `BTreeMap`). Folder rollups are intentionally omitted; istanbul-reports
//! json-summary lists files only, not folders.
//!
//! The key of a file is its [`FileCoverage::path`][path]. When two files carry the
//! same path, the second one gets a number, for example `src/x.js (2)`, because a
//! JSON object with a repeated key loses a file when a consumer parses it. The
//! aggregate owns the key `total`, so a file with the path `total` gets the key
//! `total (2)`.
//!
//! [path]: oxc_coverage_types::FileCoverage::path

use std::collections::BTreeMap;
use std::io;

use serde::Serialize;

use crate::{CoverageSummary, Metric, NodeKind, ReportNode, Visitor, walk};

/// Key of the aggregate over all files.
const TOTAL_KEY: &str = "total";

/// Write a json-summary report to `out`.
///
/// The outer object is hand-assembled so `total` stays first: serializing a
/// `serde_json::Map` would sort it into alphabetical position, placing
/// `"src/a.js"` before `"total"`. Files follow in the order of their keys,
/// because the collector keeps them in a `BTreeMap`. The tree walk has another
/// order: it visits the folder `z/` before the file `a.js`.
///
/// # Errors
/// Returns [`io::Error`] if `out` fails to accept a write.
pub fn write<W: io::Write>(root: &ReportNode, out: &mut W) -> io::Result<()> {
    write_inner(root, false, out)
}

/// Write a pretty-printed json-summary report. Useful for snapshot tests and
/// human inspection; CI consumers should prefer [`write()`] for compactness.
///
/// # Errors
/// Returns [`io::Error`] if `out` fails to accept a write.
pub fn write_pretty<W: io::Write>(root: &ReportNode, out: &mut W) -> io::Result<()> {
    write_inner(root, true, out)
}

fn write_inner<W: io::Write>(root: &ReportNode, pretty: bool, out: &mut W) -> io::Result<()> {
    let total = if root.has_no_files() {
        SummaryOut::unknown(&root.summary)
    } else {
        SummaryOut::from(&root.summary)
    };
    let mut collector = FileCollector::default();
    walk(root, &mut collector).expect("FileCollector cannot fail");

    let total_bytes = serialize_summary(&total, pretty)?;
    if pretty {
        out.write_all(b"{\n  \"total\": ")?;
        write_indented(out, &total_bytes, 2)?;
        for (path, summary) in &collector.files {
            out.write_all(b",\n  ")?;
            serde_json::to_writer(&mut *out, path).map_err(io::Error::other)?;
            out.write_all(b": ")?;
            let bytes = serialize_summary(summary, true)?;
            write_indented(out, &bytes, 2)?;
        }
        out.write_all(b"\n}")?;
    } else {
        out.write_all(b"{\"total\":")?;
        out.write_all(&total_bytes)?;
        for (path, summary) in &collector.files {
            out.write_all(b",")?;
            serde_json::to_writer(&mut *out, path).map_err(io::Error::other)?;
            out.write_all(b":")?;
            let bytes = serialize_summary(summary, false)?;
            out.write_all(&bytes)?;
        }
        out.write_all(b"}")?;
    }
    Ok(())
}

fn serialize_summary(summary: &SummaryOut, pretty: bool) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    if pretty {
        serde_json::to_writer_pretty(&mut buf, summary).map_err(io::Error::other)?;
    } else {
        serde_json::to_writer(&mut buf, summary).map_err(io::Error::other)?;
    }
    Ok(buf)
}

fn write_indented<W: io::Write>(out: &mut W, bytes: &[u8], extra_indent: usize) -> io::Result<()> {
    let text = std::str::from_utf8(bytes).expect("serde_json emits valid UTF-8");
    let pad = " ".repeat(extra_indent);
    let mut first = true;
    for line in text.split('\n') {
        if !first {
            out.write_all(b"\n")?;
            out.write_all(pad.as_bytes())?;
        }
        first = false;
        out.write_all(line.as_bytes())?;
    }
    Ok(())
}

#[derive(Serialize)]
struct MetricOut {
    total: u32,
    covered: u32,
    skipped: u32,
    pct: Pct,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Pct {
    Known(f64),
    Unknown(&'static str),
}

impl From<Metric> for MetricOut {
    fn from(m: Metric) -> Self {
        Self { total: m.total, covered: m.covered, skipped: m.skipped, pct: Pct::Known(m.pct) }
    }
}

#[derive(Serialize)]
struct SummaryOut {
    lines: MetricOut,
    statements: MetricOut,
    functions: MetricOut,
    branches: MetricOut,
}

impl SummaryOut {
    fn unknown(s: &CoverageSummary) -> Self {
        let metric = |m: Metric| MetricOut { pct: Pct::Unknown("Unknown"), ..m.into() };
        Self {
            lines: metric(s.lines),
            statements: metric(s.statements),
            functions: metric(s.functions),
            branches: metric(s.branches),
        }
    }
}

impl From<&CoverageSummary> for SummaryOut {
    fn from(s: &CoverageSummary) -> Self {
        Self {
            lines: s.lines.into(),
            statements: s.statements.into(),
            functions: s.functions.into(),
            branches: s.branches.into(),
        }
    }
}

#[derive(Default)]
struct FileCollector {
    files: BTreeMap<String, SummaryOut>,
}

impl Visitor for FileCollector {
    fn on_detail(&mut self, node: &ReportNode) -> io::Result<()> {
        if let NodeKind::File { coverage } = &node.kind {
            let path = if coverage.path.is_empty() {
                node.relative_path.as_str()
            } else {
                coverage.path.as_str()
            };
            let mut key = path.to_owned();
            let mut ordinal = 2_u32;
            while key == TOTAL_KEY || self.files.contains_key(&key) {
                key = format!("{path} ({ordinal})");
                ordinal += 1;
            }
            self.files.insert(key, SummaryOut::from(&node.summary));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summarize;
    use oxc_coverage_types::parse_coverage_map;

    fn render(json: &str) -> String {
        let map = parse_coverage_map(json).unwrap();
        let root = summarize(&map);
        let mut buf = Vec::new();
        write(&root, &mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn pct_is_a_float_with_two_decimal_places() {
        // 1/3 statements covered should serialize as `33.33`, not an int and
        // not the full-precision `33.333333333333336`.
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},"1":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}},"2":{"start":{"line":3,"column":0},"end":{"line":3,"column":1}}},"fnMap":{},"branchMap":{},"s":{"0":1,"1":0,"2":0},"f":{},"b":{}}}"#;
        let out = render(json);
        assert!(out.contains("\"pct\":33.33"), "got: {out}");
        assert!(!out.contains("33.33333"));
    }

    #[test]
    fn only_a_map_without_files_has_an_unknown_percentage() {
        let pct = |json: &str| {
            let summary: serde_json::Value = serde_json::from_str(&render(json)).unwrap();
            ["lines", "statements", "functions", "branches"]
                .map(|metric| summary["total"][metric]["pct"].clone())
        };
        assert_eq!(pct("{}"), ["Unknown"; 4]);
        let file_without_code = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        assert_eq!(pct(file_without_code), [100.0; 4]);
    }

    #[test]
    fn total_appears_before_files() {
        let json = r#"{"src/a.js":{"path":"src/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/b.js":{"path":"src/b.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let out = render(json);
        let total_pos = out.find("\"total\"").unwrap();
        let a_pos = out.find("\"src/a.js\"").unwrap();
        let b_pos = out.find("\"src/b.js\"").unwrap();
        assert!(total_pos < a_pos && a_pos < b_pos);
    }

    #[test]
    fn files_with_one_recorded_path_keep_separate_entries() {
        let json = r#"{"/src/x.js":{"path":"src/x.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/x.js":{"path":"src/x.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let out = render(json);
        assert!(out.contains("\"src/x.js\":") && out.contains("\"src/x.js (2)\":"), "got: {out}");
    }

    #[test]
    fn a_file_named_total_does_not_replace_the_aggregate() {
        let json = r#"{"/total":{"path":"/total","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}}},"fnMap":{},"branchMap":{},"s":{"0":0},"f":{},"b":{}},"total":{"path":"total","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}}},"fnMap":{},"branchMap":{},"s":{"0":1},"f":{},"b":{}}}"#;
        let summary: serde_json::Value = serde_json::from_str(&render(json)).unwrap();
        assert_eq!(summary["total"]["lines"]["pct"], 50.0);
        assert_eq!(summary["/total"]["lines"]["pct"], 0.0);
        assert_eq!(summary["total (2)"]["lines"]["pct"], 100.0);
    }

    #[test]
    fn folders_are_not_included() {
        // Two files share `src/`; the tree builds a folder rollup, but
        // json-summary should only list files (matching istanbul-reports).
        let json = r#"{"src/a.js":{"path":"src/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/b.js":{"path":"src/b.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        assert!(!render(json).contains("\"src\":"));
    }
}
