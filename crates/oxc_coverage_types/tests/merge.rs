//! `merge_coverage_map` against `@vitest/istanbul-lib-coverage` 2.1.1
//! (`createCoverageMap().merge(a); merge(b)`), with the inputs both in-process
//! (`Infinity` end columns) and read back from JSON (`null`).

use std::path::Path;

use oxc_coverage_types::{
    MergeableCoverageMap, UnknownColumns, merge_coverage_map, parse_coverage_map,
};
use serde_json::Value;

#[test]
fn matches_istanbul_lib_coverage() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/merge");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let flavor = match fixture["flavor"].as_str().unwrap() {
            "infinity" => UnknownColumns::Infinity,
            "null" => UnknownColumns::Null,
            other => panic!("unknown flavor {other:?} in {}", path.display()),
        };
        let a: MergeableCoverageMap = serde_json::from_value(fixture["a"].clone()).unwrap();
        let b: MergeableCoverageMap = serde_json::from_value(fixture["b"].clone()).unwrap();
        let mut merged = MergeableCoverageMap::default();
        merge_coverage_map(&mut merged, &a, flavor);
        merge_coverage_map(&mut merged, &b, flavor);
        assert_eq!(
            serde_json::to_value(&merged).unwrap(),
            fixture["expected"],
            "{}",
            path.display()
        );
        // `bT` is part of the comparison above; check the fixture carries it.
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.starts_with("exact-keys") {
            assert_eq!(fixture["expected"]["/src/a.ts"]["bT"], serde_json::json!({"0": [5, 7]}));
        }
        if name.starts_with("branch-totals-renumbered") {
            assert_eq!(fixture["expected"]["/src/a.ts"]["bT"]["2"], serde_json::json!([23]));
        }
        count += 1;
    }
    assert_eq!(count, 9);
}

#[test]
fn unknown_column_is_written_as_null() {
    let json = r#"{"/a.js":{"path":"/a.js","statementMap":{"0":{"start":{"line":3,"column":4},"end":{"line":5,"column":null}},"1":{"start":{"line":6,"column":0},"end":{"line":7}}},"fnMap":{},"branchMap":{},"s":{"0":1,"1":1},"f":{},"b":{}}}"#;
    let map: MergeableCoverageMap = serde_json::from_str(json).unwrap();
    let written = serde_json::to_string(&map).unwrap();
    assert!(written.contains(r#""end":{"line":5,"column":null}"#), "{written}");
    assert!(written.contains(r#""end":{"line":7,"column":null}"#), "{written}");
    let plain = map.into_coverage_map();
    assert_eq!(plain["/a.js"].statement_map["0"].end.column, 0);
    assert_eq!(plain["/a.js"].statement_map["0"].start.column, 4);
}

#[test]
fn known_columns_are_written_as_coverage_map_writes_them() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/merge");
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("exact-keys.null.json")).unwrap())
            .unwrap();
    let json = serde_json::to_string(&fixture["a"]).unwrap();
    let wrapper: MergeableCoverageMap = serde_json::from_str(&json).unwrap();
    let plain = parse_coverage_map(&json).unwrap();
    assert_eq!(serde_json::to_string(&wrapper).unwrap(), serde_json::to_string(&plain).unwrap());
}

#[test]
fn merge_drops_the_function_overlay_it_renumbers() {
    let json = r#"{"/a.js":{"path":"/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{},"x_fallow_functionMap":{"0":{"id":"fallow:fn:00000000","name":"f","path":"/a.js","decl":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},"loc":{"start":{"line":1,"column":2},"end":{"line":2,"column":1}}}}}}"#;
    let mut target: MergeableCoverageMap = serde_json::from_str(json).unwrap();
    let incoming = target.clone();
    merge_coverage_map(&mut target, &incoming, UnknownColumns::Null);
    assert!(target.into_coverage_map()["/a.js"].x_fallow_function_map.is_none());
}

#[test]
fn text_that_looks_like_an_unknown_column_is_not_rewritten() {
    // An id named `column` with the count `u32::MAX`, and an `inputSourceMap`
    // holding the same text, must come back as they went in.
    let json = r#"{"/a.js":{"path":"/a.js","statementMap":{"column":{"start":{"line":3,"column":4},"end":{"line":5,"column":null}}},"fnMap":{},"branchMap":{},"s":{"column":4294967295},"f":{},"b":{},"inputSourceMap":{"column":4294967295,"mappings":"column"}}}"#;
    let map: MergeableCoverageMap = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&map).unwrap(), json);
}

