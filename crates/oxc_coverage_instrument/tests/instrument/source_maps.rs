//! Integration tests for eager `InstrumentOptions::compose_input_source_map`
//! composition and its parity with deferred remapping. Deferred `remap_coverage`
//! and `SourceMapStore` behavior is tested in `oxc_coverage_source_maps`.

use std::collections::{BTreeMap, BTreeSet};

use oxc_coverage_instrument::{
    CompatProfile, FileCoverage, InstrumentOptions, RemapOptions, SourceMapStore, SourceMaps,
    instrument, remap_coverage, remap_coverage_map,
};

/// Three-line TypeScript file post type-strip, with an identity-line source map
/// back to `src/app.ts`: `(intermediate JS, input source map JSON)`.
fn three_line_inputs() -> (String, String) {
    let original_ts = "const x: number = 1;\nconst y: number = 2;\nconst z: number = 3;\n";
    let intermediate_js = "const x = 1;\nconst y = 2;\nconst z = 3;\n";
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA;AACA;AACA","names":[]}}"#,
    );
    (intermediate_js.to_string(), input_sm)
}

// Eager composition: `InstrumentOptions::compose_input_source_map` folds the
// embedded `inputSourceMap` into the coverage map at instrument time instead
// of leaving it for a downstream `remap_coverage` / `remapCoverageMap`.

#[test]
fn compose_input_source_map_rewrites_path_and_positions() {
    let (intermediate, input_sm) = three_line_inputs();
    let opts = InstrumentOptions {
        input_source_map: Some(input_sm),
        compose_input_source_map: true,
        ..InstrumentOptions::default()
    };
    let result = instrument(&intermediate, "intermediate.js", &opts).unwrap();

    // Path and positions are already in the original source, and no input map
    // is left embedded (the composition consumed it).
    assert_eq!(result.coverage_map.path, "src/app.ts");
    assert!(
        result.coverage_map.input_source_map.is_none(),
        "eager compose clears the consumed inputSourceMap"
    );
    let mut lines: Vec<u32> =
        result.coverage_map.statement_map.values().map(|loc| loc.start.line).collect();
    lines.sort_unstable();
    assert_eq!(lines, vec![1, 2, 3], "statementMap lines after eager compose");
}

#[test]
fn compose_input_source_map_equals_instrument_then_remap() {
    // Eager compose must be bit-for-bit equal to instrument-without-compose
    // followed by `remap_coverage` with `drop_unmapped: true`: the
    // eager path drops unmapped positions unconditionally, because there is no
    // later remap opportunity. Given that, `remapCoverageMap` on an eager
    // result is a no-op. Every position in `three_line_inputs` maps cleanly, so
    // nothing is dropped here; the drop itself is exercised by
    // `compose_input_source_map_drops_unmapped_positions` below. The
    // single-file remap keeps the caller's ids and does not fold entries that
    // land on one original location, so inputs where spans collapse compare
    // against `remap_coverage_map` instead; see the
    // `compose_merges_*` tests below.
    let (intermediate, input_sm) = three_line_inputs();

    let eager = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let lazy_instrumented = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions { input_source_map: Some(input_sm), ..InstrumentOptions::default() },
    )
    .unwrap();
    let lazy = remap_coverage(
        &lazy_instrumented.coverage_map,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("lazy remap succeeds");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map).unwrap(),
        serde_json::to_value(&lazy).unwrap(),
        "eager compose must equal instrument-then-remap with drop_unmapped"
    );
}

/// Source map with one `getMapping` segment per line, at column 0 onto the
/// same original line. Every span on a line then resolves to that line's full
/// token range, so distinct generated spans collapse onto one original
/// location.
fn line_anchored_map(lines: usize, source_content: &str) -> String {
    let mappings =
        (0..lines).map(|i| if i == 0 { "AAAA" } else { "AACA" }).collect::<Vec<_>>().join(";");
    format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{source_content:?}],"mappings":"{mappings}","names":[]}}"#,
    )
}

/// Line-anchored map where only the listed 1-based generated lines carry a
/// segment (at column 0), each mapping to a consecutive original line; unlisted
/// lines are unmapped, so any span on them fails `getMapping`. This is the
/// shape that lets an umbrella span two mapped lines while the arm lines
/// between them do not remap.
fn line_anchored_partial_map(
    mapped_lines: &[usize],
    total_lines: usize,
    source_content: &str,
) -> String {
    let mut first = true;
    let mappings = (1..=total_lines)
        .map(|line| {
            if mapped_lines.contains(&line) {
                let segment = if first { "AAAA" } else { "AACA" };
                first = false;
                segment
            } else {
                ""
            }
        })
        .collect::<Vec<_>>()
        .join(";");
    format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{source_content:?}],"mappings":"{mappings}","names":[]}}"#,
    )
}

/// Eager compose and the canonicalizing remap (`remapCoverageMap` with
/// `dropUnmapped`) for `generated` under `input_sm`. `None` when the lazy remap
/// drops every entry so no `src/app.ts` output survives.
fn eager_and_lazy_for_map(
    generated: &str,
    input_sm: String,
) -> (oxc_coverage_instrument::InstrumentResult, Option<FileCoverage>) {
    let eager = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let lazy_instrumented = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions { input_source_map: Some(input_sm), ..InstrumentOptions::default() },
    )
    .unwrap();
    let mut map = BTreeMap::new();
    map.insert("mod.ts".to_string(), lazy_instrumented.coverage_map);
    let mut lazy = remap_coverage_map(
        &map,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    );
    (eager, lazy.remove("src/app.ts"))
}

