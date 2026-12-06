//! Integration tests for opt-in per-function wall-time instrumentation:
//! sync and async self/total time, error and unhandled-rejection preservation,
//! cross-file sync stacks, sampling fast path, function shapes, source maps,
//! and scoping edge cases.

use std::process::Command;

use oxc_coverage_instrument::{
    InstrumentError, InstrumentOptions, WALL_TIME_VARIABLE, WallTimeOptions, instrument,
};
use serde_json::Value;

use crate::common::assert_reparses;

fn wall_time(sample_rate: f64) -> InstrumentOptions {
    InstrumentOptions::default().with_wall_time(Some(WallTimeOptions::new(sample_rate)))
}

fn instrumented(source: &str, filename: &str, options: &InstrumentOptions) -> String {
    let result = instrument(source, filename, options).expect("instrument");
    assert_reparses(&result.code, filename);
    result.code
}

/// Execute `code` followed by `driver` in Node and parse the JSON it prints.
fn run_node(code: &str, driver: &str) -> Value {
    let script = format!(
        "{code}\n;(async () => {{ {driver} }})().catch((error) => {{ console.error(error); process.exit(1); }});"
    );
    let output = Command::new("node")
        .arg("--input-type=commonjs")
        .arg("--eval")
        .arg(script)
        .output()
        .expect("node must be available");
    assert!(output.status.success(), "node failed: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("driver prints JSON")
}

/// The `fnMap` id string of the function named `name`.
fn fn_id(source: &str, filename: &str, options: &InstrumentOptions, name: &str) -> String {
    let result = instrument(source, filename, options).expect("instrument");
    result
        .coverage_map
        .fn_map
        .iter()
        .find(|(_, entry)| entry.name == name)
        .map_or_else(|| panic!("no fnMap entry named {name}"), |(id, _)| id.clone())
}

const PRINT_STORE: &str = "console.log(JSON.stringify({ wt: globalThis.__fallow_wall_time__?.['wall_time.js'] ?? null, cov: globalThis.__coverage__?.['wall_time.js'] ?? null, keys: globalThis.__fallow_wall_time__ ? Object.keys(globalThis.__fallow_wall_time__) : [] }));";

const BUSY_HELPER: &str =
    "function busy(ms) { const end = performance.now() + ms; while (performance.now() < end) {} }";

#[test]
fn off_by_default_emits_no_wall_time_code() {
    let source = "function f(x) { return x + 1; }\nasync function g(x) { return await x; }";
    let default_result = instrument(source, "wall_time.js", &InstrumentOptions::default()).unwrap();
    let none_result =
        instrument(source, "wall_time.js", &InstrumentOptions::default().with_wall_time(None))
            .unwrap();
    assert_eq!(default_result.code, none_result.code);
    assert_eq!(default_result.coverage_map_json, none_result.coverage_map_json);
    assert!(!default_result.code.contains("finally"), "{}", default_result.code);
    assert!(!default_result.code.contains(WALL_TIME_VARIABLE), "{}", default_result.code);
}

#[test]
fn rejects_invalid_sample_rates() {
    for bad in [0.0, -0.01, -1.0, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e-12] {
        let err = instrument("function f() { return 1; }", "wall_time.js", &wall_time(bad))
            .expect_err(&format!("rate {bad} must be rejected"));
        assert!(
            matches!(err, InstrumentError::InvalidWallTimeSampleRate(_)),
            "unexpected error for {bad}: {err}"
        );
    }
}

#[test]
fn records_sync_samples_total_self_and_max_without_altering_return_value() {
    let source = "function add(a, b) { return a + b; }";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "add");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "let sum = 0; for (let i = 0; i < 10; i++) sum = add(sum, i); if (sum !== 45) throw new Error('sum ' + sum); {PRINT_STORE}"
        ),
    );
    let wt = &data["wt"];
    assert_eq!(wt["path"], "wall_time.js");
    assert_eq!(wt["hash"], data["cov"]["hash"]);
    assert_eq!(wt["sampleRate"], 1.0);
    assert_eq!(wt["sampleEvery"], 1);
    assert_eq!(data["keys"], serde_json::json!(["wall_time.js"]));
    let entry = &wt["f"][&id];
    assert_eq!(entry["samples"], 10);
    let total = entry["totalMs"].as_f64().unwrap();
    let self_ms = entry["selfMs"].as_f64().unwrap();
    let max_total = entry["maxTotalMs"].as_f64().unwrap();
    assert!(total >= 0.0);
    assert!(self_ms >= 0.0 && self_ms <= total);
    assert!(max_total >= 0.0 && max_total <= total + 1e-9);
}

