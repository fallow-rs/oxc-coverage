//! Tests for `InstrumentOptions::coverage_map_storage`:
//! `CoverageMapStorage::External` keeps the location maps out of the code and
//! stores the counters in arrays.

use oxc_coverage_instrument::{
    CounterSet, CoverageMapStorage, InstrumentOptions, InstrumentResult, InstrumentSourceType,
    instrument,
};
use serde_json::{Value, json};

use crate::common::eval_in_node_worker;

fn external() -> InstrumentOptions {
    InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::External)
}

fn run_instrument(source: &str, path: &str, options: &InstrumentOptions) -> InstrumentResult {
    instrument(source, path, options).unwrap()
}

/// Run `code` in one global and return the coverage object of `path`.
fn coverage_after(code: &str, path: &str) -> Value {
    let key = serde_json::to_string(path).unwrap();
    let run = eval_in_node_worker(&format!(
        "{code}\n;console.log(globalThis.JSON.stringify(globalThis.__coverage__[{key}]));"
    ));
    assert!(run.ok, "{}", run.stderr);
    serde_json::from_str(&run.stdout).unwrap()
}

#[test]
fn inline_is_the_default() {
    let source = "const f = (a = 1) => a ? b?.c : d ?? 2;";
    let implicit = run_instrument(source, "f.js", &InstrumentOptions::default());
    let options =
        InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::Inline);
    let explicit = run_instrument(source, "f.js", &options);
    assert_eq!(implicit.code, explicit.code);
    assert_eq!(implicit.coverage_hash, explicit.coverage_hash);
}

#[test]
fn the_runtime_object_has_the_counters_of_the_inline_mode_and_no_map() {
    let source = "
        function pick(a, b) { if (a && b) { return a?.x ?? b; } return a || b; }
        pick(1, 2); pick(0, 3); pick({ x: 4 }, 5);
        for (let i = 0; i < 12; i++) i % 2 ? pick() : pick(i);
    ";
    let inline = InstrumentOptions::default().with_report_logic(true);
    let expected = run_instrument(source, "pick.js", &inline);
    let result = run_instrument(source, "pick.js", &external().with_report_logic(true));
    assert_eq!(result.coverage_map_json(), expected.coverage_map_json());

    let expected = coverage_after(&expected.code, "pick.js");
    let actual = coverage_after(&result.code, "pick.js");
    let keys: Vec<_> = actual.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["b", "bT", "f", "hash", "path", "s"]);
    assert_eq!(actual["path"], "pick.js");
    assert_eq!(actual["hash"], result.coverage_hash.as_str());
    assert_eq!(actual["bT"], expected["bT"]);
    for kind in ["s", "f", "b"] {
        let counts = expected[kind].as_object().unwrap();
        assert_eq!(actual[kind].as_array().unwrap().len(), counts.len(), "{kind}");
        for (id, count) in counts {
            assert_eq!(&actual[kind][id.parse::<usize>().unwrap()], count, "{kind}[{id}]");
        }
    }
}

#[test]
fn an_array_without_an_entry_is_absent_except_for_functions() {
    let run = |source: &str, options: &InstrumentOptions| {
        coverage_after(&run_instrument(source, "a.js", options).code, "a.js")
    };
    let hash = |source: &str, options: &InstrumentOptions| {
        run_instrument(source, "a.js", options).coverage_hash
    };
    let functions = external().with_counters(CounterSet::Functions);
    assert_eq!(
        run("let a = 1;", &functions),
        json!({ "path": "a.js", "f": [], "hash": hash("let a = 1;", &functions) })
    );
    assert_eq!(
        run("(() => 1)();", &functions),
        json!({ "path": "a.js", "f": [1], "hash": hash("(() => 1)();", &functions) })
    );
    assert_eq!(
        run("let a = 1;", &external()),
        json!({ "path": "a.js", "s": [1], "f": [], "hash": hash("let a = 1;", &external()) })
    );
}

/// A `switch` with every case ignored has no entry in `branchMap`, but it keeps
/// its id.
#[test]
fn a_counter_after_an_id_gap_keeps_its_id() {
    let source = "
        switch (1) { /* istanbul ignore next */ case 1: break; }
        true ? 1 : 2;
    ";
    let result = run_instrument(source, "gap.js", &external());
    let ids: Vec<_> = result.coverage_map.branch_map.keys().map(String::as_str).collect();
    assert_eq!(ids, ["1"], "the fixture must have a gap");
    assert_eq!(coverage_after(&result.code, "gap.js")["b"], json!([[], [1, 0]]));
}

#[test]
fn the_two_storage_modes_do_not_share_an_object() {
    let source = "(() => 1)();";
    let inline = run_instrument(source, "a.js", &InstrumentOptions::default());
    let external = run_instrument(source, "a.js", &external());
    assert_ne!(inline.coverage_hash, external.coverage_hash);

    // Each script has its own scope, as two modules have.
    let load = |first: &str, second: &str| {
        coverage_after(&format!("(() => {{{first}}})();\n(() => {{{second}}})();"), "a.js")
    };
    // A second run of one mode reuses the object, so its count is 2.
    assert_eq!(load(&external.code, &external.code)["f"], json!([2]));
    assert_eq!(load(&inline.code, &external.code)["f"], json!([1]));
    assert_eq!(load(&external.code, &inline.code)["f"], json!({ "0": 1 }));
}

/// A classic script declares its coverage function as a global, so a second
/// script can replace it.
#[test]
fn a_function_of_one_mode_counts_in_its_own_object_after_a_script_of_the_other() {
    let run = |options: InstrumentOptions| {
        let options = options.with_source_type(Some(InstrumentSourceType::Script));
        run_instrument("globalThis.f = (a) => (a ? 1 : 0);", "a.js", &options)
    };
    let inline = run(InstrumentOptions::default());
    let external = run(external().with_counters(CounterSet::Functions));
    for (first, second) in [(&inline, &external), (&external, &inline)] {
        // An indirect `eval` runs its text as a script.
        let code = format!(
            "(0, eval)({:?});
            const f = globalThis.f;
            const coverage = globalThis.__coverage__['a.js'];
            (0, eval)({:?});
            f(1);
            console.log(coverage.f[0], globalThis.__coverage__['a.js'].f[0]);",
            first.code, second.code
        );
        let node = eval_in_node_worker(&code);
        assert!(node.ok, "{}", node.stderr);
        assert_eq!(node.stdout.trim(), "1 0");
    }
}

#[test]
fn an_ignored_file_has_no_setup() {
    let source = "/* istanbul ignore file */ function f() {}";
    let result = run_instrument(source, "f.js", &external());
    assert_eq!(result.code, source);
}

#[test]
fn a_path_with_special_characters_and_a_program_with_its_own_json_work() {
    let path = "C:\\dir\\`${x}`\"\n.js";
    let plain = run_instrument("(() => 1)();", path, &external());
    assert_eq!(coverage_after(&plain.code, path)["path"], path);
    let shadowed = run_instrument("let JSON = 1; (() => JSON)();", path, &external());
    let coverage = coverage_after(&shadowed.code, path);
    assert_eq!(coverage["path"], path);
    assert_eq!(coverage["f"], json!([1]));
}