/// Eager compose and canonicalizing remap (`remapCoverageMap` with
/// `dropUnmapped`) for the same source under a fully line-anchored map, where
/// every generated line maps and distinct spans on a line collapse onto one
/// original range.
fn eager_and_canonical_lazy(
    generated: &str,
) -> (oxc_coverage_instrument::InstrumentResult, FileCoverage) {
    let input_sm = line_anchored_map(generated.lines().count(), generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    (eager, lazy.expect("lazy remap lands on the original path"))
}

#[test]
fn compose_merges_statements_collapsing_to_one_original_location() {
    // The declaration statement and the arrow's expression-body statement sit
    // on one generated line whose only mapping segment is at column 0, so
    // `getMapping` widens both to the same original range. The canonicalizing
    // remap folds such entries into one; the eager gate must hand both the
    // same counter id so the baked map matches that fold and the emitted
    // counters stay consistent with it.
    let generated = "const pick = (x) => (x > 0 ? 'pos' : 'neg');\nglobalThis.r = pick(1);\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.statement_map).unwrap(),
        serde_json::to_value(&lazy.statement_map).unwrap(),
        "eager statementMap must equal the canonicalizing remap"
    );
    // Both collapsed statements bump the shared slot, and no emitted counter
    // references an id the map does not carry.
    assert!(eager.code.contains(".s[0]"), "shared statement counter is emitted");
    assert!(!eager.code.contains(".s[2]"), "collapsed statements must not claim a third id");
}

#[test]
fn compose_merges_functions_collapsing_to_one_original_decl() {
    // Two arrows whose declarations widen to the same original range. The
    // canonicalizing remap folds functions by remapped `decl`, so the eager
    // gate must give the second arrow the first one's counter id.
    let generated = "const f = () => 1, g = () => 2;\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.fn_map).unwrap(),
        serde_json::to_value(&lazy.fn_map).unwrap(),
        "eager fnMap must equal the canonicalizing remap"
    );
    assert_eq!(eager.code.matches(".f[0]").count(), 2, "both arrows bump the shared counter");
    assert!(!eager.code.contains(".f[1]"), "collapsed functions must not claim a second id");
}

#[test]
fn compose_merges_branches_collapsing_to_one_arm_vector() {
    // The #193 repro: two ternaries on one line whose only mapping segment sits
    // at column 0, so both arm vectors widen to the same original range. The
    // canonicalizing remap folds them into one `cond-expr` entry; the eager
    // gate must hand the second ternary the first one's counter id so the baked
    // map matches that fold.
    let generated = "const x = a ? 1 : 2, y = b ? 3 : 4;\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap (one cond-expr entry)"
    );
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "both ternaries fold to one entry");
    // Both ternaries increment the shared slot: all four arms address `b[0]`.
    assert!(eager.code.contains(".b[0]"), "shared branch counter is emitted");
    assert!(!eager.code.contains(".b[1]"), "folded ternaries must not claim a second branch id");
    assert_no_dangling_branch_counters(&eager);
}

#[test]
fn compose_merges_logical_branches_collapsing() {
    // Two logical chains on one line widen to the same arm vector and fold, the
    // `binary-expr` counterpart of the ternary fold.
    let generated = "const p = a && b, q = c && d;\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap"
    );
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "both logical chains fold to one entry");
}

#[test]
fn compose_merges_logical_branches_fold_single_truthy_entry() {
    // With report_logic, the two folded logical chains share one id, so bT
    // carries a single zeroed entry of the shared arm length, matching the
    // deferred merge that sums the two bT vectors of one entry.
    let generated = "const p = a && b, q = c && d;\n";
    let input_sm = line_anchored_map(generated.lines().count(), generated);
    let eager = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            report_logic: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let lazy_instrumented = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            report_logic: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let mut map = BTreeMap::new();
    map.insert("mod.ts".to_string(), lazy_instrumented.coverage_map);
    let lazy = remap_coverage_map(
        &map,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .remove("src/app.ts")
    .expect("lazy remap lands on the original path");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.b_t).unwrap(),
        serde_json::to_value(&lazy.b_t).unwrap(),
        "eager bT must equal the canonicalizing remap"
    );
    assert_eq!(
        eager.coverage_map.b_t.as_ref().map(BTreeMap::len),
        Some(1),
        "the folded logical branches share one bT entry"
    );
}

#[test]
fn compose_merges_optional_chain_branches_collapsing() {
    // Two `?.` links on one line widen to the same `[anchor, link]` vector and
    // fold onto one `optional-chain` entry; both `_oc` calls address the shared
    // id, and the helper is still emitted even though only one entry survives.
    let generated = "globalThis.r = obj?.a?.b;\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap"
    );
    assert_eq!(
        eager.coverage_map.branch_map.len(),
        1,
        "both links fold onto one optional-chain entry"
    );
    assert!(
        eager.code.contains("_oc(val, id)"),
        "the preamble still defines the _oc helper after the fold"
    );
    // The `_oc(val, id)` helper definition contributes one match; every other
    // `_oc(` is a wrapped link, and all address the shared id 0.
    assert_eq!(
        eager.code.matches("_oc(").count(),
        3,
        "the two folded links plus the helper definition reference _oc"
    );
    assert_no_dangling_branch_counters(&eager);
}