#[test]
fn sync_nested_calls_subtract_child_time_from_parent_self_time() {
    let source = "\
function inner() { busy(25); return 1; }
function outer() { busy(10); const v = inner(); busy(10); return v + 1; }";
    let options = wall_time(1.0);
    let inner_id = fn_id(source, "wall_time.js", &options, "inner");
    let outer_id = fn_id(source, "wall_time.js", &options, "outer");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data =
        run_node(&code, &format!("if (outer() !== 2) throw new Error('ret'); {PRINT_STORE}"));
    let inner = &data["wt"]["f"][&inner_id];
    let outer = &data["wt"]["f"][&outer_id];
    assert_eq!(inner["samples"], 1);
    assert_eq!(outer["samples"], 1);
    let inner_total = inner["totalMs"].as_f64().unwrap();
    let outer_total = outer["totalMs"].as_f64().unwrap();
    let outer_self = outer["selfMs"].as_f64().unwrap();
    assert!(inner_total >= 20.0, "inner total {inner_total}");
    assert!(outer_total >= 40.0, "outer total {outer_total}");
    assert!(
        outer_total - outer_self >= 20.0,
        "outer self ({outer_self}) must exclude inner ({inner_total}) from outer total ({outer_total})"
    );
    assert!(outer_self >= 15.0 && outer_self <= outer_total, "outer self {outer_self}");
}

#[test]
fn cross_file_nested_calls_subtract_child_time_across_modules() {
    let file_b = "function childWork() { busy(25); return 7; }";
    let file_a = "function parentWork() { busy(10); return childWork() + 1; }";
    let options = wall_time(1.0);
    let child_id = fn_id(file_b, "fileB.js", &options, "childWork");
    let parent_id = fn_id(file_a, "fileA.js", &options, "parentWork");
    let code = format!(
        "{BUSY_HELPER}\n{}\n{}",
        instrumented(file_b, "fileB.js", &options),
        instrumented(file_a, "fileA.js", &options),
    );
    let data = run_node(
        &code,
        "if (parentWork() !== 8) throw new Error('ret'); console.log(JSON.stringify({ keys: Object.keys(globalThis.__fallow_wall_time__).sort(), a: globalThis.__fallow_wall_time__['fileA.js'], b: globalThis.__fallow_wall_time__['fileB.js'] }));",
    );
    assert_eq!(data["keys"], serde_json::json!(["fileA.js", "fileB.js"]));
    let parent_total = data["a"]["f"][&parent_id]["totalMs"].as_f64().unwrap();
    let parent_self = data["a"]["f"][&parent_id]["selfMs"].as_f64().unwrap();
    let child_total = data["b"]["f"][&child_id]["totalMs"].as_f64().unwrap();
    assert!(child_total >= 20.0, "child total {child_total}");
    assert!(parent_total >= 30.0, "parent total {parent_total}");
    assert!(
        parent_total - parent_self >= 20.0,
        "cross-file child ({child_total}) must be subtracted from parent self ({parent_self} vs {parent_total})"
    );
}

#[test]
fn sync_throw_records_time_preserves_error_and_keeps_stack_balanced() {
    let source = "\
function boom(err) { busy(15); throw err; }
function caller(err) { busy(10); return boom(err); }
function after() { busy(15); return 42; }";
    let options = wall_time(1.0);
    let boom_id = fn_id(source, "wall_time.js", &options, "boom");
    let caller_id = fn_id(source, "wall_time.js", &options, "caller");
    let after_id = fn_id(source, "wall_time.js", &options, "after");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!(
            "const sentinel = new RangeError('bad'); let caught = null; try {{ caller(sentinel); }} catch (e) {{ caught = e; }} if (caught !== sentinel) throw new Error('error identity altered'); if (after() !== 42) throw new Error('after'); {PRINT_STORE}"
        ),
    );
    let boom = &data["wt"]["f"][&boom_id];
    let caller = &data["wt"]["f"][&caller_id];
    let after = &data["wt"]["f"][&after_id];
    assert_eq!(boom["samples"], 1);
    assert_eq!(caller["samples"], 1);
    assert_eq!(after["samples"], 1);
    assert!(boom["totalMs"].as_f64().unwrap() >= 10.0);
    let caller_total = caller["totalMs"].as_f64().unwrap();
    let caller_self = caller["selfMs"].as_f64().unwrap();
    assert!(caller_total - caller_self >= 10.0, "caller total {caller_total} self {caller_self}");
    let after_self = after["selfMs"].as_f64().unwrap();
    assert!(after_self >= 10.0, "after self {after_self} should be unaffected by prior throw");
}

