//! The single-file and coverage-map remap entry points, plus the loader
//! fallback for entries with no embedded `inputSourceMap`.

use std::collections::BTreeMap;

use oxc_coverage_source_maps::{
    PositionRemapper, RemapOptions, SourceMapStore, SourceMaps, remap_coverage, remap_coverage_map,
};
use oxc_coverage_types::{Location, Position};

use crate::fixtures::{
    SRC_PATH, full_shape_file_coverage, identity_three_line_map, single_statement_coverage,
};

#[test]
fn empty_single_source_coverage_still_remaps() {
    let mut empty = full_shape_file_coverage(Some(identity_three_line_map(None)));
    empty.statement_map.clear();
    empty.fn_map.clear();
    empty.branch_map.clear();
    empty.s.clear();
    empty.f.clear();
    empty.b.clear();
    assert!(
        remap_coverage(&empty, SourceMaps::Embedded, RemapOptions::new()).is_some(),
        "empty single-source coverage still remaps"
    );
}

#[test]
fn fully_pruned_single_source_coverage_returns_its_source_file() {
    let fully_unmapped = single_statement_coverage(identity_three_line_map(None), 4, 0, 4, 5);
    let remapped = remap_coverage(
        &fully_unmapped,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("fully pruned single-source coverage still returns its source file");
    assert!(remapped.statement_map.is_empty());
    assert!(remapped.s.is_empty());
}

#[test]
fn remap_coverage_rewrites_fn_and_branch_entries() {
    let fc = full_shape_file_coverage(Some(identity_three_line_map(None)));
    let remapped = remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new())
        .expect("identity remap succeeds");

    assert_eq!(remapped.path, SRC_PATH);
    assert!(remapped.input_source_map.is_none(), "consumed map is cleared");

    let fn0 = remapped.fn_map.get("0").expect("fnMap entry survives remap");
    assert_eq!(fn0.loc.start.line, 2, "function loc keeps its original line");
    assert_eq!(fn0.line, 2, "FnEntry.line tracks loc.start.line after remap");
    assert_eq!(fn0.decl.start.line, 2);

    let br0 = remapped.branch_map.get("0").expect("branchMap entry survives remap");
    assert_eq!(br0.loc.start.line, 3, "branch loc keeps its original line");
    assert_eq!(br0.line, 3, "BranchEntry.line tracks loc.start.line after remap");
    assert_eq!(br0.locations.len(), 2, "both arm locations survive");
    assert_eq!(br0.locations[0].start.line, 3, "arm 0 maps back to line 3");
}

#[test]
fn loader_fallback_supplies_external_source_map_and_prefers_embedded() {
    let mut fc = full_shape_file_coverage(None);
    fc.path = "intermediate.js".to_string();
    let map_json = identity_three_line_map(None).to_string();

    let remapped = remap_coverage(
        &fc,
        SourceMaps::Loader(&|path| {
            assert_eq!(path, "intermediate.js", "loader is called with FileCoverage.path");
            Some(map_json.clone())
        }),
        RemapOptions::new(),
    )
    .expect("loader-supplied map should drive a successful remap");
    assert_eq!(remapped.path, SRC_PATH);

    let embedded = full_shape_file_coverage(Some(identity_three_line_map(None)));
    let from_embedded = remap_coverage(
        &embedded,
        SourceMaps::Loader(&|_| panic!("loader must not run for embedded map")),
        RemapOptions::new(),
    )
    .expect("embedded map takes precedence over loader");
    assert_eq!(from_embedded.path, SRC_PATH);
}

#[test]
fn loader_returning_none_falls_back_to_none() {
    let fc = full_shape_file_coverage(None);
    assert!(
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).is_none(),
        "no embedded map and no loader means no remap"
    );
    assert!(
        remap_coverage(&fc, SourceMaps::Loader(&|_| None), RemapOptions::new()).is_none(),
        "loader that yields None must not invent a map",
    );
}

