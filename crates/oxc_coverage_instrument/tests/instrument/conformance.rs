//! Intentional divergences from `istanbul-lib-instrument` and exact field-set
//! contracts. Per-fixture Istanbul shape parity lives in `conformance_suite.rs`.

use oxc_coverage_instrument::{InstrumentOptions, instrument};

fn instrument_js(source: &str, filename: &str) -> oxc_coverage_instrument::InstrumentResult {
    instrument(source, filename, &InstrumentOptions::default()).unwrap()
}

/// Pinned divergence: for an anonymous function expression or a class method,
/// this crate reports the name the JS runtime infers, where
/// istanbul-lib-instrument reports `(anonymous_N)`. The inferred name is what
/// `Function.prototype.name` holds at runtime, which is what stack traces and
/// HTML coverage reports show.
///
/// See the "Differences from istanbul-lib-instrument" section of the README.
/// `scripts/istanbul-diff.mjs` filters `name` out of its comparison so this
/// divergence does not surface there as a regression.
#[test]
fn fn_name_inference_is_intentional_superset() {
    // `const f = function () {}`: istanbul reports "(anonymous_0)".
    let result = instrument_js("const f = function(x) { return x; };", "t.js");
    assert_eq!(result.coverage_map.fn_map["0"].name, "f");

    let result = instrument_js("const arrowExpr = (x) => x;", "t.js");
    assert_eq!(result.coverage_map.fn_map["0"].name, "arrowExpr");

    // `class C { bar(x) {} }`: istanbul reports "(anonymous_0)".
    let result = instrument_js("class C { bar(x) { return x; } }", "t.js");
    assert_eq!(result.coverage_map.fn_map["0"].name, "bar");

    // A computed, non-literal key has no static name to inherit, so both
    // implementations fall back to the anonymous placeholder.
    let result = instrument_js("class C { [Symbol.iterator]() { return 1; } }", "t.js");
    assert!(
        result.coverage_map.fn_map["0"].name.starts_with("(anonymous_"),
        "computed non-literal keys should fall back to (anonymous_N), got {}",
        result.coverage_map.fn_map["0"].name
    );

    // Truly anonymous IIFE: no parent to inherit a name from.
    let result = instrument_js("(function() { return 1; })();", "t.js");
    assert!(
        result.coverage_map.fn_map["0"].name.starts_with("(anonymous_"),
        "bare anonymous fn should produce (anonymous_N), got {}",
        result.coverage_map.fn_map["0"].name
    );
}

/// Pinned divergence: the ES2021 logical-assignment operators (`??=`, `||=`,
/// `&&=`) are instrumented as `binary-expr` branches with two locations, the
/// always-reached left side and the conditionally-assigned right side.
/// istanbul-lib-instrument has no `AssignmentExpression` visitor entry and
/// emits no branch, so it misses a genuine short-circuit conditional. See the
/// "Differences from istanbul-lib-instrument" section of the README.
///
/// If istanbul adds support and produces a different shape (count or type
/// string), that surfaces here rather than as silent double-counting in a real
/// coverage run.
#[test]
fn logical_assignment_is_intentional_branch_superset() {
    // istanbul-lib-instrument's `visitor.js` has no `AssignmentExpression`
    // entry, so its reference count is zero for every operator.
    const ISTANBUL_EXPECTED: usize = 0;
    const OXC_EXPECTED: usize = 1;

    for (op, source) in &[
        ("??=", "function f(a, b) { a ??= b; }"),
        ("||=", "function f(a, b) { a ||= b; }"),
        ("&&=", "function f(a, b) { a &&= b; }"),
    ] {
        let result = instrument_js(source, &format!("logical-assignment-{op}.js"));
        let branches = &result.coverage_map.branch_map;
        assert_eq!(
            branches.len(),
            OXC_EXPECTED,
            "oxc should emit {OXC_EXPECTED} branch for `{op}` (got {}); istanbul emits {ISTANBUL_EXPECTED}",
            branches.len()
        );
        let entry = branches.values().next().unwrap();
        assert_eq!(entry.branch_type, "binary-expr", "`{op}` branch type");
        assert_eq!(entry.locations.len(), 2, "`{op}` branch should have 2 locations (left, right)");
    }
}

/// Istanbul v7 emits exactly `path`, `statementMap`, `fnMap`, `branchMap`,
/// `s`, `f` and `b`.
#[test]
fn conformance_exact_field_set() {
    let result = instrument_js("function f() { return 1; }", "test.js");
    let json = serde_json::to_value(&result.coverage_map).unwrap();
    let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();

    for field in &["path", "statementMap", "fnMap", "branchMap", "s", "f", "b"] {
        assert!(keys.contains(field), "Missing Istanbul field: {field}");
    }

    assert!(
        json.get("_coverageSchema").is_none(),
        "Should not include _coverageSchema (Istanbul v7 doesn't)"
    );
    assert!(json.get("hash").is_none(), "Should not include hash (Istanbul v7 doesn't)");
    assert!(json.get("inputSourceMap").is_none(), "Should not include inputSourceMap");
}