#[test]
fn async_await_measures_total_wall_time_and_excludes_awaited_idle_from_self_time() {
    let source = "\
async function work() {
  busy(10);
  await new Promise((r) => setTimeout(r, 40));
  busy(10);
  return 'done';
}";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "work");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!("const v = await work(); if (v !== 'done') throw new Error(v); {PRINT_STORE}"),
    );
    let entry = &data["wt"]["f"][&id];
    assert_eq!(entry["samples"], 1);
    let total = entry["totalMs"].as_f64().unwrap();
    let self_ms = entry["selfMs"].as_f64().unwrap();
    assert!(total >= 50.0, "async total must include await + busy, got {total}");
    assert!(self_ms >= 15.0, "async self must include both sync turns, got {self_ms}");
    assert!(
        total - self_ms >= 30.0,
        "awaited idle time must be excluded from self ({self_ms}) vs total ({total})"
    );
}

#[test]
fn async_nested_sync_children_before_and_after_await_subtracted_from_self_time() {
    let source = "\
function beforeChild() { busy(20); return 1; }
function afterChild() { busy(20); return 2; }
async function asyncFlow() {
  const a = beforeChild();
  await new Promise((r) => setTimeout(r, 30));
  const b = afterChild();
  return a + b;
}
function syncCaller() {
  busy(10);
  return asyncFlow();
}";
    let options = wall_time(1.0);
    let flow_id = fn_id(source, "wall_time.js", &options, "asyncFlow");
    let caller_id = fn_id(source, "wall_time.js", &options, "syncCaller");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!("const v = await syncCaller(); if (v !== 3) throw new Error(v); {PRINT_STORE}"),
    );
    let flow = &data["wt"]["f"][&flow_id];
    let caller = &data["wt"]["f"][&caller_id];
    let flow_total = flow["totalMs"].as_f64().unwrap();
    let flow_self = flow["selfMs"].as_f64().unwrap();
    let caller_total = caller["totalMs"].as_f64().unwrap();
    let caller_self = caller["selfMs"].as_f64().unwrap();
    assert!(flow_total >= 60.0, "flow total {flow_total}");
    assert!(flow_self < 20.0, "flow self ({flow_self}) must exclude sync children and await");
    assert!(
        caller_total >= 60.0,
        "sync caller returning Promise measures until settlement ({caller_total})"
    );
    assert!(
        (5.0..20.0).contains(&caller_self),
        "sync caller self ({caller_self}) must exclude beforeChild and async wait"
    );
}

#[test]
fn concurrent_async_calls_do_not_interfere() {
    let source = "\
async function delay(ms) {
  await new Promise((r) => setTimeout(r, ms));
  return ms;
}";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "delay");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "const res = await Promise.all([delay(45), delay(15)]); if (res[0] !== 45 || res[1] !== 15) throw new Error('res'); {PRINT_STORE}"
        ),
    );
    let entry = &data["wt"]["f"][&id];
    assert_eq!(entry["samples"], 2);
    assert!(entry["maxTotalMs"].as_f64().unwrap() >= 35.0, "{entry}");
    assert!(entry["totalMs"].as_f64().unwrap() >= 50.0, "{entry}");
    assert!(entry["selfMs"].as_f64().unwrap() < 20.0, "{entry}");
}