#[test]
fn compose_merges_default_arg_branches_differing_in_umbrella() {
    // Two parameter defaults on one line: their umbrella spans (`a = 1`,
    // `b = 2`) differ but their arm spans (`1`, `2`) widen to the same original
    // range. The fold key excludes the umbrella, so they fold exactly as the
    // deferred merge folds them by arm vector alone.
    let generated = "function f(a = 1, b = 2) { return a + b; }\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap (umbrella excluded from the key)"
    );
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "the two defaults fold to one entry");
}

#[test]
fn compose_branch_partial_arm_gate_keeps_contiguous_index() {
    // A multi-line switch whose umbrella (first and last line) maps but whose
    // second case sits on an unmapped line: the surviving case keeps a
    // contiguous arm index and the branch is not wrongly folded, matching the
    // deferred prune that projects surviving arms.
    let generated =
        "switch (a) {\n  case 1: x = 1; break;\n  case 2: x = 2; break;\n}\nglobalThis.r = x;\n";
    let total_lines = generated.lines().count();
    let input_sm = line_anchored_partial_map(&[1, 2, 4, 5], total_lines, generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    let lazy = lazy.expect("the mapped case keeps the branch alive");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap"
    );
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "the switch survives with its mapped case");
    assert_eq!(
        eager.coverage_map.branch_map["0"].locations.len(),
        1,
        "only the mapped case arm survives, at a contiguous index"
    );
}

#[test]
fn compose_keeps_unmapped_umbrella_branch_with_mapped_arms() {
    // The #195 repro: the switch head sits on an unmapped line while every
    // case sits on a mapped one. The deferred prune keeps such a branch and
    // reassigns its `loc` from the first surviving arm; the eager gate must
    // not reject on the umbrella alone, and must emit the arm counters.
    let generated = "let a = 1, b = 0;\nswitch (a) {\n  case 1:\n    b = 1; break;\n  default:\n    b = 9; break;\n}\nglobalThis.r = b;\n";
    let total_lines = generated.lines().count();
    let input_sm = line_anchored_partial_map(&[1, 3, 4, 5, 6, 7, 8], total_lines, generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    let lazy = lazy.expect("the mapped cases keep the branch alive");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap (loc from the first surviving arm)"
    );
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "the switch survives on its mapped cases");
    assert_eq!(
        eager.coverage_map.branch_map["0"].locations.len(),
        2,
        "both mapped case arms survive"
    );
    assert!(eager.code.contains(".b[0]"), "the kept branch's arm counters are emitted");
}

#[test]
fn compose_drops_branch_when_umbrella_and_arms_all_fail() {
    // Umbrella and every case on unmapped lines: the deferred path drops the
    // branch entirely, so the arm fallback must not resurrect it. The mapped
    // ternary registering after it renumbers to id 0.
    let generated = "let a = 1, b = 0;\nswitch (a) {\n  case 1:\n    b = 1; break;\n  default:\n    b = 9; break;\n}\nconst t = a > 0 ? 'p' : 'n';\nglobalThis.r = b + t.length;\n";
    let total_lines = generated.lines().count();
    let input_sm = line_anchored_partial_map(&[1, 8, 9], total_lines, generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    let lazy = lazy.expect("the mapped ternary keeps a branch alive");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap after the full drop"
    );
    let keys: Vec<&String> = eager.coverage_map.branch_map.keys().collect();
    assert_eq!(keys, vec!["0"], "the surviving ternary renumbers to a contiguous id 0");
    assert_eq!(
        eager.coverage_map.branch_map["0"].branch_type, "cond-expr",
        "the fully unmapped switch is dropped; only the ternary remains"
    );
}

#[test]
fn compose_keeps_unmapped_umbrella_logical_branch_via_mapped_leaf() {
    // The #195 fallback on an ungated (`gate_arms: false`) branch type: a
    // logical expression starting on an unmapped line whose right leaf sits on
    // a mapped one. The umbrella shares its start with the left leaf, so it
    // fails with that leaf; the branch must survive through the mapped right
    // leaf, with `loc` derived from it like the deferred fallback. The arm
    // vectors intentionally diverge: logical arms must match the wrapped
    // leaves one for one (the counters are emitted per leaf), so the eager
    // entry keeps both leaves while the deferred prune drops the unmapped one.
    let generated = "let a = 1, b = 2;\nconst ok = a &&\nb;\nglobalThis.r = ok;\n";
    let total_lines = generated.lines().count();
    let input_sm = line_anchored_partial_map(&[1, 3, 4], total_lines, generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    let lazy = lazy.expect("the mapped leaf keeps the branch alive");

    let eager_entry = &eager.coverage_map.branch_map["0"];
    let lazy_entry = &lazy.branch_map["0"];
    assert_eq!(eager_entry.branch_type, "binary-expr", "the logical branch survives eagerly");
    assert_eq!(
        serde_json::to_value(&eager_entry.loc).unwrap(),
        serde_json::to_value(&lazy_entry.loc).unwrap(),
        "eager loc must equal the deferred fallback (first mapping leaf)"
    );
    assert_eq!(eager_entry.locations.len(), 2, "ungated leaves are never individually dropped");
    assert_eq!(lazy_entry.locations.len(), 1, "the deferred prune keeps only the mapped leaf");
    assert!(eager.code.contains(".b[0]"), "the kept branch's leaf counters are emitted");
}

#[test]
fn compose_drops_all_arms_unmapped_branch_and_renumbers() {
    // A multi-line switch whose umbrella (line 2 and its
    // closing brace on line 7) maps but whose case lines are all unmapped: the
    // deferred `dropUnmapped` path drops such a branch entirely, so the eager
    // path must drop it too, consuming no id. The surviving ternary that
    // registers after it then renumbers to id 0, matching the canonicalizing
    // remap instead of stranding it at a burned id.
    let generated = "let a = 1, b = 0;\nswitch (a) {\n  case 1:\n    b = 1; break;\n  default:\n    b = 9; break;\n}\nconst t = a > 0 ? 'p' : 'n';\nglobalThis.r = b + t.length;\n";
    let total_lines = generated.lines().count();
    let input_sm = line_anchored_partial_map(&[1, 2, 7, 8, 9], total_lines, generated);
    let (eager, lazy) = eager_and_lazy_for_map(generated, input_sm);
    let lazy = lazy.expect("the mapped ternary keeps a branch alive");

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap after the zero-arm drop"
    );
    let keys: Vec<&String> = eager.coverage_map.branch_map.keys().collect();
    assert_eq!(keys, vec!["0"], "the surviving ternary renumbers to a contiguous id 0");
    assert_eq!(
        eager.coverage_map.branch_map["0"].branch_type, "cond-expr",
        "the all-arms-unmapped switch is dropped; only the ternary remains"
    );
    assert_no_dangling_branch_counters(&eager);
}

