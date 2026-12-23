//! Istanbul `getMapping` range semantics: starts resolve with
//! greatest-lower-bound, ends resolve to the next original segment or the end
//! of the original line.

use oxc_coverage_source_maps::{
    PositionRemapper, RangeEnds, RemapOptions, SourceMaps, remap_coverage,
};
use oxc_coverage_types::FileCoverage;
use srcmap_generator::SourceMapGenerator;

use crate::fixtures::{SRC_PATH, loc, single_statement_coverage, two_segment_map};

/// Original line the [`line_start_map`] fixture carries in `sourcesContent`,
/// 25 UTF-16 units long.
const CONTENT_LINE: &str = "const value = 1234567890;";

/// A map whose generated line `n` maps to column 0 of original line `n`, so
/// every statement end resolves through the end-of-line clamp rather than a
/// following segment.
fn line_start_map(lines: u32, include_sources_content: bool) -> serde_json::Value {
    let mut generator = SourceMapGenerator::new(Some("intermediate.js".to_string()));
    let source = generator.add_source(SRC_PATH);
    if include_sources_content {
        generator.set_source_content(source, vec![CONTENT_LINE; lines as usize].join("\n"));
    }
    for line in 0..lines {
        generator.add_mapping(line, 0, source, line, 0);
    }
    serde_json::from_str(&generator.to_json()).expect("generated source map is valid")
}

/// One statement per generated line, keyed by its zero-based line index.
fn line_per_statement_coverage(lines: u32, map: serde_json::Value) -> FileCoverage {
    let mut coverage = single_statement_coverage(map, 1, 0, 1, 3);
    for line in 1..lines {
        coverage.statement_map.insert(line.to_string(), loc(line + 1, 0, line + 1, 3));
        coverage.s.insert(line.to_string(), 1);
    }
    coverage
}

#[test]
fn get_mapping_widens_end_that_falls_between_segments() {
    // Generated end col 4 sits between segment starts 0 and 6. A direct lookup
    // snaps it backward to the previous segment (orig col 0); getMapping widens
    // it to the next original segment (orig col 10).
    let fc = single_statement_coverage(two_segment_map(true), 1, 0, 1, 4);
    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!((loc.start.line, loc.start.column), (1, 0), "start resolves to orig (1,0)");
    assert_eq!(
        (loc.end.line, loc.end.column),
        (1, 10),
        "end widens to the next original segment, not the truncated previous one",
    );
}

#[test]
fn get_mapping_balloons_one_char_span_to_enclosing_segment() {
    // A 1-char generated span (col 6..7) on the second segment. getMapping
    // resolves the start with greatest-lower-bound (orig col 10) and the end to
    // end-of-line (no segment follows), ballooning the marker to its enclosing
    // span rather than leaving a 1-char span.
    let fc = single_statement_coverage(two_segment_map(true), 1, 6, 1, 7);
    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!((loc.start.line, loc.start.column), (1, 10), "start snaps to enclosing segment");
    assert_eq!(loc.end.column, 32, "end balloons to the original line's UTF-16 length");
}

#[test]
fn get_mapping_clamps_end_of_line_from_sources_content() {
    // End col 20 is past the last segment with nothing after it: istanbul returns
    // column Infinity, which clamps to the original line's UTF-16 length (32).
    let fc = single_statement_coverage(two_segment_map(true), 1, 6, 1, 20);
    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!((loc.start.line, loc.start.column), (1, 10));
    assert_eq!(loc.end.column, 32, "Infinity end clamps to the line's UTF-16 length");
}

#[test]
fn get_mapping_end_of_line_without_content_falls_back_to_last_segment() {
    // Same map without sourcesContent: the Infinity end clamps to the rightmost
    // original column mapped on the line (10) instead of the true line length.
    let fc = single_statement_coverage(two_segment_map(false), 1, 0, 1, 20);
    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!((loc.start.line, loc.start.column), (1, 0));
    assert_eq!(
        loc.end.column, 10,
        "without sourcesContent the end clamps to the last mapped original column",
    );
}