#[test]
fn async_rejections_preserve_reason_and_unhandled_rejection_semantics() {
    let source = "\
const failLater = (err) => new Promise((_, reject) => setTimeout(() => reject(err), 20));
async function awaitReject(err) { await failLater(err); }
async function relayReject(err) { return failLater(err); }";
    let options = wall_time(1.0);
    let await_id = fn_id(source, "wall_time.js", &options, "awaitReject");
    let relay_id = fn_id(source, "wall_time.js", &options, "relayReject");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "\
const seen = [];
process.on('unhandledRejection', (reason) => {seen}.push(reason.message));
const e1 = new TypeError('caught-await');
try {{ await awaitReject(e1); throw new Error('must reject'); }} catch (e) {{ if (e !== e1) throw new Error('identity'); }}
const e2 = new SyntaxError('caught-relay');
try {{ await relayReject(e2); throw new Error('must reject'); }} catch (e) {{ if (e !== e2) throw new Error('identity'); }}
const e3 = new Error('unhandled-await');
const e4 = new Error('unhandled-relay');
awaitReject(e3);
relayReject(e4);
await new Promise((r) => setTimeout(r, 50));
console.log(JSON.stringify({{ seen: seen.sort(), wt: globalThis.__fallow_wall_time__['wall_time.js'] }}));",
            seen = "seen"
        ),
    );
    assert_eq!(data["seen"], serde_json::json!(["unhandled-await", "unhandled-relay"]));
    let await_entry = &data["wt"]["f"][&await_id];
    let relay_entry = &data["wt"]["f"][&relay_id];
    assert_eq!(await_entry["samples"], 2);
    assert_eq!(relay_entry["samples"], 2);
    assert!(await_entry["totalMs"].as_f64().unwrap() >= 30.0, "{await_entry}");
    assert!(relay_entry["totalMs"].as_f64().unwrap() >= 30.0, "{relay_entry}");
}

#[test]
fn async_try_catch_and_return_inside_try_preserve_js_semantics() {
    let source = "\
const failLater = () => new Promise((_, reject) => setTimeout(() => reject(new Error('nope')), 20));
async function caughtAwait() {
  try {
    await failLater();
  } catch (e) {
    busy(15);
    return e.message;
  }
}
async function uncaughtReturnInTry() {
  try {
    return failLater();
  } catch (e) {
    return 'must-not-catch';
  }
}";
    let options = wall_time(1.0);
    let caught_id = fn_id(source, "wall_time.js", &options, "caughtAwait");
    let try_ret_id = fn_id(source, "wall_time.js", &options, "uncaughtReturnInTry");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!(
            "\
const a = await caughtAwait();
if (a !== 'nope') throw new Error('caughtAwait ' + a);
let rejected = false;
try {{ await uncaughtReturnInTry(); }} catch (e) {{ rejected = e.message === 'nope'; }}
if (!rejected) throw new Error('return inside try must not be caught locally');
{PRINT_STORE}"
        ),
    );
    let caught = &data["wt"]["f"][&caught_id];
    assert_eq!(caught["samples"], 1);
    let caught_total = caught["totalMs"].as_f64().unwrap();
    let caught_self = caught["selfMs"].as_f64().unwrap();
    assert!(caught_total >= 30.0, "caught total {caught_total}");
    assert!(
        caught_self >= 10.0 && caught_total - caught_self >= 15.0,
        "caught self {caught_self} total {caught_total}"
    );

    let try_ret = &data["wt"]["f"][&try_ret_id];
    assert_eq!(try_ret["samples"], 1);
    assert!(try_ret["totalMs"].as_f64().unwrap() >= 15.0, "{try_ret}");
}

#[test]
fn non_async_promise_return_measures_settlement_and_ignores_lazy_thenables_and_shadowed_promise() {
    let source = "\
function returnsPromise() {
  return new Promise((r) => setTimeout(() => r(99), 25));
}
function returnsLazyThenable() {
  let invoked = 0;
  return {
    then(res) { invoked++; res(1); },
    get invoked() { return invoked; }
  };
}
function shadowsPromise(Promise) {
  return Promise + 1;
}";
    let options = wall_time(1.0);
    let promise_id = fn_id(source, "wall_time.js", &options, "returnsPromise");
    let lazy_id = fn_id(source, "wall_time.js", &options, "returnsLazyThenable");
    let shadow_id = fn_id(source, "wall_time.js", &options, "shadowsPromise");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "\
const p = returnsPromise();
if (!(p instanceof Promise)) throw new Error('must return Promise');
if (await p !== 99) throw new Error('val');
const builder = returnsLazyThenable();
if (builder.invoked !== 0) throw new Error('lazy thenable must not be invoked');
if (shadowsPromise(41) !== 42) throw new Error('shadowed Promise');
{PRINT_STORE}"
        ),
    );
    let p_entry = &data["wt"]["f"][&promise_id];
    assert_eq!(p_entry["samples"], 1);
    assert!(p_entry["totalMs"].as_f64().unwrap() >= 20.0, "{p_entry}");
    assert!(p_entry["selfMs"].as_f64().unwrap() < 15.0, "{p_entry}");
    assert_eq!(data["wt"]["f"][&lazy_id]["samples"], 1);
    assert_eq!(data["wt"]["f"][&shadow_id]["samples"], 1);
}

