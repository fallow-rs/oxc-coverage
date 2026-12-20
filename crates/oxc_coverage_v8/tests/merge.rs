//! `merge_script_functions` against `@bcoe/v8-coverage` 1.0.2 `mergeScriptCovs`,
//! applied pairwise as a caller adds up the coverage of one script across runs,
//! and to all runs in one call (three or more runs reach merge paths that two
//! cannot).
//! The fixture inputs are small function lists in the shape of V8 precise coverage.
//! `scripts/generate-v8-merge-fixtures.mjs` regenerates the expected output.

use std::path::Path;

use oxc_coverage_v8::{V8FunctionCoverage, merge_script_functions};
use serde_json::Value;

#[test]
fn matches_bcoe_merge_script_covs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/merge");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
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
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn drops_functions_without_ranges() {
    let empty = V8FunctionCoverage {
        function_name: "empty".to_string(),
        ranges: Vec::new(),
        is_block_coverage: false,
    };
    let run = [empty];
    assert!(merge_script_functions(&[&run]).is_empty());
    assert!(merge_script_functions(&[&run, &run]).is_empty());
}