#[test]
fn get_mapping_mappings_only_handles_sparse_huge_original_line() {
    let mut generator = SourceMapGenerator::new(Some("intermediate.js".to_string()));
    let source = generator.add_source(SRC_PATH);
    generator.add_mapping(0, 0, source, u32::MAX - 1, 17);
    let map = serde_json::from_str(&generator.to_json()).expect("generated source map is valid");
    let fc = single_statement_coverage(map, 1, 0, 1, 2);

    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!(loc.end.column, 17, "sparse mappings retain their greatest original column");
}

#[test]
fn get_mapping_rejects_original_column_at_u32_max() {
    // The second segment decodes to original column `u32::MAX`. The source map
    // decoder rejects a position that does not fit below `u32::MAX`, so the map
    // is invalid and neither mode remaps the coverage.
    let map = serde_json::from_str(
        r#"{"version":3,"sources":["src/app.ts"],"sourcesContent":["const x = 1;\n"],"names":[],"mappings":"AAAA,KAA+/////H"}"#,
    )
    .expect("source map is valid JSON");
    let fc = single_statement_coverage(map, 1, 0, 1, 6);

    assert!(
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new().with_drop_unmapped(true))
            .is_none(),
        "drop mode does not remap through an invalid map",
    );
    assert!(
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).is_none(),
        "default mode does not remap through an invalid map"
    );
}

#[test]
fn get_mapping_handles_original_column_below_u32_max() {
    // The end segment maps to the largest original column that the decoder
    // accepts. No segment follows it, so the end clamps to the line length.
    let mut generator = SourceMapGenerator::new(Some("intermediate.js".to_string()));
    let source = generator.add_source(SRC_PATH);
    generator.set_source_content(source, "const x = 1;\n".to_string());
    generator.add_mapping(0, 0, source, 0, 0);
    generator.add_mapping(0, 5, source, 0, u32::MAX - 1);
    let map = serde_json::from_str(&generator.to_json()).expect("generated source map is valid");
    let fc = single_statement_coverage(map, 1, 0, 1, 6);

    for options in [RemapOptions::new().with_drop_unmapped(true), RemapOptions::default()] {
        let remapped = remap_coverage(&fc, SourceMaps::Embedded, options)
            .expect("the largest valid column remaps");
        let loc = &remapped.statement_map["0"];
        assert_eq!((loc.start.line, loc.start.column), (1, 0), "start resolves to orig (1,0)");
        assert_eq!((loc.end.line, loc.end.column), (1, 12), "end clamps to the line length");
    }
}

#[test]
fn get_mapping_short_sources_content_falls_back_to_last_segment() {
    let mut generator = SourceMapGenerator::new(Some("intermediate.js".to_string()));
    let source = generator.add_source(SRC_PATH);
    generator.set_source_content(source, "only the first line".to_string());
    generator.add_mapping(0, 0, source, 1, 23);
    let map = serde_json::from_str(&generator.to_json()).expect("generated source map is valid");
    let fc = single_statement_coverage(map, 1, 0, 1, 2);

    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!(
        loc.end.column, 23,
        "a missing content line falls back to its greatest mapped original column"
    );
}

#[test]
fn get_mapping_degenerate_span_recomputes_end() {
    // A map whose generated line maps gen(0,0)->orig(0,0) and gen(0,2)->orig(0,5).
    // A backwards generated span (start col 2, end col 1) resolves to start
    // (1,5) and a Mapped end that also lands on (1,5): the degenerate-span guard
    // recomputes the end via LUB(genEnd) then steps one column left (col 4).
    let map: serde_json::Value = serde_json::from_str(&format!(
        r#"{{"version":3,"sources":["{SRC_PATH}"],"mappings":"AAAA,EAAK","names":[],"sourcesContent":["abcdefghij\n"]}}"#,
    ))
    .unwrap();
    let fc = single_statement_coverage(map, 1, 2, 1, 1);
    let remapped =
        remap_coverage(&fc, SourceMaps::Embedded, RemapOptions::new()).expect("remap succeeds");
    let loc = &remapped.statement_map["0"];
    assert_eq!((loc.start.line, loc.start.column), (1, 5), "start resolves to orig (1,5)");
    assert_eq!(
        (loc.end.line, loc.end.column),
        (1, 4),
        "degenerate guard recomputes end as LUB(genEnd) column minus one",
    );
}