#[test]
fn preserves_this_arguments_super_new_target_directives_and_all_function_shapes() {
    let source = "\
class Base {
  constructor(v) { this.base = v; this.targetName = new.target.name; }
  describe() { return this.base; }
}
class Sub extends Base {
  constructor(v) { super(v); this.sub = v * 2; }
  get value() { return this.sub; }
  set value(v) { this.sub = v; }
  fact(k) { return k <= 1 ? 1 : k * this.fact(k - 1); }
}
const exprFn = function namedExpr(x) { 'use strict'; return x + 1; };
const concise = (x) => x * 3;
const blockArrow = (x) => { return x + 4; };
const asyncConcise = async () => new Promise((r) => setTimeout(() => r(7), 20));
function argCount() { return arguments.length; }
function strictDirective() { 'use strict'; return this; }";
    let options = wall_time(1.0);
    let async_concise_id = fn_id(source, "wall_time.js", &options, "asyncConcise");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "\
const s = new Sub(5);
if (s.base !== 5 || s.targetName !== 'Sub' || s.describe() !== 5) throw new Error('class');
if (s.value !== 10) throw new Error('getter');
s.value = 12;
if (s.value !== 12) throw new Error('setter');
if (s.fact(5) !== 120) throw new Error('recursion');
if (exprFn(2) !== 3) throw new Error('exprFn');
if (concise(4) !== 12) throw new Error('concise');
if (blockArrow(4) !== 8) throw new Error('blockArrow');
if (await asyncConcise() !== 7) throw new Error('asyncConcise');
if (argCount(1, 2, 3) !== 3) throw new Error('arguments');
if (strictDirective() !== undefined) throw new Error('function-level use strict lost');
{PRINT_STORE}"
        ),
    );
    let async_entry = &data["wt"]["f"][&async_concise_id];
    assert_eq!(async_entry["samples"], 1);
    assert!(async_entry["totalMs"].as_f64().unwrap() >= 15.0, "{async_entry}");
    let total_samples: u64 =
        data["wt"]["f"].as_object().unwrap().values().map(|v| v["samples"].as_u64().unwrap()).sum();
    // Base ctor(1) + describe(1) + Sub ctor(1) + getter(2) + setter(1) + fact(5) +
    // exprFn(1) + concise(1) + blockArrow(1) + asyncConcise(1) + inner promise executor(1) +
    // setTimeout arrow(1) + argCount(1) + strictDirective(1) = 19
    assert!(total_samples >= 17, "expected all wrapped functions recorded, got {total_samples}");
}

#[test]
fn skips_generators_and_ignored_functions() {
    let source = "\
function* gen() { yield 1; yield 2; }
async function* agen() { yield 3; }
/* istanbul ignore next */
function ignored() { return 4; }";
    let code = instrumented(source, "wall_time.js", &wall_time(1.0));
    assert!(!code.contains("finally"), "generators and ignored functions must not wrap: {code}");
}

#[test]
fn for_await_records_total_time_without_corrupting_sync_stack() {
    let source = "\
function processChunk(x) { busy(10); return x * 2; }
async function consume() {
  async function* src() {
    await new Promise((r) => setTimeout(r, 15));
    yield 1;
    await new Promise((r) => setTimeout(r, 15));
    yield 2;
  }
  let sum = 0;
  for await (const x of src()) {
    sum += processChunk(x);
  }
  return sum;
}
function checkAfter() { busy(15); return 1; }";
    let options = wall_time(1.0);
    let consume_id = fn_id(source, "wall_time.js", &options, "consume");
    let chunk_id = fn_id(source, "wall_time.js", &options, "processChunk");
    let after_id = fn_id(source, "wall_time.js", &options, "checkAfter");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!("if (await consume() !== 6) throw new Error('sum'); checkAfter(); {PRINT_STORE}"),
    );
    let consume = &data["wt"]["f"][&consume_id];
    let chunk = &data["wt"]["f"][&chunk_id];
    let after = &data["wt"]["f"][&after_id];
    assert_eq!(consume["samples"], 1);
    assert!(consume["totalMs"].as_f64().unwrap() >= 40.0, "{consume}");
    assert_eq!(consume["selfMs"], 0.0, "for-await function keeps selfMs at 0 to protect stack");
    assert_eq!(chunk["samples"], 2);
    assert!(chunk["selfMs"].as_f64().unwrap() >= 15.0, "{chunk}");
    assert_eq!(after["samples"], 1);
    assert!(after["selfMs"].as_f64().unwrap() >= 10.0, "{after}");
}