#[test]
fn compose_drops_an_if_with_only_an_implicit_else_left() {
    // The Istanbul profile gives an implicit `else` no location. When the `if`
    // itself is unmapped, that arm alone must not keep the branch.
    let generated = "if (a) {\n  b();\n}\nc();\n";
    let options = InstrumentOptions {
        compat: Some(CompatProfile::Istanbul),
        input_source_map: Some(line_anchored_partial_map(&[2, 4], 4, generated)),
        compose_input_source_map: true,
        ..InstrumentOptions::default()
    };
    let eager = instrument(generated, "mod.ts", &options).unwrap();

    assert_eq!(eager.coverage_map.statement_map.len(), 2, "both calls remap");
    assert!(eager.coverage_map.branch_map.is_empty());
    assert_no_dangling_branch_counters(&eager);
}

#[test]
fn compose_merges_ifs_with_an_implicit_else() {
    let generated = "if (a) b(); if (c) d();\n";
    let options = InstrumentOptions {
        compat: Some(CompatProfile::Istanbul),
        input_source_map: Some(line_anchored_map(1, generated)),
        compose_input_source_map: true,
        ..InstrumentOptions::default()
    };
    let eager = instrument(generated, "mod.ts", &options).unwrap();

    assert_eq!(eager.coverage_map.branch_map.len(), 1, "both ifs remap to the full line");
    assert_eq!(eager.coverage_map.b["0"].len(), 2);
    assert!(!eager.code.contains(".b[1]"));
}