#[test]
fn statement_id_named_start_keeps_unknown_end_column() {
    let a: MergeableCoverageMap = serde_json::from_str(
        r#"{"/a.js":{"path":"/a.js","statementMap":{"start":{"start":{"line":1,"column":0},"end":{"line":1,"column":null}}},"fnMap":{},"branchMap":{},"s":{"start":2},"f":{},"b":{}}}"#,
    )
    .unwrap();
    let b: MergeableCoverageMap = serde_json::from_str(
        r#"{"/a.js":{"path":"/a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":10}}},"fnMap":{},"branchMap":{},"s":{"0":5},"f":{},"b":{}}}"#,
    )
    .unwrap();
    let mut merged = MergeableCoverageMap::default();
    merge_coverage_map(&mut merged, &a, UnknownColumns::Null);
    merge_coverage_map(&mut merged, &b, UnknownColumns::Null);
    let plain = merged.into_coverage_map();
    assert_eq!(plain["/a.js"].s.len(), 1);
    assert_eq!(plain["/a.js"].s["0"], 7);
}

#[test]
fn a_column_above_the_u32_range_is_not_an_unknown_column() {
    let parse = |column: &str, hits: u32| -> MergeableCoverageMap {
        serde_json::from_str(&format!(
            r#"{{"/a.js":{{"path":"/a.js","statementMap":{{"0":{{"start":{{"line":1,"column":0}},"end":{{"line":1,"column":{column}}}}}}},"fnMap":{{}},"branchMap":{{}},"s":{{"0":{hits}}},"f":{{}},"b":{{}}}}}}"#,
        ))
        .unwrap()
    };
    let mut merged = parse("5000000000", 2);
    merge_coverage_map(&mut merged, &parse("7", 3), UnknownColumns::Null);
    // The first statement contains the second one, so the second one adds its hits.
    let hits: Vec<u32> = merged.into_coverage_map()["/a.js"].s.values().copied().collect();
    assert_eq!(hits, [2, 5]);
}

#[test]
fn anonymous_u64_max_collision_does_not_panic() {
    let a: MergeableCoverageMap = serde_json::from_str(
        r#"{"/a.js":{"path":"/a.js","statementMap":{},"fnMap":{"0":{"name":"(anonymous_18446744073709551615)","line":1,"decl":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},"loc":{"start":{"line":1,"column":2},"end":{"line":1,"column":9}}}},"branchMap":{},"s":{},"f":{"0":1},"b":{}}}"#,
    )
    .unwrap();
    let b: MergeableCoverageMap = serde_json::from_str(
        r#"{"/a.js":{"path":"/a.js","statementMap":{},"fnMap":{"0":{"name":"(anonymous_18446744073709551615)","line":2,"decl":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}},"loc":{"start":{"line":2,"column":2},"end":{"line":2,"column":9}}}},"branchMap":{},"s":{},"f":{"0":1},"b":{}}}"#,
    )
    .unwrap();
    let mut merged = MergeableCoverageMap::default();
    merge_coverage_map(&mut merged, &a, UnknownColumns::Null);
    merge_coverage_map(&mut merged, &b, UnknownColumns::Null);
    let plain = merged.into_coverage_map();
    assert_eq!(plain["/a.js"].fn_map["0"].name, "(anonymous_18446744073709551615)");
    assert_eq!(plain["/a.js"].fn_map["1"].name, "(anonymous_18446744073709551615)_2");
}