#[test]
fn remap_coverage_map_remaps_embedded_and_loader_entries_and_preserves_unmapped() {
    let with_map = full_shape_file_coverage(Some(identity_three_line_map(None)));
    let mut via_loader = full_shape_file_coverage(None);
    via_loader.path = "loader-only.js".to_string();
    let without_map = full_shape_file_coverage(None);

    let mut loader_map = identity_three_line_map(None);
    loader_map["sources"] = serde_json::json!(["src/from-loader.ts"]);
    let loader_map_json = loader_map.to_string();

    let mut coverage_map = BTreeMap::new();
    coverage_map.insert("with-map.js".to_string(), with_map);
    coverage_map.insert("loader-only.js".to_string(), via_loader);
    coverage_map.insert("no-map.js".to_string(), without_map);

    let out = remap_coverage_map(
        &coverage_map,
        SourceMaps::Loader(&|path| (path == "loader-only.js").then(|| loader_map_json.clone())),
        RemapOptions::new(),
    );

    assert!(out.contains_key(SRC_PATH), "embedded-map entry is rekeyed by source path");
    assert!(
        out.contains_key("src/from-loader.ts"),
        "loader-supplied entry is rekeyed by its original source path",
    );
    assert!(!out.contains_key("loader-only.js"), "remapped loader entry drops generated key");
    assert!(
        out.contains_key("no-map.js"),
        "entry without a source map and no loader fallback passes through unchanged",
    );
}

#[test]
fn empty_sources_array_blocks_remap() {
    for raw in [
        r#"{"version":3,"sources":[""],"mappings":"","names":[]}"#,
        r#"{"version":3,"sources":[],"mappings":"","names":[]}"#,
    ] {
        let empty_sources: serde_json::Value = serde_json::from_str(raw).unwrap();
        let fc = full_shape_file_coverage(Some(empty_sources));
        assert!(
            remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).is_none(),
            "unusable `sources` ({raw}) should bail rather than invent a path",
        );
    }
}

#[test]
fn source_root_joins_with_and_without_trailing_separator() {
    for root in ["dist", "dist/"] {
        let map = identity_three_line_map(Some(root));
        let fc = full_shape_file_coverage(Some(map));
        let remapped =
            remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
        assert_eq!(remapped.path, format!("dist/{SRC_PATH}"), "sourceRoot={root:?}");
    }
}

#[test]
fn remap_skips_positions_with_unknown_line() {
    // A `Position { line: 0, column: _ }` signals "unknown" in Istanbul; the
    // remap helper must leave those untouched rather than feed `-1` into the
    // source-map lookup.
    let mut fc = full_shape_file_coverage(Some(identity_three_line_map(None)));
    fc.statement_map.insert(
        "blank".to_string(),
        Location { start: Position { line: 0, column: 0 }, end: Position { line: 0, column: 0 } },
    );
    fc.s.insert("blank".to_string(), 0);

    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let blank = &remapped.statement_map["blank"];
    assert_eq!(blank.start.line, 0, "unknown line stays unknown");
    assert_eq!(blank.end.line, 0);
}