#[test]
fn sampling_rate_samples_expected_fraction_and_skips_clock_on_unsampled_calls() {
    let source = "function tick(x) { return x + 1; }";
    let options = wall_time(0.1);
    let id = fn_id(source, "wall_time.js", &options, "tick");
    let code = instrumented(source, "wall_time.js", &options);
    let data = run_node(
        &format!(
            "let clockCalls = 0; let fakeNow = 100; const origPerf = globalThis.performance; globalThis.performance = {{ now() {{ clockCalls++; fakeNow += 0.5; return fakeNow; }} }};\n{code}"
        ),
        "for (let i = 0; i < 1000; i++) tick(i); globalThis.performance = origPerf; console.log(JSON.stringify({ clockCalls, wt: globalThis.__fallow_wall_time__['wall_time.js'] }));",
    );
    let wt = &data["wt"];
    assert_eq!(wt["sampleRate"], 0.1);
    assert_eq!(wt["sampleEvery"], 10);
    assert_eq!(wt["f"][&id]["samples"], 100);
    // Exactly 2 performance.now() reads per sampled call (start + end), 0 on the 900 unsampled calls.
    assert_eq!(data["clockCalls"], 200);
    assert!((wt["f"][&id]["totalMs"].as_f64().unwrap() - 50.0).abs() < 1e-6);
    assert!((wt["f"][&id]["selfMs"].as_f64().unwrap() - 50.0).abs() < 1e-6);
}

#[test]
fn falls_back_to_date_now_when_performance_is_unavailable() {
    let source = "function work(x) { return x * 2; }";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "work");
    let code = instrumented(source, "wall_time.js", &options);
    let data = run_node(
        "",
        &format!(
            "const g = {{}}; const fn = new Function('globalThis', 'performance', {code_json} + '\\nreturn work(21);'); const ret = fn(g, undefined); if (ret !== 42) throw new Error('ret'); console.log(JSON.stringify(g.__fallow_wall_time__['wall_time.js']));",
            code_json = serde_json::to_string(&code).unwrap()
        ),
    );
    assert_eq!(data["f"][&id]["samples"], 1);
    assert!(data["f"][&id]["totalMs"].as_f64().unwrap() >= 0.0);
}

#[test]
fn source_map_preserves_original_line_numbers_with_wall_time() {
    let source = "\
function alpha(x) {
  const doubled = x * 2;
  return doubled + 1;
}

async function beta(y) {
  const v = await Promise.resolve(y);
  return v + 3;
}
";
    let options = wall_time(1.0).with_source_map(true);
    let result = instrument(source, "lines.js", &options).expect("instrument");
    assert_reparses(&result.code, "lines.js");
    let sm_json = result.source_map.expect("source map");
    let sm = oxc_sourcemap::SourceMap::from_json_string(&sm_json).expect("valid source map");
    let lookup_table = sm.generate_lookup_table();

    let lookup_original_line = |needle: &str| -> u32 {
        let gen_line = result
            .code
            .lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("missing {needle:?} in:\n{}", result.code));
        let gen_col = result.code.lines().nth(gen_line).unwrap().find(needle).unwrap();
        let token = sm
            .lookup_token(
                &lookup_table,
                u32::try_from(gen_line).unwrap(),
                u32::try_from(gen_col).unwrap(),
            )
            .unwrap_or_else(|| panic!("no mapping for {needle:?}"));
        token.get_src_line() + 1
    };

    assert_eq!(lookup_original_line("const doubled ="), 2);
    assert_eq!(lookup_original_line("doubled + 1"), 3);
    assert_eq!(lookup_original_line("Promise.resolve"), 7);
    assert_eq!(lookup_original_line("v + 3"), 8);
}

#[test]
fn avoids_collisions_with_user_bindings_matching_wall_time_suffixes() {
    let baseline = instrument("function f() { return 1; }", "collide.js", &wall_time(1.0)).unwrap();
    let cov_prefix =
        baseline.code.split("function ").nth(1).unwrap().split('(').next().unwrap().to_string();
    let source = format!(
        "const {cov_prefix}_t = 10; const {cov_prefix}_cd = 20; function f() {{ return {cov_prefix}_t + {cov_prefix}_cd; }}"
    );
    let code = instrumented(&source, "collide.js", &wall_time(1.0));
    let data = run_node(
        &code,
        "if (f() !== 30) throw new Error('collision'); console.log(JSON.stringify(globalThis.__fallow_wall_time__['collide.js'].f['0']));",
    );
    assert_eq!(data["samples"], 1);
}