#[test]
fn compose_cross_type_branch_fold_keeps_optional_chain_helper() {
    // A logical chain and an optional-chain link on one anchored line fold
    // onto a single entry, and the fold key ignores branch_type (matching
    // merge_branches), so the surviving entry is the logical's binary-expr.
    // The link observer must still be emitted: its gate tracks link wrapping,
    // not surviving branch types, or the emitted call would reference a
    // missing helper at runtime.
    let generated = "const ok = a && b, v = a?.x;\n";
    let (eager, lazy) = eager_and_canonical_lazy(generated);

    assert_eq!(
        serde_json::to_value(&eager.coverage_map.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
        "eager branchMap must equal the canonicalizing remap across the type-erasing fold"
    );
    assert_eq!(
        eager.coverage_map.branch_map["0"].branch_type, "binary-expr",
        "the first-registered logical entry survives the fold"
    );
    assert!(
        eager.code.contains("_oc(val, id)"),
        "the optional-chain helper definition must survive the type-erasing fold"
    );
    assert!(eager.code.matches("_oc(").count() >= 2, "the wrapped link still calls the helper");
}

#[cfg(feature = "function-identity")]
#[test]
fn compose_function_fold_conflict_drops_overlay() {
    // Two arrows fold onto one decl under the line-anchored map, but their
    // identities differ (names `f` / `g`, distinct generated decl columns). The
    // deferred merge detects the conflict and drops the whole overlay; the
    // eager path must record the conflict at fold time and drop it the same
    // way, so both overlays are `None`.
    let generated = "const f = () => 1, g = () => 2;\n";
    let input_sm = line_anchored_map(generated.lines().count(), generated);
    let eager = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            function_identity_overlay: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let lazy_instrumented = instrument(
        generated,
        "mod.ts",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            function_identity_overlay: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let lazy = remap_coverage_map(
        &BTreeMap::from([("mod.ts".to_string(), lazy_instrumented.coverage_map)]),
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .remove("src/app.ts")
    .expect("lazy remap lands on the original path");

    assert!(
        eager.coverage_map.x_fallow_function_map.is_none(),
        "the eager fold of two differing identities drops the overlay"
    );
    assert!(
        lazy.x_fallow_function_map.is_none(),
        "the deferred merge also drops the overlay on the identity conflict"
    );
}

/// Intermediate JS whose first statement maps back to `src/app.ts` but whose
/// remaining statements have no mapping (the source map only carries a `mappings`
/// segment for generated line 1, mirroring `one_line_identity_map` in the
/// source-maps edge tests). The original source is a single line, so any entry
/// kept at its generated line 2+ coordinate would land past end-of-file. This
/// is the minimal stand-in for a compiled single-file component whose trailing
/// boilerplate has no mapping back to the original.
fn partial_map_inputs() -> (String, String) {
    let original_ts = "export const a = 1;\n"; // one line
    let intermediate_js = "const a = 1;\nconst b = 2;\nconst c = 3;\n"; // three statements
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA","names":[]}}"#,
    );
    (intermediate_js.to_string(), input_sm)
}

#[test]
fn compose_input_source_map_drops_unmapped_positions() {
    // Eager compose drops entries whose positions have no mapping rather than
    // stranding them at generated coordinates past the end of the original
    // file. The non-vacuous counterpart to
    // `compose_input_source_map_equals_instrument_then_remap`: the input map
    // here maps only generated line 1, so every line 2+ statement is pruned.
    let (intermediate, input_sm) = partial_map_inputs();
    let original_line_count = 1; // src/app.ts is a single line.

    // Baseline: plain generated map has all three statements.
    let plain =
        instrument(&intermediate, "intermediate.js", &InstrumentOptions::default()).unwrap();
    assert_eq!(
        plain.coverage_map.statement_map.len(),
        3,
        "the generated map has a statement per line before composition"
    );

    // Eager compose drops the two unmapped statements.
    let eager = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    assert_eq!(eager.coverage_map.path, "src/app.ts");
    assert_eq!(
        eager.coverage_map.statement_map.len(),
        1,
        "eager compose drops the unmapped line 2+ statements"
    );
    assert!(
        eager.coverage_map.statement_map.values().all(|loc| loc.start.line <= original_line_count),
        "no surviving statement lands past the end of the original file"
    );
    // The matching hit-count slots drop with their statements.
    assert_eq!(eager.coverage_map.s.len(), 1, "the `s` slots realign to the kept statement");

    // The bug shape, made explicit: WITHOUT dropping (the lazy default), the
    // unmapped statements are kept at their generated line numbers, which exceed
    // the original file's line count.
    let lazy_kept = remap_coverage(
        &plain_with_map(&intermediate, &input_sm),
        SourceMaps::Embedded,
        RemapOptions::new(),
    )
    .expect("lazy remap succeeds");
    assert!(
        lazy_kept.statement_map.values().any(|loc| loc.start.line > original_line_count),
        "the keep-default lazy path strands unmapped statements past end-of-file"
    );

    // The eager result equals the lazy path with `drop_unmapped`, which is the
    // drop policy both paths follow.
    let lazy_dropped = remap_coverage(
        &plain_with_map(&intermediate, &input_sm),
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("lazy drop remap succeeds");
    assert_eq!(
        serde_json::to_value(&eager.coverage_map).unwrap(),
        serde_json::to_value(&lazy_dropped).unwrap(),
        "eager compose must equal instrument-then-remap with drop_unmapped"
    );
}

/// Intermediate JS with two statements where line 2's statement starts at column
/// 0 but the input map's only line-2 mapping sits at column 2 (just AFTER the
/// statement); line 1 maps at column 0:
///   gen(1,0) -> orig(1,0) ; gen(2,2) -> orig(2,0)
/// mappings "AAAA;EACA": L1 `[0,0,0,0]`; L2 `[+2,0,+1,0]`. Dense compiled
/// output, a framework render function for instance, has this shape: statements
/// land just before their line's first mapping.
fn mapping_after_statement_inputs() -> (String, String) {
    let original_ts = "const a = 1;\nconst b = 2;\n";
    let intermediate_js = "f();\ng();\n";
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA;EACA","names":[]}}"#,
    );
    (intermediate_js.to_string(), input_sm)
}

#[test]
fn compose_input_source_map_keeps_entries_deferred_drop_keeps() {
    // `getMapping` resolves a statement whose generated column precedes its
    // line's first mapping forward to that mapping, so both the eager gate and
    // the deferred `remap_coverage` with `drop_unmapped: true`
    // path keep it.
    let (intermediate, input_sm) = mapping_after_statement_inputs();

    // Baseline: the generated map has both statements before composition.
    let plain =
        instrument(&intermediate, "intermediate.js", &InstrumentOptions::default()).unwrap();
    assert_eq!(plain.coverage_map.statement_map.len(), 2, "two statements pre-composition");

    let eager = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let deferred = remap_coverage(
        &plain_with_map(&intermediate, &input_sm),
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("deferred drop remap succeeds");

    // Both paths keep both statements: line 2 resolves forward to its mapping.
    assert_eq!(
        deferred.statement_map.len(),
        2,
        "deferred drop_unmapped keeps both statements (line-2 resolves via getMapping LUB)"
    );
    assert_eq!(
        eager.coverage_map.statement_map.len(),
        2,
        "eager compose keeps the col-0 statement whose line maps at col 2"
    );

    // The eager result is byte-identical to the deferred drop path, so
    // `remapCoverageMap` on it is a no-op for this shape.
    assert_eq!(
        serde_json::to_value(&eager.coverage_map).unwrap(),
        serde_json::to_value(&deferred).unwrap(),
        "eager compose must equal instrument-then-remap with drop_unmapped"
    );
}

#[test]
fn compose_input_source_map_uses_a_later_resolved_source_for_the_drop_gate() {
    let intermediate = "f();\ng();\n";
    let input_sm = r#"{"version":3,"sources":["","src/app.ts"],"sourcesContent":[null,"f();\n"],"mappings":"ACAA","names":[]}"#;

    let eager = instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.to_string()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .expect("eager instrumentation succeeds");
    let deferred = remap_coverage(
        &plain_with_map(intermediate, input_sm),
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("deferred remap accepts the later source");

    assert_eq!(eager.coverage_map.statement_map.len(), 1, "unmapped line 2 is dropped eagerly");
    assert_eq!(
        serde_json::to_value(&eager.coverage_map).unwrap(),
        serde_json::to_value(&deferred).unwrap(),
        "eager and deferred admission agree when sources[0] is empty",
    );
}

/// Instrument `intermediate` with `input_sm` embedded but without eager compose,
/// returning the `FileCoverage` that still carries its `inputSourceMap` so the
/// lazy remap helpers can be exercised against it.
fn plain_with_map(intermediate: &str, input_sm: &str) -> FileCoverage {
    instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.to_string()),
            ..InstrumentOptions::default()
        },
    )
    .unwrap()
    .coverage_map
}

/// Collect the distinct numeric ids referenced as `<cov>.<kind>[<id>]` in the
/// emitted code, for kind in `s` / `f` / `b`. This is the runtime address space
/// the counter increments touch; every id here must have a matching slot in the
/// baked coverage data, or the code throws at runtime.
fn counter_ids_in_code(code: &str, kind: char) -> BTreeSet<usize> {
    let needle = format!(".{kind}[");
    let mut ids = BTreeSet::new();
    let mut rest = code;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(id) = digits.parse::<usize>() {
            ids.insert(id);
        }
        rest = &after[digits.len()..];
    }
    ids
}

