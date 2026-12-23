//! Exercises the `Format` runtime dispatcher: name parsing, and that
//! dispatching a format renders exactly what its own module writer does. The
//! reporters' own output is pinned by the snapshot tests.

mod common;

use common::TWO_FILE_MAP;
#[cfg(feature = "html")]
use oxc_coverage_reports::html::{self, HtmlOptions};
use oxc_coverage_reports::{Format, json_summary, lcov, summarize, text, text_summary};
use oxc_coverage_types::{parse_coverage_map, parse_coverage_map_validated};
use std::path::Path;

const NULL_INNER_PATH_MAP: &str = r#"{"canonical.js":{"path":null,"statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":33}}},"fnMap":{},"branchMap":{},"s":{"0":1},"f":{},"b":{}}}"#;

#[test]
fn parse_recognises_every_format_name() {
    assert_eq!(Format::parse("text"), Some(Format::Text));
    assert_eq!(Format::parse("text-summary"), Some(Format::TextSummary));
    assert_eq!(Format::parse("json-summary"), Some(Format::JsonSummary));
    assert_eq!(Format::parse("lcov"), Some(Format::Lcov));
    assert_eq!(Format::parse("cobertura"), Some(Format::Cobertura));

    // `html` is not a stream format in any feature configuration. Unknown
    // spellings must return `None`; the CLI relies on this to surface a
    // user-facing error rather than silently picking a default format.
    for name in ["html", "yaml", "xml", "clover", "", "TEXT"] {
        assert_eq!(Format::parse(name), None, "{name:?} is not a format name");
    }
}

#[test]
fn dispatch_matches_module_writers() {
    let map = parse_coverage_map(TWO_FILE_MAP).unwrap();
    let root = summarize(&map);

    let mut a = Vec::new();
    text::write(&root, &mut a).unwrap();
    let mut b = Vec::new();
    Format::Text.write(&root, Path::new(""), &mut b).unwrap();
    assert_eq!(a, b);

    let mut a = Vec::new();
    text_summary::write(&root, &mut a).unwrap();
    let mut b = Vec::new();
    Format::TextSummary.write(&root, Path::new(""), &mut b).unwrap();
    assert_eq!(a, b);

    let mut a = Vec::new();
    json_summary::write(&root, &mut a).unwrap();
    let mut b = Vec::new();
    Format::JsonSummary.write(&root, Path::new(""), &mut b).unwrap();
    assert_eq!(a, b);

    let mut a = Vec::new();
    lcov::write(&root, Path::new(""), &mut a).unwrap();
    let mut b = Vec::new();
    Format::Lcov.write(&root, Path::new(""), &mut b).unwrap();
    assert_eq!(a, b);
}

#[test]
fn validated_path_identity_reaches_every_report_surface() {
    let map = parse_coverage_map_validated(NULL_INNER_PATH_MAP).unwrap();
    assert_eq!(map["canonical.js"].path, "canonical.js");

    let root = summarize(&map);
    let leaf = &root.children()[0];
    assert_eq!(leaf.relative_path, "canonical.js");

    let mut output = Vec::new();
    Format::JsonSummary.write(&root, Path::new(""), &mut output).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains(r#""canonical.js""#));

    let mut output = Vec::new();
    Format::Lcov.write(&root, Path::new(""), &mut output).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains("SF:canonical.js\n"));

    let mut output = Vec::new();
    Format::Cobertura.write(&root, Path::new(""), &mut output).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains("filename=\"canonical.js\""));

    #[cfg(feature = "html")]
    {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("canonical.js"), "globalThis.canonicalMarker = 1;\n")
            .unwrap();
        let output_dir = dir.path().join("html");
        html::write(&map, dir.path(), &output_dir, &HtmlOptions::default()).unwrap();
        let detail = std::fs::read_to_string(output_dir.join("canonical.js.html")).unwrap();
        assert!(detail.contains("canonical.js"));
        assert!(detail.contains("canonicalMarker"));
    }
}

#[cfg(feature = "html")]
#[test]
fn html_options_rejects_invalid_thresholds() {
    for value in [f64::NAN, f64::INFINITY, -1.0, 101.0] {
        assert!(HtmlOptions::new(value).is_err(), "should reject {value}");
    }
}