#[test]
fn monotonic_counters_and_reset_contract() {
    let source = "function ping() { return 1; }";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "ping");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!(
            "\
ping();
const wt = globalThis.__fallow_wall_time__['wall_time.js'];
const s1 = wt.f['{id}'].samples;
ping();
const s2 = wt.f['{id}'].samples;
wt.f = {{}};
ping();
const s3 = wt.f['{id}'].samples;
console.log(JSON.stringify({{ s1, s2, s3 }}));"
        ),
    );
    assert_eq!(data["s1"], 1);
    assert_eq!(data["s2"], 2);
    assert_eq!(data["s3"], 1);
}

fn same_result_with_and_without_wall_time(source: &str, driver: &str) {
    let plain =
        run_node(&instrumented(source, "wall_time.js", &InstrumentOptions::default()), driver);
    let timed = run_node(&instrumented(source, "wall_time.js", &wall_time(1.0)), driver);
    assert_eq!(plain, timed, "wall-time changed the result of {source}");
}

#[test]
fn keeps_conflicting_hoisted_function_declarations_intact() {
    same_result_with_and_without_wall_time(
        "function f() { var x = 1; function x() {} return typeof x; }",
        "console.log(JSON.stringify(f()));",
    );
    same_result_with_and_without_wall_time(
        "function f(c) { function x() {} if (c) { for (var x of [1]) {} } return typeof x; }",
        "console.log(JSON.stringify([f(true), f(false)]));",
    );
    same_result_with_and_without_wall_time(
        "'use strict'; function f() { function x() { return 1; } function x() { return 2; } return x(); }",
        "console.log(JSON.stringify(f()));",
    );
    same_result_with_and_without_wall_time(
        "function f(a) { var r = typeof arguments[0]; function a() {} return [r, typeof a]; }",
        "console.log(JSON.stringify(f(1)));",
    );
    same_result_with_and_without_wall_time(
        "const f = (a) => { function a() {} return typeof a; };",
        "console.log(JSON.stringify(f(1)));",
    );
    // Sloppy Annex B nested block function declaration hoisting
    same_result_with_and_without_wall_time(
        "function f() { function x() { return 1; } { function x() { return 2; } } return x(); }",
        "console.log(JSON.stringify(f()));",
    );
    // Direct eval introducing a `var` with the same name as a top-level function declaration
    same_result_with_and_without_wall_time(
        "function f() { function x() { return 1; } eval('var x = 2'); return x; }",
        "console.log(JSON.stringify(f()));",
    );
}

#[test]
fn non_async_promise_rejection_preserves_unhandled_rejection_and_subclasses() {
    let source = "\
class CustomPromise extends Promise {
  tag() { return 'custom'; }
}
function rejectNative(err) {
  return new Promise((_, reject) => setTimeout(() => reject(err), 15));
}
function returnSubclass() {
  return new CustomPromise((resolve) => setTimeout(() => resolve(7), 10));
}";
    let options = wall_time(1.0);
    let reject_id = fn_id(source, "wall_time.js", &options, "rejectNative");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        "\
const unhandled = [];
process.on('unhandledRejection', (reason) => unhandled.push(reason.message));
rejectNative(new Error('sync-unhandled'));
const sub = returnSubclass();
if (!(sub instanceof CustomPromise) || sub.tag() !== 'custom') throw new Error('subclass lost');
const val = await sub;
if (val !== 7) throw new Error('sub val');
await new Promise((r) => setTimeout(r, 40));
console.log(JSON.stringify({ unhandled, wt: globalThis.__fallow_wall_time__['wall_time.js'] }));",
    );
    assert_eq!(data["unhandled"], serde_json::json!(["sync-unhandled"]));
    let entry = &data["wt"]["f"][&reject_id];
    assert_eq!(entry["samples"], 1);
    assert!(entry["totalMs"].as_f64().unwrap() >= 10.0, "{entry}");
}