/// Every `b[id]` the emitted code increments must have a slot in the baked
/// branch map, or the increment throws at runtime against `undefined`.
fn assert_no_dangling_branch_counters(result: &oxc_coverage_instrument::InstrumentResult) {
    let branch_ids: BTreeSet<usize> =
        result.coverage_map.branch_map.keys().map(|k| k.parse().unwrap()).collect();
    let dangling: Vec<_> =
        counter_ids_in_code(&result.code, 'b').difference(&branch_ids).copied().collect();
    assert!(dangling.is_empty(), "dangling branch counters in code: {dangling:?}");
}

#[test]
fn compose_input_source_map_emits_no_dangling_counters() {
    // A counter increment whose slot was dropped from the baked coverage data
    // is `++cov.b[id][..]` against an `undefined` slot at runtime, which throws.
    // Unmapped points are skipped at the AST level instead, so the emitted
    // counter ids and the coverage-map ids stay identical by construction.
    //
    // The unmapped tail line carries a ternary as well as a statement, because
    // a dropped branch counter is the shape that throws.
    let intermediate = [
        "const a = 1;",
        "const b = 2;",
        "const c = 3;",
        "const w = a > 0 ? 'pos' : 'neg';", // line 4: unmapped, contains a branch
        "",
    ]
    .join("\n");
    // Lines 1-3 map to a 3-line original; line 4 is unmapped (trailing `;;`).
    let original_ts = "const a = 1;\nconst b = 2;\nconst c = 3;\n";
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA;AACA;AACA;;","names":[]}}"#,
    );

    let eager = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    // Every counter id referenced in the emitted code must exist in the map.
    let stmt_ids: BTreeSet<usize> =
        eager.coverage_map.statement_map.keys().map(|k| k.parse().unwrap()).collect();
    let fn_ids: BTreeSet<usize> =
        eager.coverage_map.fn_map.keys().map(|k| k.parse().unwrap()).collect();
    let dangling_s: Vec<_> =
        counter_ids_in_code(&eager.code, 's').difference(&stmt_ids).copied().collect();
    let dangling_f: Vec<_> =
        counter_ids_in_code(&eager.code, 'f').difference(&fn_ids).copied().collect();
    assert!(dangling_s.is_empty(), "dangling statement counters in code: {dangling_s:?}");
    assert!(dangling_f.is_empty(), "dangling function counters in code: {dangling_f:?}");
    assert_no_dangling_branch_counters(&eager);

    // The unmapped ternary branch must be entirely absent (not instrumented).
    assert!(eager.coverage_map.branch_map.is_empty(), "unmapped branch must not be instrumented");
    // The three mapped statements survive; none past the 3-line original.
    assert_eq!(eager.coverage_map.statement_map.len(), 3);
    assert!(
        eager.coverage_map.statement_map.values().all(|loc| loc.start.line <= 3),
        "no surviving statement past end-of-file"
    );
}

#[test]
fn compose_input_source_map_keeps_mapped_branch_consistent() {
    // Positive control: when the branch line DOES map, the branch is kept and
    // its counters remain consistent with the data (the gate is not over-eager).
    let intermediate = "const w = (1 > 0) ? 'pos' : 'neg';\n";
    let original_ts = "const w = (1 > 0) ? 'pos' : 'neg';\n";
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA","names":[]}}"#,
    );
    let eager = instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    assert_eq!(eager.coverage_map.branch_map.len(), 1, "mapped branch is kept");
    assert_no_dangling_branch_counters(&eager);
    // Both arms survive (line maps), so the kept branch has 2 arm locations.
    assert_eq!(eager.coverage_map.branch_map["0"].locations.len(), 2);
}

