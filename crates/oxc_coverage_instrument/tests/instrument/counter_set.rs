//! Tests for `InstrumentOptions::counters`: `CounterSet::Functions` adds
//! function counters only and keeps `fnMap` as it is with all counters.

use std::path::Path;

use oxc_coverage_instrument::{
    CompatProfile, CounterSet, InputMapCoverage, InputSourceMap, InstrumentError,
    InstrumentOptions, InstrumentResult, RangeEnds, instrument,
};

use crate::common::{assert_coverage_map_well_formed, assert_reparses, eval_in_node_worker};

fn functions_only(options: &InstrumentOptions) -> InstrumentOptions {
    options.clone().with_counters(CounterSet::Functions)
}

fn fn_map(result: &InstrumentResult) -> String {
    serde_json::to_string(&result.coverage_map.fn_map).unwrap()
}

/// The name and the source of each conformance fixture.
fn fixtures() -> Vec<(String, String)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/fixtures");
    let mut fixtures: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    fixtures.sort();
    assert!(fixtures.len() > 30, "the conformance corpus is missing");
    fixtures
}

#[test]
fn all_is_the_default() {
    let source = "const f = (a = 1) => a ? b?.c : d ?? 2;";
    let implicit = instrument(source, "f.js", &InstrumentOptions::default()).unwrap();
    let options = InstrumentOptions::default().with_counters(CounterSet::All);
    let explicit = instrument(source, "f.js", &options).unwrap();
    assert_eq!(implicit.code, explicit.code);
    assert_eq!(implicit.coverage_map_json(), explicit.coverage_map_json());
}

#[test]
fn functions_keep_the_fn_map_of_all_counters() {
    let defaults = InstrumentOptions::default();
    let profiles = [
        defaults.clone(),
        defaults.clone().with_name_callback_arguments(true),
        defaults.clone().with_ignore_class_methods(vec!["render".to_string()]),
        defaults.with_compat(Some(CompatProfile::Istanbul)),
    ];
    for (name, source) in fixtures() {
        for options in &profiles {
            let all = instrument(&source, &name, options).unwrap();
            let functions = instrument(&source, &name, &functions_only(options)).unwrap();
            assert_eq!(fn_map(&functions), fn_map(&all), "{name}: {options:?}");
            assert!(functions.coverage_map.statement_map.is_empty(), "{name}: statementMap");
            assert!(functions.coverage_map.branch_map.is_empty(), "{name}: branchMap");
            assert_coverage_map_well_formed(&functions, &name);
            assert_reparses(&functions.code, &name);
        }
    }
}

#[test]
fn functions_count_calls_and_nothing_else() {
    let source = "
        const pick = (a = () => 0) => (a ? a?.b ?? 1 : 2);
        class Store { value = pick(1); get size() { return 1; } #run() {} go() { this.#run(); } }
        const store = new Store();
        store.go(); store.go(); store.size;
        let late; late ??= function () { return pick.name + late.name; };
        for (const x of [1, 2]) if (x > 1) late();
        switch (late()) { case 'picklate': console.log('named'); break; default: }
    ";
    let result =
        instrument(source, "calls.js", &functions_only(&InstrumentOptions::default())).unwrap();
    let names: Vec<_> = result.coverage_map.fn_map.values().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["pick", "a", "get size", "go", "(anonymous_4)"]);

    let run = eval_in_node_worker(&format!(
        "{}\nconst {{ s, f, b, bT }} = globalThis.__coverage__['calls.js'];
        console.log(JSON.stringify({{ s, f, b, bT }}));",
        result.code
    ));
    assert!(run.ok, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "named\n{\"s\":{},\"f\":{\"0\":1,\"1\":0,\"2\":1,\"3\":2,\"4\":2},\"b\":{}}\n"
    );
}

#[test]
fn functions_reject_logic_tracking() {
    let options = functions_only(&InstrumentOptions::default().with_report_logic(true));
    let error = instrument("a || b;", "a.js", &options).unwrap_err();
    assert!(matches!(error, InstrumentError::IncompatibleOptions(_)), "{error}");
}

#[test]
fn functions_leave_an_ignored_file_unchanged() {
    let source = "/* istanbul ignore file */ function f() {}";
    let result =
        instrument(source, "f.js", &functions_only(&InstrumentOptions::default())).unwrap();
    assert_eq!(result.code, source);
    assert!(result.coverage_map.fn_map.is_empty());
}

/// The input map gives the statement of line 1 to `src/b.ts` and the function
/// of line 2 to `src/a.ts`. With all counters, the coverage map has two sources
/// and keeps the input map. With function counters, only `src/a.ts` is left.
#[test]
fn functions_compose_a_map_whose_second_source_has_statements_only() {
    let source = "run();\nfunction f() {}\n";
    let input =
        r#"{"version":3,"sources":["src/a.ts","src/b.ts"],"names":[],"mappings":"ACAA;ADAA"}"#;
    let options = InstrumentOptions::default().with_input_source_map(Some(
        InputSourceMap::new(input)
            .with_coverage(InputMapCoverage::Compose { range_ends: RangeEnds::default() }),
    ));

    let all = instrument(source, "bundle.js", &options).unwrap().coverage_map;
    assert_eq!(all.path, "bundle.js");
    assert!(all.input_source_map.is_some());
    assert_eq!(all.fn_map["0"].decl.start.line, 2);

    let functions = instrument(source, "bundle.js", &functions_only(&options)).unwrap();
    let functions = functions.coverage_map;
    assert_eq!(functions.path, "src/a.ts");
    assert!(functions.input_source_map.is_none());
    assert_eq!(functions.fn_map["0"].decl.start.line, 1);
}