#[test]
fn get_mapping_degenerate_span_without_a_next_segment_stays_a_separate_entry() {
    // On generated line 1, the end resolves to the start and no segment follows.
    // `istanbul-lib-source-maps` writes an end without a line for that statement.
    // The statement on line 2 has the same start and ends at the end of the line.
    let map: serde_json::Value = serde_json::from_str(&format!(
        r#"{{"version":3,"sources":["{SRC_PATH}"],"mappings":"AAAK,IAAL;AAAK","names":[],"sourcesContent":["abcdefghij\n"]}}"#,
    ))
    .unwrap();
    let mut fc = single_statement_coverage(map, 1, 0, 1, 8);
    fc.s.insert("0".to_string(), 7);
    fc.statement_map.insert("1".to_string(), loc(2, 0, 2, 8));
    fc.s.insert("1".to_string(), 0);
    let options = RemapOptions::new().with_drop_unmapped(true);
    let remapped = remap_coverage(&fc, SourceMaps::Embedded, options).expect("remap succeeds");
    let entries: Vec<_> = remapped
        .statement_map
        .iter()
        .map(|(id, loc)| (loc.start.column, loc.end.line, loc.end.column, remapped.s[id]))
        .collect();
    assert_eq!(entries, [(5, 1, 5, 7), (5, 1, 10, 0)]);
}

#[test]
fn end_of_line_clamp_resolves_every_line_from_sources_content() {
    let lines = 4;
    let coverage = line_per_statement_coverage(lines, line_start_map(lines, true));
    let remapped = remap_coverage(&coverage, SourceMaps::Embedded, RemapOptions::new())
        .expect("remap succeeds");

    for line in 0..lines {
        let statement = &remapped.statement_map[&line.to_string()];
        assert_eq!(
            (statement.end.line, statement.end.column),
            (line + 1, 25),
            "every line clamps to the UTF-16 length of its `sourcesContent` line",
        );
    }
}

#[test]
fn end_of_line_clamp_without_sources_content_uses_the_last_mapped_column() {
    let lines = 4;
    let coverage = line_per_statement_coverage(lines, line_start_map(lines, false));
    let remapped = remap_coverage(&coverage, SourceMaps::Embedded, RemapOptions::new())
        .expect("remap succeeds");

    for line in 0..lines {
        let statement = &remapped.statement_map[&line.to_string()];
        assert_eq!(
            (statement.end.line, statement.end.column),
            (line + 1, 0),
            "the only mapped original column on each line is 0",
        );
    }
}

/// The expected ends are the output of `@vitest/istanbul-lib-source-maps` 2.1
/// for the same map and ranges. It writes `null` for the column at the end of a
/// line, where this crate writes the length of the line.
#[test]
fn exact_range_ends_match_the_vitest_source_maps_library() {
    const CONTENT: &str = "const value = someFunction(1);           // tail";
    // Generated line 1: columns 0, 10 and 20 map to original columns 0, 10 and
    // 30. Generated line 2 has no mapping.
    let map = serde_json::json!({
        "version": 3,
        "sources": [SRC_PATH],
        "sourcesContent": [format!("{CONTENT}\n")],
        "names": [],
        "mappings": "AAAA,UAAU,UAAoB",
    });
    let end_of_line = u32::try_from(CONTENT.len()).expect("fixture fits in u32");
    let remapped_end = |range_ends, (start_line, start_col, end_line, end_col)| {
        let remapper =
            PositionRemapper::from_json(&map.to_string()).unwrap().with_range_ends(range_ends);
        let coverage = single_statement_coverage(
            serde_json::Value::Null,
            start_line,
            start_col,
            end_line,
            end_col,
        );
        let files = remapper
            .remap_coverage_to_map(&coverage, RemapOptions::new().with_drop_unmapped(true))
            .unwrap_or_default();
        let statement = files.get(SRC_PATH)?.statement_map.values().next()?;
        Some((statement.end.line, statement.end.column))
    };

    // (range, exact end, end at the next token)
    let cases = [
        ((1, 0, 1, 4), Some((1, 4)), Some((1, 10))),
        ((1, 0, 1, 15), Some((1, 30)), Some((1, 30))),
        ((1, 0, 1, 10), Some((1, 10)), Some((1, 10))),
        ((1, 10, 2, 3), Some((1, end_of_line)), None),
        // The search for the last mapped line does not visit each line up to this one.
        ((1, 10, u32::MAX, 3), Some((1, end_of_line)), None),
    ];
    for (range, exact, next_token) in cases {
        assert_eq!(remapped_end(RangeEnds::Exact, range), exact, "exact end of {range:?}");
        assert_eq!(remapped_end(RangeEnds::NextToken, range), next_token, "end of {range:?}");
    }
}

