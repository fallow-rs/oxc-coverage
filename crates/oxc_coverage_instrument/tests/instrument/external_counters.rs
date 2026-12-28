//! Tests for `apply_external_counters`: the runtime object of
//! `CoverageMapStorage::External` gives the coverage map of the inline mode.

use oxc_coverage_instrument::{
    CoverageMapStorage, ExternalCounters, ExternalCountersError, FileCoverage, HitCountError,
    InputMapCoverage, InputSourceMap, InstrumentOptions, InstrumentResult, RangeEnds,
    apply_external_counters, instrument,
};
use serde_json::{Value, json};

use crate::common::eval_in_node_worker;

const PATH: &str = "src/pick.js";
/// The ignored `switch` leaves a gap in the branch ids.
const SOURCE: &str = "
    function pick(a, b) { if (a && b) { return a?.x ?? b; } return a || b; }
    switch (1) { /* istanbul ignore next */ case 1: break; }
    pick(1, 2); pick(0, 3); pick({ x: 4 }, 5);
    for (let i = 0; i < 12; i++) i % 2 ? pick() : pick(i);
";

fn run(storage: CoverageMapStorage) -> (InstrumentResult, Value) {
    let options =
        InstrumentOptions::default().with_report_logic(true).with_coverage_map_storage(storage);
    let result = instrument(SOURCE, PATH, &options).unwrap();
    let node = eval_in_node_worker(&format!(
        "{}\n;console.log(JSON.stringify(globalThis.__coverage__[{PATH:?}]));",
        result.code
    ));
    assert!(node.ok, "{}", node.stderr);
    (result, serde_json::from_str(&node.stdout).unwrap())
}

fn counters(runtime: &Value) -> ExternalCounters {
    serde_json::from_value(runtime.clone()).unwrap()
}

#[test]
fn applied_counters_give_the_coverage_of_the_inline_mode() {
    let (_, inline) = run(CoverageMapStorage::Inline);
    let expected = FileCoverage::from_json(&inline.to_string()).unwrap();
    let (result, runtime) = run(CoverageMapStorage::External);

    let mut map = result.coverage_map;
    apply_external_counters(&mut map, &result.coverage_hash, &counters(&runtime)).unwrap();
    assert_eq!(serde_json::to_value(&map).unwrap(), serde_json::to_value(&expected).unwrap());

    // The counts replace those of the map, so a second call changes nothing.
    apply_external_counters(&mut map, &result.coverage_hash, &counters(&runtime)).unwrap();
    assert_eq!(serde_json::to_value(&map).unwrap(), serde_json::to_value(&expected).unwrap());
}

#[test]
fn counters_of_another_map_are_an_error_and_change_no_value() {
    let (result, runtime) = run(CoverageMapStorage::External);
    let hash = &result.coverage_hash;
    let unchanged = result.coverage_map_json();
    let functions = result.coverage_map.fn_map.len();
    let truthy = result.coverage_map.b_t.as_ref().unwrap();
    let logical = truthy.keys().next().unwrap();
    let edit = |pointer: &str, value: Value| {
        let mut runtime = runtime.clone();
        *runtime.pointer_mut(pointer).unwrap() = value;
        runtime
    };
    let without = |key: &str| {
        let mut runtime = runtime.clone();
        runtime.as_object_mut().unwrap().remove(key).unwrap();
        runtime
    };
    let counts = ExternalCountersError::Counts;

    let cases = [
        (
            edit("/hash", json!("0")),
            ExternalCountersError::Hash { expected: hash.clone(), actual: "0".to_string() },
        ),
        (
            edit("/path", json!("src/other.js")),
            ExternalCountersError::Path {
                expected: PATH.to_string(),
                actual: "src/other.js".to_string(),
            },
        ),
        (
            edit("/f", json!(vec![1; functions + 1])),
            counts(HitCountError::Length {
                counter: "f",
                expected: functions,
                actual: functions + 1,
            }),
        ),
        (
            edit("/b/0", json!([1])),
            counts(HitCountError::Arms {
                counter: "b",
                id: "0".to_string(),
                expected: result.coverage_map.b["0"].len(),
                actual: 1,
            }),
        ),
        (
            without("bT"),
            counts(HitCountError::Length { counter: "bT", expected: truthy.len(), actual: 0 }),
        ),
        (
            edit(&format!("/bT/{logical}"), json!([])),
            counts(HitCountError::Arms {
                counter: "bT",
                id: logical.clone(),
                expected: truthy[logical].len(),
                actual: 0,
            }),
        ),
        (
            edit("/bT", json!({ "99": [1, 1] })),
            counts(HitCountError::UnknownId { counter: "bT", id: "99".to_string() }),
        ),
    ];
    for (runtime, expected) in cases {
        let mut map = result.coverage_map.clone();
        let error = apply_external_counters(&mut map, hash, &counters(&runtime)).unwrap_err();
        assert_eq!(error, expected);
        assert_eq!(serde_json::to_string(&map).unwrap(), unchanged);
    }
}

#[test]
fn an_object_without_function_counters_is_not_a_runtime_object() {
    let error = serde_json::from_str::<ExternalCounters>(r#"{"path":"a.js","hash":"1"}"#);
    assert_eq!(error.unwrap_err().classify(), serde_json::error::Category::Data);
}

/// A caller reads the map from a file, so its `bT` can disagree with its
/// `branchMap`.
#[test]
fn truthy_counts_need_a_branch_of_the_map() {
    let mut map = FileCoverage::from_json(
        r#"{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{},
            "bT":{"9":[0]}}"#,
    )
    .unwrap();
    let counters = counters(&json!({ "hash": "1", "f": [], "bT": { "9": [3] } }));
    assert_eq!(
        apply_external_counters(&mut map, "1", &counters).unwrap_err(),
        ExternalCountersError::Counts(HitCountError::UnknownId {
            counter: "bT",
            id: "9".to_string()
        })
    );
}

#[test]
fn a_count_follows_the_policy_of_the_coverage_map() {
    let options =
        InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::External);
    let result = instrument("function a() {} function b() {}", "f.js", &options).unwrap();
    // A host that knows the file can leave out the path.
    let runtime = json!({ "f": [5_000_000_000_u64, null], "hash": result.coverage_hash });
    let mut map = result.coverage_map;
    apply_external_counters(&mut map, &result.coverage_hash, &counters(&runtime)).unwrap();
    assert_eq!((map.f["0"], map.f["1"]), (u32::MAX, 0));
}

/// The composed map can name an original source, and the runtime object has the
/// same path.
#[test]
fn counters_of_a_composed_map_apply() {
    let input = r#"{"version":3,"sources":["src/a.ts"],"names":[],"mappings":"AAAA;AACA"}"#;
    let options = InstrumentOptions::default()
        .with_coverage_map_storage(CoverageMapStorage::External)
        .with_input_source_map(Some(
            InputSourceMap::new(input)
                .with_coverage(InputMapCoverage::Compose { range_ends: RangeEnds::default() }),
        ));
    let result = instrument("function f() {}\nf();", "dist/a.js", &options).unwrap();
    let node = eval_in_node_worker(&format!(
        "{}\n;console.log(JSON.stringify(Object.values(globalThis.__coverage__)[0]));",
        result.code
    ));
    assert!(node.ok, "{}", node.stderr);
    let mut map = result.coverage_map;
    assert_eq!(map.path, "src/a.ts");
    let counters: ExternalCounters = serde_json::from_str(&node.stdout).unwrap();
    apply_external_counters(&mut map, &result.coverage_hash, &counters).unwrap();
    assert_eq!(map.f.values().copied().collect::<Vec<_>>(), [1]);
}