#[test]
fn dot_sources_resolve_against_the_generated_file() {
    let path_of = |generated: &str, source: &str, root: Option<&str>| {
        let mut map = identity_three_line_map(None);
        map["sources"] = serde_json::json!([source]);
        map["sourceRoot"] = serde_json::json!(root);
        let mut fc = full_shape_file_coverage(Some(map));
        fc.path = generated.to_string();
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds").path
    };
    for (generated, source, root, expected) in [
        ("/r/a/dist/i.js", "../src/i.ts", None, "/r/a/src/i.ts"),
        ("/r/a/dist/i.js", "./i.ts", None, "/r/a/dist/i.ts"),
        ("/r/a/dist/i.js", "i.ts", Some("../src/./x/.."), "/r/a/src/i.ts"),
        ("/i.js", "../../src/i.ts", None, "/src/i.ts"),
        ("dist/i.js", "../../src/i.ts", None, "../src/i.ts"),
        ("./dist/i.js", "../../src/i.ts", None, "../src/i.ts"),
        ("i.js", "../src/i.ts", None, "../src/i.ts"),
        (r"C:\r\dist\i.js", "../src/i.ts", None, r"C:\r\src\i.ts"),
        (r"C:\i.js", "../src/i.ts", None, r"C:\src\i.ts"),
        (r"C:\r\dist\i.js", r"..\src\i.ts", None, r"C:\r\src\i.ts"),
        (r"\\nas\share\dist\i.js", "../../i.ts", None, r"\\nas\share\i.ts"),
        ("https://a.example/dist/i.js", "../../i.ts", None, "https://a.example/i.ts"),
        ("file:///r/dist/i.js", "../i.ts", None, "file:///r/i.ts"),
        ("./dist/i.js", "../src/i.ts", None, "src/i.ts"),
        ("/r/dist/i.js", "src/i.ts", None, "src/i.ts"),
        ("/r/dist/i.js", "webpack://p/./i.ts", None, "webpack://p/./i.ts"),
        ("/r/dist/i.js", "../src/i.ts", Some("/r/dist"), "/r/src/i.ts"),
        ("/r/dist/i.js", "./i.ts", Some("/r/src/"), "/r/src/i.ts"),
        (r"C:\r\dist\i.js", "../src/i.ts", Some(r"C:\r\dist"), r"C:\r\src\i.ts"),
        ("/r/dist/i.js", "../i.ts", Some(r"\\host\share\a"), r"\\host\share\i.ts"),
        ("/r/dist/i.js", "../i.ts", Some("webpack://p/a"), "webpack://p/a/../i.ts"),
        ("/r/dist/i.js", "../i.ts", Some("//host/share"), "//host/share/../i.ts"),
    ] {
        assert_eq!(path_of(generated, source, root), expected, "{generated} {source} {root:?}");
    }
}

#[test]
fn equal_dot_sources_of_two_directories_stay_separate_files() {
    let mut coverage_map = BTreeMap::new();
    for path in ["/r/a/dist/i.js", "/r/b/dist/i.js"] {
        let mut map = identity_three_line_map(None);
        map["sources"] = serde_json::json!(["../src/i.ts"]);
        let mut fc = full_shape_file_coverage(Some(map));
        fc.path = path.to_string();
        coverage_map.insert(path.to_string(), fc);
    }
    let out = remap_coverage_map(&coverage_map, SourceMaps::Embedded, RemapOptions::new());
    assert_eq!(out.keys().collect::<Vec<_>>(), ["/r/a/src/i.ts", "/r/b/src/i.ts"]);
}

#[test]
fn source_maps_with_unusable_names_still_remap() {
    // `@jridgewell/trace-mapping` reads each of these maps. The remap does not
    // use the names.
    for (names, mappings) in [("[]", "AAEAA"), ("null", "AAEA"), ("[null]", "AAEAA")] {
        let json = format!(
            r#"{{"version":3,"sources":["{SRC_PATH}"],"names":{names},"mappings":"{mappings}"}}"#
        );
        let map: serde_json::Value = serde_json::from_str(&json).unwrap();
        let mut store = SourceMapStore::new();
        store.add_map_json("intermediate.js", &json);
        let embedded = full_shape_file_coverage(Some(map));
        let bare = full_shape_file_coverage(None);
        for (coverage, source_maps) in
            [(&embedded, SourceMaps::Embedded), (&bare, SourceMaps::Store(&store))]
        {
            let remapped = remap_coverage(coverage, source_maps, RemapOptions::new())
                .unwrap_or_else(|| panic!("names {names} must not reject the map"));
            assert_eq!(remapped.path, SRC_PATH);
            assert_eq!(remapped.statement_map["0"].start.line, 3, "names {names}");
        }
        assert!(PositionRemapper::from_json(&json).is_some(), "names {names}");
    }
}