#[test]
fn compose_input_source_map_bakes_original_positions_into_preamble() {
    // The point of composing eagerly is that the runtime `__coverage__` (the
    // `coverageData` literal in the preamble injected into `code`) already
    // carries the original-source path, so an E2E collector can dump it
    // verbatim. The preamble keys the coverage object by `coverage.path`.
    let (intermediate, input_sm) = three_line_inputs();

    let composed = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    assert!(
        composed.code.contains("var path = \"src/app.ts\""),
        "composed preamble keys runtime coverage by the original source path"
    );

    let lazy = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions { input_source_map: Some(input_sm), ..InstrumentOptions::default() },
    )
    .unwrap();
    assert!(
        lazy.code.contains("var path = \"intermediate.js\""),
        "without compose, the preamble keeps the generated path"
    );
}

#[test]
fn compose_input_source_map_no_op_without_input_map() {
    // compose_input_source_map is gated on input_source_map being set; with no
    // map there is nothing to compose, so the result is the plain generated map.
    let opts = InstrumentOptions { compose_input_source_map: true, ..InstrumentOptions::default() };
    let result = instrument("const x = 1;", "intermediate.js", &opts).unwrap();
    assert_eq!(result.coverage_map.path, "intermediate.js", "no map -> path unchanged");
    assert!(result.coverage_map.input_source_map.is_none());
}

#[test]
fn compose_input_source_map_off_keeps_embedded_map() {
    // Default (flag off) preserves the legacy behavior: the input map stays
    // embedded for downstream remap and positions remain generated.
    let (intermediate, input_sm) = three_line_inputs();
    let opts =
        InstrumentOptions { input_source_map: Some(input_sm), ..InstrumentOptions::default() };
    let result = instrument(&intermediate, "intermediate.js", &opts).unwrap();
    assert_eq!(result.coverage_map.path, "intermediate.js");
    assert!(
        result.coverage_map.input_source_map.is_some(),
        "with compose off, the inputSourceMap stays embedded"
    );
}

#[test]
fn compose_input_source_map_unusable_map_backs_off() {
    // A source map that declares no usable source makes `remap_coverage` return
    // None; eager compose must back off and leave the embedded map in place so
    // the lazy remap path is still available.
    let input_sm = r#"{"version":3,"sources":[],"mappings":"","names":[]}"#;
    let opts = InstrumentOptions {
        input_source_map: Some(input_sm.to_string()),
        compose_input_source_map: true,
        ..InstrumentOptions::default()
    };
    let result = instrument("const x = 1;", "intermediate.js", &opts).unwrap();
    assert_eq!(result.coverage_map.path, "intermediate.js", "unusable map -> path unchanged");
    assert!(
        result.coverage_map.input_source_map.is_some(),
        "unusable map -> embedded map retained for the lazy fallback"
    );
}

#[cfg(feature = "function-identity")]
#[test]
fn compose_input_source_map_preserves_function_identity_overlay() {
    // The function-identity overlay is built before composition and the remap
    // pipeline does not rewrite it, so the eager overlay must equal the overlay
    // produced by instrument-then-remap. This keeps the `fallow:fn:<hex>` join
    // keys stable across the eager and lazy paths. The lazy side uses the same
    // `drop_unmapped: true` policy the eager path applies, so the parity
    // assertion stays symmetric; the identity map here maps every position, so
    // nothing is dropped on either side.
    let intermediate = "function add(a, b) {\n  return a + b;\n}\n";
    let original_ts = "function add(a: number, b: number): number {\n  return a + b;\n}\n";
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA;AACA;AACA","names":[]}}"#,
    );

    let eager = instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm.clone()),
            compose_input_source_map: true,
            function_identity_overlay: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let lazy_instrumented = instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            function_identity_overlay: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();
    let lazy = remap_coverage(
        &lazy_instrumented.coverage_map,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .expect("lazy remap succeeds");

    assert!(eager.coverage_map.x_fallow_function_map.is_some(), "overlay survives eager compose");
    assert_eq!(
        serde_json::to_value(&eager.coverage_map.x_fallow_function_map).unwrap(),
        serde_json::to_value(&lazy.x_fallow_function_map).unwrap(),
        "overlay must be identical across eager and lazy paths"
    );
}

