//! `merge_script_functions` against `@bcoe/v8-coverage` 1.0.2 `mergeScriptCovs`,
//! applied pairwise as a caller adds up the coverage of one script across runs,
//! and to all runs in one call (three or more runs reach merge paths that two
//! cannot).
//! The fixture inputs are small function lists in the shape of V8 precise coverage.
//! `scripts/generate-v8-merge-fixtures.mjs` regenerates the expected output.

use std::collections::BTreeSet;
use std::path::Path;

use oxc_coverage_v8::{V8CoverageRange, V8FunctionCoverage, merge_script_functions};
use serde_json::Value;

fn range(start_offset: u32, end_offset: u32, count: u32) -> V8CoverageRange {
    V8CoverageRange { start_offset, end_offset, count }
}

fn func(name: &str, ranges: Vec<V8CoverageRange>, is_block_coverage: bool) -> V8FunctionCoverage {
    V8FunctionCoverage { function_name: name.to_string(), ranges, is_block_coverage }
}

#[test]
fn matches_bcoe_merge_script_covs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/merge");
    let mut seen = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let inputs: Vec<Vec<V8FunctionCoverage>> =
            serde_json::from_value(fixture["inputs"].clone()).unwrap();
        let mut merged: Option<Vec<V8FunctionCoverage>> = None;
        for input in &inputs {
            merged = Some(match &merged {
                None => merge_script_functions(&[input]),
                Some(previous) => merge_script_functions(&[previous, input]),
            });
        }
        assert_eq!(
            serde_json::to_value(merged.unwrap()).unwrap(),
            fixture["expected"],
            "{}",
            path.display()
        );
        let runs: Vec<&[V8FunctionCoverage]> = inputs.iter().map(Vec::as_slice).collect();
        assert_eq!(
            serde_json::to_value(merge_script_functions(&runs)).unwrap(),
            fixture["expectedAtOnce"],
            "{} (all runs at once)",
            path.display()
        );
        seen.insert(name);
    }
    let required: BTreeSet<String> =
        ["block-then-function.json", "chain.json", "edge-cases.json", "partial-overlap.json"]
            .into_iter()
            .map(str::to_string)
            .collect();
    assert!(
        required.is_subset(&seen),
        "missing required fixtures: {:?}",
        required.difference(&seen).collect::<Vec<_>>()
    );
}

#[test]
fn handles_empty_inputs_and_empty_script_roots() {
    assert!(merge_script_functions(&[]).is_empty());

    let empty = func("empty", Vec::new(), false);
    let run = [empty];
    assert!(merge_script_functions(&[&run]).is_empty());
    assert!(merge_script_functions(&[&run, &run]).is_empty());

    let zero_root_a = [func("", vec![range(0, 0, 1)], true)];
    let zero_root_b = [func("", vec![range(0, 0, 2)], true)];
    let merged = merge_script_functions(&[&zero_root_a, &zero_root_b]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].ranges.len(), 1);
    assert_eq!(merged[0].ranges[0].start_offset, 0);
    assert_eq!(merged[0].ranges[0].end_offset, 0);
    assert_eq!(merged[0].ranges[0].count, 3);
}

#[test]
fn normalizes_single_run_and_preserves_duplicate_roots_until_merged() {
    let single = [
        func("dup", vec![range(0, 10, 1)], false),
        func("dup", vec![range(0, 10, 2)], false),
        func("norm", vec![range(20, 30, 1), range(10, 20, 1), range(10, 30, 2)], true),
    ];
    let normalized = merge_script_functions(&[&single]);
    assert_eq!(normalized.len(), 3);
    assert!(!normalized[0].is_block_coverage);
    assert!(!normalized[1].is_block_coverage);
    assert_eq!(normalized[2].ranges.len(), 1);
    assert_eq!(normalized[2].ranges[0].count, 1);

    let merged_with_empty = merge_script_functions(&[&single, &[]]);
    assert_eq!(merged_with_empty.len(), 2);
    assert_eq!(merged_with_empty[0].ranges[0].count, 3);
    assert!(merged_with_empty[0].is_block_coverage);
}