#[test]
fn async_thenables_inside_and_outside_try_are_never_double_invoked_or_misrouted() {
    let source = "\
async function statefulOutsideTry() {
  let reads = 0;
  let calls = 0;
  return {
    get then() {
      reads++;
      return (resolve) => { calls++; resolve({ reads, calls }); };
    }
  };
}
async function statefulInsideTry() {
  let calls = 0;
  try {
    return { then(resolve) { calls++; resolve(calls); } };
  } catch {
    return -1;
  }
}
async function throwingThenGetterInsideTry() {
  try {
    return { get then() { throw new Error('getter-boom'); } };
  } catch {
    return 'wrongly-caught';
  }
}";
    let options = wall_time(1.0);
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        "\
const out = await statefulOutsideTry();
const inside = await statefulInsideTry();
let getterErr = null;
try { await throwingThenGetterInsideTry(); } catch (e) { getterErr = e.message; }
console.log(JSON.stringify({ out, inside, getterErr }));",
    );
    assert_eq!(data["out"]["reads"], 1, "outside-try then getter must run once: {data}");
    assert_eq!(data["out"]["calls"], 1, "outside-try then must run once: {data}");
    assert_eq!(data["inside"], 1, "inside-try then must run once: {data}");
    assert_eq!(
        data["getterErr"], "getter-boom",
        "throwing then getter must reject, not enter catch"
    );
}

#[test]
fn await_in_class_extends_and_computed_key_pauses_async_frame() {
    let source = "\
const sleep = (ms, v) => new Promise((r) => setTimeout(() => r(v), ms));
async function makeClass() {
  const C = class extends (await sleep(25, class Base {})) {
    [await sleep(25, 'm')]() { return 1; }
  };
  return new C().m();
}";
    let options = wall_time(1.0);
    let id = fn_id(source, "wall_time.js", &options, "makeClass");
    let data = run_node(
        &instrumented(source, "wall_time.js", &options),
        &format!("if (await makeClass() !== 1) throw new Error('res'); {PRINT_STORE}"),
    );
    let entry = &data["wt"]["f"][&id];
    assert_eq!(entry["samples"], 1);
    let total = entry["totalMs"].as_f64().unwrap();
    let self_ms = entry["selfMs"].as_f64().unwrap();
    assert!(total >= 40.0, "total must include both awaits: {total}");
    assert!(self_ms < 20.0, "self ({self_ms}) must exclude awaited class header delays ({total})");
}

#[test]
fn return_inside_try_finally_includes_finally_work_and_respects_overrides() {
    let source = "\
const sleep = (ms, v) => new Promise((r) => setTimeout(() => r(v), ms));
function syncWithFinally(x) {
  try {
    return x;
  } finally {
    busy(25);
  }
}
async function asyncWithFinallyAwait(x) {
  try {
    return x;
  } finally {
    await sleep(30, 0);
  }
}
async function asyncFinallyOverride() {
  try {
    return sleep(40, 'discarded');
  } finally {
    return 'override';
  }
}";
    let options = wall_time(1.0);
    let sync_id = fn_id(source, "wall_time.js", &options, "syncWithFinally");
    let async_id = fn_id(source, "wall_time.js", &options, "asyncWithFinallyAwait");
    let override_id = fn_id(source, "wall_time.js", &options, "asyncFinallyOverride");
    let code = format!("{BUSY_HELPER}\n{}", instrumented(source, "wall_time.js", &options));
    let data = run_node(
        &code,
        &format!(
            "\
if (syncWithFinally(1) !== 1) throw new Error('sync');
if (await asyncWithFinallyAwait(2) !== 2) throw new Error('async');
if (await asyncFinallyOverride() !== 'override') throw new Error('override');
await sleep(60, 0);
{PRINT_STORE}"
        ),
    );
    let sync_entry = &data["wt"]["f"][&sync_id];
    assert!(sync_entry["totalMs"].as_f64().unwrap() >= 20.0, "{sync_entry}");
    assert!(sync_entry["selfMs"].as_f64().unwrap() >= 20.0, "{sync_entry}");

    let async_entry = &data["wt"]["f"][&async_id];
    assert!(async_entry["totalMs"].as_f64().unwrap() >= 25.0, "{async_entry}");
    assert!(async_entry["selfMs"].as_f64().unwrap() < 15.0, "{async_entry}");

    let override_entry = &data["wt"]["f"][&override_id];
    assert_eq!(override_entry["samples"], 1);
    assert!(
        override_entry["totalMs"].as_f64().unwrap() < 25.0,
        "overridden return must not wait for discarded 40ms promise: {override_entry}"
    );
}