#[cfg(feature = "function-identity")]
#[test]
fn compose_input_source_map_prunes_overlay_for_dropped_functions() {
    // When eager compose drops an unmapped function, its
    // `x_fallow_functionMap` entry drops with it, keeping the overlay 1:1 with
    // `fnMap`. The input map only maps generated line 1, so `drop` (line 2) is
    // pruned while `keep` (line 1) survives.
    let intermediate = "function keep() { return 1; }\nfunction drop() { return 2; }\n";
    let original_ts = "export function keep() { return 1; }\n"; // one line
    let input_sm = format!(
        r#"{{"version":3,"sources":["src/app.ts"],"sourcesContent":[{original_ts:?}],"mappings":"AAAA","names":[]}}"#,
    );

    let eager = instrument(
        intermediate,
        "intermediate.js",
        &InstrumentOptions {
            input_source_map: Some(input_sm),
            compose_input_source_map: true,
            function_identity_overlay: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let fn_names: Vec<&str> = eager.coverage_map.fn_map.values().map(|f| f.name.as_str()).collect();
    assert_eq!(fn_names, vec!["keep"], "the unmapped function is dropped from fnMap");

    let overlay = eager.coverage_map.x_fallow_function_map.expect("overlay survives eager compose");
    assert_eq!(
        overlay.keys().collect::<Vec<_>>(),
        eager.coverage_map.fn_map.keys().collect::<Vec<_>>(),
        "overlay stays 1:1 with fnMap; the dropped function leaves no orphan entry",
    );
}

#[test]
fn compose_input_source_map_does_not_double_compose_output_source_map() {
    // The coverage map and the output `source_map` are independent artifacts.
    // `compose_input_source_map` rewrites the coverage map, while the output
    // source map (instrumented JS to original source) is composed once by
    // `finalize_source_map` whatever the flag says. AST-emitted coverage setup
    // can occupy a different number of generated lines when its embedded map
    // changes, but both maps must still resolve to the same original lines.
    let (intermediate, input_sm) = three_line_inputs();

    let without_compose = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            source_map: true,
            input_source_map: Some(input_sm.clone()),
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let with_compose = instrument(
        &intermediate,
        "intermediate.js",
        &InstrumentOptions {
            source_map: true,
            input_source_map: Some(input_sm),
            compose_input_source_map: true,
            ..InstrumentOptions::default()
        },
    )
    .unwrap();

    let sm_without = without_compose.source_map.expect("source_map emitted");
    let sm_with = with_compose.source_map.expect("source_map emitted");
    let parsed_without = oxc_sourcemap::SourceMap::from_json_string(&sm_without).unwrap();
    let parsed_with = oxc_sourcemap::SourceMap::from_json_string(&sm_with).unwrap();
    let source_lines_without = parsed_without
        .get_source_view_tokens()
        .filter(|token| token.get_source_id().is_some())
        .map(|token| token.get_src_line())
        .collect::<BTreeSet<_>>();
    let source_lines_with = parsed_with
        .get_source_view_tokens()
        .filter(|token| token.get_source_id().is_some())
        .map(|token| token.get_src_line())
        .collect::<BTreeSet<_>>();
    assert_eq!(source_lines_with, source_lines_without);

    // And the output source map chains all the way back to the original source
    // (instrumented JS -> src/app.ts), not just to the intermediate JS.
    let parsed: serde_json::Value = serde_json::from_str(&sm_with).unwrap();
    let sources: Vec<&str> =
        parsed["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
    assert!(
        sources.contains(&"src/app.ts"),
        "output source map must point back at the original source, got: {sources:?}"
    );
}

#[test]
fn instrument_crate_reexports_deferred_remap_and_store_apis() {
    let (intermediate, input_sm) = three_line_inputs();
    let plain = instrument(&intermediate, "intermediate.js", &InstrumentOptions::default())
        .unwrap()
        .coverage_map;

    let remapped_one = remap_coverage(
        &plain,
        SourceMaps::Loader(&|_| Some(input_sm.clone())),
        RemapOptions::new(),
    )
    .expect("loader remap");
    assert_eq!(remapped_one.path, "src/app.ts");

    let map = BTreeMap::from([("intermediate.js".to_string(), plain)]);
    let remapped_map = remap_coverage_map(
        &map,
        SourceMaps::Loader(&|_| Some(input_sm.clone())),
        RemapOptions::new(),
    );
    assert!(remapped_map.contains_key("src/app.ts"));
    assert!(
        remap_coverage_map(&map, SourceMaps::Embedded, RemapOptions::new())
            .contains_key("intermediate.js")
    );

    let mut store = SourceMapStore::new();
    store.add_map_json("intermediate.js", &input_sm);
    assert!(
        remap_coverage_map(&map, SourceMaps::Store(&store), RemapOptions::new())
            .contains_key("src/app.ts")
    );
}

/// Istanbul names and records everything first and remaps later, so a dropped
/// function still takes a number, and an `if` keeps its implicit `else` only
/// together with its consequent.
#[test]
fn compose_matches_the_deferred_remap_of_strict_istanbul_coverage() {
    let generated = "\
helper(() => 1);
const user = [1].map((n) => n);
function f(a) {
  /* istanbul ignore if */
  if (a) { return 1; }
  if (user) { return 2; }
}
";
    let input_sm = line_anchored_partial_map(&[2, 3, 4, 5, 6, 7], 7, generated);
    let strict = InstrumentOptions::default()
        .with_compat(Some(CompatProfile::Istanbul))
        .with_input_source_map(Some(input_sm));
    let eager = instrument(
        generated,
        "intermediate.js",
        &strict.clone().with_compose_input_source_map(true),
    )
    .unwrap()
    .coverage_map;
    let raw = instrument(generated, "intermediate.js", &strict).unwrap().coverage_map;
    let map = BTreeMap::from([("intermediate.js".to_string(), raw)]);
    let lazy = remap_coverage_map(
        &map,
        SourceMaps::Embedded,
        RemapOptions::new().with_drop_unmapped(true),
    )
    .remove("src/app.ts")
    .expect("the mapped lines stay");

    let names = |coverage: &FileCoverage| {
        coverage.fn_map.values().map(|entry| entry.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&eager), ["(anonymous_1)", "f"]);
    assert_eq!(names(&eager), names(&lazy));
    assert_eq!(eager.branch_map.len(), 1, "only the second if is a branch");
    assert_eq!(
        serde_json::to_value(&eager.branch_map).unwrap(),
        serde_json::to_value(&lazy.branch_map).unwrap(),
    );
}