#[test]
fn saturates_counts_and_handles_u32_max_offsets() {
    let run_a = [func("sat", vec![range(0, u32::MAX, u32::MAX), range(10, 20, 0)], true)];
    let run_b = [func("sat", vec![range(0, u32::MAX, 1)], true)];
    let merged = merge_script_functions(&[&run_a, &run_b]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].ranges.len(), 2);
    assert_eq!(merged[0].ranges[0].start_offset, 0);
    assert_eq!(merged[0].ranges[0].end_offset, u32::MAX);
    assert_eq!(merged[0].ranges[0].count, u32::MAX);
    assert_eq!(merged[0].ranges[1].start_offset, 10);
    assert_eq!(merged[0].ranges[1].end_offset, 20);
    assert_eq!(merged[0].ranges[1].count, 1);

    let max_child_a =
        [func("max_child", vec![range(0, u32::MAX, 1), range(u32::MAX, u32::MAX, 0)], true)];
    let max_child_b =
        [func("max_child", vec![range(0, u32::MAX, 1), range(u32::MAX, u32::MAX, 0)], true)];
    let merged_max = merge_script_functions(&[&max_child_a, &max_child_b]);
    assert_eq!(merged_max.len(), 1);
    assert_eq!(merged_max[0].ranges.len(), 1);
    assert_eq!(merged_max[0].ranges[0].count, 2);
}

#[test]
fn ignores_invalid_child_ranges_without_recursing_infinitely() {
    let zero_width = [func("z", vec![range(0, 10, 1), range(4, 4, 0)], true)];
    let merged_zero = merge_script_functions(&[&zero_width, &zero_width]);
    assert_eq!(merged_zero.len(), 1);
    assert_eq!(merged_zero[0].ranges.len(), 1);
    assert_eq!(merged_zero[0].ranges[0].count, 2);

    let inverted = [func("inv", vec![range(0, 10, 1), range(4, 2, 0)], true)];
    let merged_inv = merge_script_functions(&[&inverted, &inverted]);
    assert_eq!(merged_inv.len(), 1);
    assert_eq!(merged_inv[0].ranges.len(), 1);
    assert_eq!(merged_inv[0].ranges[0].count, 2);

    let crossing = [func(
        "cross",
        vec![range(0, 10, 1), range(2, 6, 0), range(4, 8, 0), range(4, 5, 3)],
        true,
    )];
    let merged_cross = merge_script_functions(&[&crossing, &crossing]);
    assert_eq!(merged_cross.len(), 1);
    assert_eq!(merged_cross[0].ranges.len(), 3);
    assert_eq!(merged_cross[0].ranges[0].count, 2);
    assert_eq!(merged_cross[0].ranges[1].start_offset, 2);
    assert_eq!(merged_cross[0].ranges[1].end_offset, 6);
    assert_eq!(merged_cross[0].ranges[1].count, 0);
    assert_eq!(merged_cross[0].ranges[2].start_offset, 4);
    assert_eq!(merged_cross[0].ranges[2].end_offset, 5);
    assert_eq!(merged_cross[0].ranges[2].count, 6);

    let unsorted_a = [func("u", vec![range(6, 8, 0), range(0, 10, 1), range(2, 4, 0)], true)];
    let unsorted_b = [func("u", vec![range(2, 4, 1), range(0, 10, 1)], true)];
    let merged_unsorted = merge_script_functions(&[&unsorted_a, &unsorted_b]);
    assert_eq!(merged_unsorted.len(), 1);
    assert_eq!(merged_unsorted[0].ranges.len(), 3);
    assert_eq!(merged_unsorted[0].ranges[0].start_offset, 0);
    assert_eq!(merged_unsorted[0].ranges[1].start_offset, 2);
    assert_eq!(merged_unsorted[0].ranges[2].start_offset, 6);
}

#[test]
fn handles_deeply_nested_trees_on_a_small_stack() {
    const DEPTH: u32 = 4_000;
    let build_run = |base_count: u32| {
        let mut ranges = Vec::with_capacity(DEPTH as usize);
        for level in 0..DEPTH {
            let count = if level % 2 == 0 { base_count } else { 0 };
            ranges.push(range(level, DEPTH * 2 - level, count));
        }
        vec![func("deep", ranges, true)]
    };

    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let run_a = build_run(1);
            let run_b = build_run(2);
            let single = merge_script_functions(&[&run_a]);
            assert_eq!(single[0].ranges.len(), DEPTH as usize);
            let merged = merge_script_functions(&[&run_a, &run_b]);
            assert_eq!(merged[0].ranges.len(), DEPTH as usize);
            assert_eq!(merged[0].ranges[0].count, 3);
            assert_eq!(merged[0].ranges[1].count, 0);
        })
        .unwrap();
    handle.join().unwrap();
}
