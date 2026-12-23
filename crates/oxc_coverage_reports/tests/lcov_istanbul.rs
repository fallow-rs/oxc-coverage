//! `LcovDialect::Istanbul` against the output of `istanbul-reports` `lcovonly`
//! (fixtures from `scripts/generate-lcov-fixtures.mjs`), and its documented
//! differences from it.

use std::path::Path;

use oxc_coverage_reports::lcov::{LcovDialect, write_dialect};
use oxc_coverage_reports::summarize;
use oxc_coverage_types::{CoverageMap, parse_coverage_map};
use serde_json::Value;

fn render(map: &CoverageMap, root: &str) -> String {
    let mut out = Vec::new();
    write_dialect(&summarize(map), Path::new(root), LcovDialect::Istanbul, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn matches_istanbul_lcovonly() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lcov");
    let mut count = 0;
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path();
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let map: CoverageMap = serde_json::from_value(fixture["map"].clone()).unwrap();
        assert_eq!(
            render(&map, fixture["root"].as_str().unwrap()),
            fixture["lcov"].as_str().unwrap(),
            "{}",
            path.display()
        );
        count += 1;
    }
    assert_eq!(count, 10);
}

#[test]
fn documented_differences_from_lcovonly() {
    let map = parse_coverage_map(
        r#"{"/other/a.js":{"path":"/other/a.js",
            "statementMap":{"0":{"start":{},"end":{}}},
            "fnMap":{"x":{"name":"x","line":0,"decl":{"start":{},"end":{}},"loc":{"start":{},"end":{}}},
                     "2":{"name":"two","line":2,"decl":{"start":{"line":2,"column":0},"end":{}},"loc":{"start":{},"end":{}}}},
            "branchMap":{"0":{"loc":{"start":{},"end":{}},"type":"if","locations":[]}},
            "s":{"0":1},"f":{"x":1,"2":null},"b":{"0":[1]}}}"#,
    )
    .unwrap();
    assert_eq!(
        render(&map, "/project"),
        "TN:\nSF:/other/a.js\nFN:2,two\nFN:0,x\nFNF:2\nFNH:1\nFNDA:0,two\nFNDA:1,x\n\
         LF:0\nLH:0\nBRDA:0,0,0,1\nBRF:1\nBRH:1\nend_of_record\n"
    );
}

#[test]
fn a_relative_root_dir_starts_at_the_working_directory() {
    let path = std::env::current_dir().unwrap().join("src").join("a.js");
    let file = serde_json::json!({
        "path": path, "statementMap": {}, "fnMap": {}, "branchMap": {}, "s": {}, "f": {}, "b": {}
    });
    let map: CoverageMap = serde_json::from_value(serde_json::json!({ "a.js": file })).unwrap();
    for (root, expected) in
        [(".", "SF:src/a.js\n"), ("src/..", "SF:src/a.js\n"), ("src", "SF:a.js\n")]
    {
        let out = render(&map, root);
        assert!(out.contains(expected), "root {root}, got:\n{out}");
    }
}
