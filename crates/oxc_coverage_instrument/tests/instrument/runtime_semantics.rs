//! Programs whose result the counters can change.
//!
//! Each test runs a program with and without coverage. The two runs must print
//! the same text.

use oxc_coverage_instrument::{InstrumentOptions, InstrumentSourceType, instrument};

use crate::common::eval_in_node_worker;

fn assert_same_output(source: &str, options: InstrumentOptions) {
    let original = eval_in_node_worker(source);
    assert!(original.ok, "the program runs without coverage: {}\n{source}", original.stderr);

    let options = options.with_source_type(Some(InstrumentSourceType::Script));
    let code = instrument(source, "semantics.js", &options).expect("instrument the program").code;
    let covered = eval_in_node_worker(&code);
    assert!(covered.ok, "{}\n{code}", covered.stderr);
    assert_eq!(covered.stdout, original.stdout, "{code}");
}

/// In a `with` body, a call of a plain name can have the object as its `this`.
#[test]
fn an_optional_call_in_a_with_body_keeps_its_receiver() {
    let object = "const o = { f() { return this === o; }, eval() { return this === o; } };";
    for call in [
        "with (o) console.log(f?.());",
        "with (o) { console.log((f)?.(), eval?.('0')); }",
        "with (o) { console.log((() => f?.())()); }",
        "with (o) { with ({}) console.log(f?.()); }",
        "with ({ g: o.f?.() }) console.log(g);",
    ] {
        assert_same_output(&format!("{object}\n{call}"), InstrumentOptions::default());
    }
}

#[test]
fn a_logical_assignment_names_an_anonymous_function() {
    for source in [
        "let a, b = null, c = 1; a ||= function () {}; b ??= () => 1; c &&= class {};\n\
         console.log(a.name, b.name, c.name);",
        "let a; a ||= (() => 1); console.log(a.name, a());",
        "let a; a ||= class { static own = this.name; }; console.log(a.name, a.own);",
        "let __proto__; __proto__ ||= function () {}; console.log(__proto__.name);",
        "function F() { let a; a ??= () => this; return a() === this; } console.log(new F() && F.call({}));",
        // No name: the target is a member or parenthesized, or the function has its own name.
        "const o = {}; o.a ||= function () {}; let b, c; b ||= function own() {};\n\
         (c) ||= class { static me = this.name; };\n\
         console.log(JSON.stringify(o.a.name), b.name, JSON.stringify(c.me));",
    ] {
        assert_same_output(source, InstrumentOptions::default());
    }
}

/// The truthy-value helper tests whether an operand is an empty object. That
/// test must not run code of the operand that changes the result.
#[test]
fn report_logic_does_not_change_the_operand() {
    for source in [
        "let reads = 0; const o = { get x() { reads++; return 1; } }; const r = o || 1; console.log(reads, r === o);",
        "const o = { get x() { throw new Error('getter'); } }; console.log((o || 1) === o);",
        // The trap has a logical expression, so the helper calls itself.
        "const p = new Proxy({ z: 1 }, { ownKeys(t) { return Reflect.ownKeys(t || {}); } }); console.log((p || 1) === p);",
        "const { proxy, revoke } = Proxy.revocable({}, {}); revoke(); const r = proxy || 1; console.log(typeof r);",
        "const p = new Proxy({}, { getPrototypeOf() { throw new Error('trap'); } }); console.log(p && 1);",
        "let n = 0; const p = new Proxy([], { get(t, k) { return k === 'length' ? { valueOf() { n++; return 1; } } : t[k]; } }); console.log(Boolean(p && 1), n);",
    ] {
        assert_same_output(source, InstrumentOptions::default().with_report_logic(true));
    }
}