/// A range mapping also maps the lines after the last line of the map. The end
/// below is in `b.js`, but its original line does not fit in a `u32`. The search
/// for an earlier line must not select `a.js`.
#[test]
fn an_exact_end_after_a_range_mapping_that_overflows_has_no_mapping() {
    let map = serde_json::json!({
        "version": 3,
        "sources": ["a.js", "b.js"],
        "sourcesContent": ["abc", "a\nb\nc\ndd"],
        "names": [],
        "mappings": "AAAA;ACGC",
        "rangeMappings": ";A",
    });
    let remapper =
        PositionRemapper::from_json(&map.to_string()).unwrap().with_range_ends(RangeEnds::Exact);
    let coverage = single_statement_coverage(serde_json::Value::Null, 1, 0, u32::MAX, 3);
    let files = remapper
        .remap_coverage_to_map(&coverage, RemapOptions::new().with_drop_unmapped(true))
        .unwrap_or_default();
    assert!(files.values().all(|file| file.statement_map.is_empty()));
}

/// `ast-v8-to-istanbul` 1.1.1 gives this result for the same maps and ranges.
#[test]
fn exact_in_range_ends_match_ast_v8_to_istanbul() {
    let remap = |sources: &[&str], mappings: &str, coverage: serde_json::Value| {
        let map = serde_json::json!({
            "version": 3,
            "sources": sources,
            "sourcesContent": vec!["xxxxxxxxxx\nxxxxxxxxxx"; sources.len()],
            "names": [],
            "mappings": mappings,
        });
        PositionRemapper::from_json(&map.to_string())
            .unwrap()
            .with_range_ends(RangeEnds::ExactInRange)
            .remap_coverage_to_map(
                &serde_json::from_value(coverage).unwrap(),
                RemapOptions::new().with_drop_unmapped(true),
            )
            .unwrap_or_default()
    };
    let range = |line: u32, start: u32, end: u32| serde_json::json!({ "start": { "line": line, "column": start }, "end": { "line": line, "column": end } });

    // The branch starts in one source and ends in the other. One arm has a range.
    let files = remap(
        &["a.js", "b.js"],
        "ACAA;ADCA,QCDC,C",
        serde_json::json!({
            "path": "gen.js", "statementMap": {}, "s": {}, "fnMap": {}, "f": {},
            "branchMap": { "0": {
                "loc": range(2, 0, 11), "line": 2, "type": "cond-expr",
                "locations": [range(2, 4, 5), range(2, 8, 11)],
            } },
            "b": { "0": [0, 0] },
        }),
    );
    assert!(files.values().all(|file| file.branch_map.is_empty()), "{files:?}");

    // The start and the end map to one original position.
    let files = remap(
        &["a.js"],
        "AAAC,CAAD,KAAC",
        serde_json::json!({
            "path": "gen.js", "statementMap": { "0": range(1, 0, 6) }, "s": { "0": 1 },
            "fnMap": {}, "f": {}, "branchMap": {}, "b": {},
        }),
    );
    let statement = files.values().next().unwrap().statement_map.values().next().unwrap();
    assert_eq!((statement.start.line, statement.start.column), (1, 1));
    assert_eq!((statement.end.line, statement.end.column), (1, 1));
}
