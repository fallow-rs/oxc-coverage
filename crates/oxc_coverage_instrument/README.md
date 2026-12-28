# oxc_coverage_instrument

Istanbul-compatible JavaScript and TypeScript coverage instrumentation using the
Oxc AST.

> **Unofficial.** Independent community project built on Oxc crates. Not part
> of, affiliated with, or endorsed by the Oxc project.

## Overview

`instrument` parses a source file with `oxc_parser`, identifies every statement,
function, and branch, injects the counter expressions Istanbul reporters expect,
and returns the instrumented code together with the coverage data of the file.
That data serializes to one entry of Istanbul's `coverage-final.json`, which maps
each file path to its entry. The `json` reporters of Jest, Vitest, c8, and nyc
write this format, and nyc and Codecov read it.

`swc-plugin-coverage-instrument` fills this role for SWC. Without an Oxc
equivalent, a tool built on `oxc_parser` that needs coverage instrumentation has
to pull in SWC or Babel.

## Key Features

| Dimension | Constructs |
|:----------|:-----------|
| Statements | Every executable statement |
| Functions | Declarations, expressions, arrows, class methods |
| Branches | `if`/`else`, ternary, `switch`, `&&`/`\|\|`/`??`, `??=`/`\|\|=`/`&&=`, default arguments, optional-chain links |
| Pragmas | `istanbul`, `v8`, and `c8` `ignore next/if/else/file/start/stop` |

On top of instrumentation, the crate re-exports `remap_coverage`,
`remap_coverage_to_map`, and `remap_coverage_map` from
`oxc_coverage_source_maps`, and `FileCoverage`, `Location`, `Position`, and
`parse_coverage_map` from `oxc_coverage_types`. Its `v8_to_istanbul` function
calls the V8 converter of `oxc_coverage_v8`. The reporters are in
`oxc_coverage_reports`, which this crate does not re-export. A consumer on the
default path therefore needs one dependency.

## Architecture

Instrumentation is a single `oxc_traverse` pass over the parsed AST, run after
`SemanticBuilder` has produced the scope tree. The visitor assigns ids, records
byte spans, and injects the counter expressions. The crate converts the spans to
the `Location` entries of the coverage map and adds the coverage setup. Codegen
then emits the rewritten AST and a source map from the instrumented output back
to the input. When an `inputSourceMap` is supplied it is composed with the
codegen map, so downstream remappers resolve positions to the original source.
The suite-level picture is in
[ARCHITECTURE.md](https://github.com/fallow-rs/oxc-coverage/blob/main/ARCHITECTURE.md).

## Usage

```rust
use oxc_coverage_instrument::{instrument, InstrumentOptions};

let source = "function add(a, b) { return a + b; }";
let result = instrument(source, "add.js", &InstrumentOptions::default()).unwrap();

assert_eq!(result.coverage_map.fn_map["0"].name, "add");
println!("{}", result.code);
```

`result.coverage_map_json()` is the JSON text of the initial coverage map, in
which each counter is zero. `result.coverage_hash` is the hash of this text, and
the setup of the instrumented code holds the same data. With
[external coverage maps](#external-coverage-maps), the hash is different and the
setup has the counters only. The setup passes the text to `JSON.parse`. When the
program declares its own `JSON`, the setup normally holds
an object literal. A file with an ignore-file comment has no setup.

Existing coverage data parses back into the same model:

```rust
use oxc_coverage_instrument::parse_coverage_map;

let json = std::fs::read_to_string("coverage-final.json").unwrap();
let map = parse_coverage_map(&json).unwrap();

for (path, coverage) in &map {
    println!("{}: {} statements, {} functions, {} branches",
        path, coverage.s.len(), coverage.f.len(), coverage.b.len());
}
```

### Cargo features

The default build is core coverage, which is Istanbul-compatible
instrumentation, and the TypeScript strip pass. Each optional part is a feature.

| Feature | Adds |
|:--------|:-----|
| `typescript` (default) | `InstrumentOptions::typescript`, `TypeScriptOptions`, and `DecoratorMode`. Adds the `oxc_transformer` dependency. |
| `ast-api` | The experimental host-owned AST entry point and the extension API. |

A caller that supplies only JavaScript can use `default-features = false`. That
build does not compile `oxc_transformer`.

The `typescript` feature adds a field to `InstrumentOptions`. Features are
additive: the struct is `#[non_exhaustive]`, so a new field breaks no caller.

### Options

Start from `InstrumentOptions::default()` and chain the `with_*` methods, one
for each field. The fields are public, so an assignment such as
`options.report_logic = true` also works. A struct literal does not compile
outside this crate.

```rust
use oxc_coverage_instrument::{
    DecoratorMode, InputMapCoverage, InputSourceMap, InstrumentOptions, RangeEnds,
    TypeScriptOptions,
};

// JavaScript from an earlier transform, with coverage in original positions.
let transformed = |input_map_json: String| {
    InstrumentOptions::default().with_source_map(true).with_input_source_map(Some(
        InputSourceMap::new(input_map_json)
            .with_coverage(InputMapCoverage::Compose { range_ends: RangeEnds::NextToken }),
    ))
};

// Raw TypeScript with legacy decorators and metadata.
let typescript = InstrumentOptions::default().with_typescript(Some(
    TypeScriptOptions::new().with_decorators(DecoratorMode::ExperimentalWithMetadata {
        strict_null_checks: true,
    }),
));
```

#### Migration from the `0.22` options

| `0.22` | Now |
|:-------|:----|
| `InstrumentOptions { report_logic: true, ..Default::default() }` | `InstrumentOptions::default().with_report_logic(true)` |
| `input_source_map: Some(json)` | `input_source_map: Some(InputSourceMap::new(json))` |
| `compose_input_source_map: false` | `InputSourceMap::coverage` is `InputMapCoverage::Embed`, the default |
| `compose_input_source_map: true` and `range_ends` | `InputSourceMap::coverage` is `InputMapCoverage::Compose { range_ends }` |
| `compose_output_source_map` | `InputSourceMap::chain_output`, `true` by default |
| `strip_typescript: false` | `typescript: None` |
| `strip_typescript: true` | `typescript: Some(TypeScriptOptions::new())` |
| `decorator_mode` | `TypeScriptOptions::decorators` |
| a dependency with `default-features = false` that strips TypeScript | also enable the `typescript` feature |
| `strict_null_checks` (default `true`) | `DecoratorMode::ExperimentalWithMetadata { strict_null_checks }`, without a default |

The `coverage_map_json` field of `InstrumentResult` and
`InstrumentProgramResult` is a method now: `result.coverage_map_json()`. Use
`result.into_coverage_map_json()` for an owned `String` of an
`InstrumentResult`.

Version `0.22` also had two options for data that Istanbul does not define:

| `0.22` | Now |
|:-------|:----|
| `InstrumentOptions::function_identity_overlay`, `with_function_identity_overlay` | Removed, without a replacement. |
| `InstrumentOptions::wall_time`, `with_wall_time` | Removed. `@fallow-cli/instrument` has wall-time sampling. |
| `WallTimeOptions`, `WALL_TIME_VARIABLE` | Removed. `@fallow-cli/instrument` has wall-time sampling. |
| `InstrumentError::InvalidWallTimeSampleRate` | Removed. `@fallow-cli/instrument` has wall-time sampling. |

### Function counters only

`with_counters(CounterSet::Functions)` adds a counter to each function of `fnMap`
and to nothing else. The instrumented code is smaller and runs fewer increments.
Use it when function coverage is sufficient, for example for code that runs in
production.

```rust
use oxc_coverage_instrument::{CounterSet, InstrumentOptions, instrument};

let options = InstrumentOptions::default().with_counters(CounterSet::Functions);
let result = instrument("function f(a) { return a || 1; }", "f.js", &options).unwrap();

assert_eq!(result.coverage_map.fn_map["0"].name, "f");
assert!(result.coverage_map.statement_map.is_empty());
```

The result is a valid Istanbul `FileCoverage`. Its `statementMap`, `branchMap`,
`s`, and `b` are empty. With equal options, `fnMap` and the function ids are equal
to those of the default, `CounterSet::All`. There is one exception. The eager
composition of an input source map keeps an input map with two sources for a
later remap. When only statements or branches lead to the second source,
`CounterSet::Functions` composes the map and `CounterSet::All` does not. The
function positions then differ.

`track_optional_chain` and `if_consequent_location` describe branches, so they
have no effect. `report_logic` is an error, because it needs branch counters.
`CompatProfile::Istanbul` applies to the function entries.

Pinned by `counter_set.rs`.

### External coverage maps

The coverage map is most of the size of the instrumented code.
`with_coverage_map_storage(CoverageMapStorage::External)` keeps it out of the
code. The setup then has the counters only, and the caller keeps the map of the
result:

```rust
use oxc_coverage_instrument::{CoverageMapStorage, InstrumentOptions, instrument};

let options =
    InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::External);
let result = instrument("function f(a) { return a || 1; }", "f.js", &options).unwrap();

assert!(!result.code.contains("fnMap"));
assert!(result.coverage_map_json().contains("fnMap"));
```

```js
globalThis.__coverage__["src/a.js"] = {
  path: "src/a.js",
  s: [1, 0],      // index = statement id
  f: [4],         // index = function id
  b: [[3, 1]],    // index = branch id
  hash: "88c81dc1c3615a18",
};
```

- An id without a counter has `0` in `s` and `f`, and `[]` in `b`.
- `f` is always present. `s` and `b` are absent when the file has no such counter.
- With `report_logic`, `bT` is an object with branch ids as keys.
- `hash` is `result.coverage_hash`. The inline mode has another hash for the same
  file, so the code of both modes can run in one page.

The hash finds stale counters. It is not an identity: two files, or two versions
of one file, can have equal hashes.

No Istanbul tool can read this object without the map. Use the default,
`CoverageMapStorage::Inline`, for such a tool, or apply the counters to the map.

Pinned by `coverage_map_storage.rs`.

### Apply external counters

`apply_external_counters` sets the counts of a runtime object on the map of the
same instrumentation run. The result is a usual Istanbul `FileCoverage`:

```rust
use oxc_coverage_instrument::{
    CoverageMapStorage, ExternalCounters, InstrumentOptions, apply_external_counters, instrument,
};

let options =
    InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::External);
let result = instrument("function f() {}", "f.js", &options).unwrap();
// The JSON text of `__coverage__["f.js"]`, from the runtime.
let runtime = format!(r#"{{"path":"f.js","f":[4],"hash":"{}"}}"#, result.coverage_hash);

let counters: ExternalCounters = serde_json::from_str(&runtime).unwrap();
let mut map = result.coverage_map;
apply_external_counters(&mut map, &result.coverage_hash, &counters).unwrap();
assert_eq!(map.f["0"], 4);
```

- Another hash, another path, a wrong number of counters, and a wrong number of
  branch arms are errors. An error leaves the map as it is.
- The counts replace those of the map. For two runtime objects of one file, apply
  each one to its own copy of the map, then merge the copies.
- `null` is `0`, and a count above `u32::MAX` becomes `u32::MAX`.

Pinned by `external_counters.rs`.

### Experimental AST API

Enable the `ast-api` crate feature to instrument a `Program` and `Scoping`
already owned by an Oxc host. `instrument_program` injects the counters and the
coverage setup into that AST. It returns the updated scoping, the coverage map,
the serialized map, the unhandled pragmas, and an `instrumented` flag. It does
not parse or generate code.

The host owns the surrounding pipeline. TypeScript and JSX must already be in
the intended transform state, and parser or output options do not run those
phases inside this entry point.

The returned program is complete. The setup statements follow the hashbang and
the directive prologue, and every inserted identifier has a symbol or a
reference in the returned scoping. A later Oxc transform or the code generator
can use the program and the scoping as they are. The inserted nodes have empty
spans, so the mappings of the original nodes need no adjustment.

The Oxc printer writes no segment for an empty span. However, it gives a line
without a segment the original position of the segment before it. A line of the
setup or a counter can thus have a mapping when the host prints the program.

```toml
[dependencies]
oxc_coverage_instrument = { version = "0.25", features = ["ast-api"] }
```

#### Migration from `0.22`

Releases up to `0.22` returned the setup as text in
`InstrumentProgramResult::preamble`. The host had to print the program, insert
that text after the hashbang and the directives, and build the semantic data
again. That field is gone, and `InstrumentError::PreambleError` is deprecated
because no code path returns it.

```rust,ignore
// 0.22 and earlier
let result = instrument_program(&allocator, &mut program, scoping, source, path, &options)?;
let body = Codegen::new().build(&program).code;
let code = match &result.preamble {
    Some(preamble) => insert_after_directives(&body, preamble),
    None => body,
};
// The scoping does not know the declarations of the preamble. A later
// transform needs a new parse and a new semantic pass of `code`.

// Now
let result = instrument_program(&allocator, &mut program, scoping, source, path, &options)?;
// `result.instrumented` is `false` for a file with an ignore-file hint.
// The program has the setup, and `result.scoping` describes the program.
let code = Codegen::new().with_scoping(Some(result.scoping)).build(&program).code;
```

The source-to-source `instrument` function uses the same AST pass and owns
parsing, optional TypeScript lowering, codegen, and output source-map
generation. It parses one time, builds the semantic data one time, and prints
one time.

### Extension API

The `ast-api` crate feature also adds `InstrumentExtension`. An extension takes
part in one instrumentation run, for example to wrap function bodies or to add
statements after the coverage setup. Pass it to `instrument_with` for source text or to
`instrument_program_with` for a parsed program.

```rust
use oxc_allocator::Allocator;
use oxc_coverage_instrument::{InstrumentExtension, InstrumentOptions, instrument_with};

struct FunctionIds<'n>(&'n mut Vec<usize>);

impl InstrumentExtension<'_> for FunctionIds<'_> {
    fn enter_function_body(&mut self, function_id: Option<usize>) {
        self.0.extend(function_id);
    }
}

let mut ids = Vec::new();
let allocator = Allocator::default();
let options = InstrumentOptions::default();
let source = "function add(a, b) { return a + b; }";
instrument_with(&allocator, source, "add.js", &options, FunctionIds(&mut ids))?;

assert_eq!(ids, [0]);
```

| Method | When the host calls it |
|:-------|:-----------------------|
| `reserved_binding_suffixes` | Before it picks the name of the coverage function. The program uses none of the reserved names. |
| `begin` | After it picked that name, before it adds a counter. |
| `enter_function_body` | When it enters a function body. The argument is the `fnMap` id of the function, or `None` for a function without a counter. |
| `exit_function_body` | When it leaves a function body, after the counters of that body are in place. |
| `exit_arrow_function_expression` | When it leaves an arrow function, after `exit_function_body` for its body. No other function gets this call. |
| `after_setup` | After it inserted the coverage setup. |

Each method has a default that changes nothing. The documentation of the trait
says what each method can change. The host is generic over the extension, so
`instrument` and `instrument_program` have no call for one. For a file with an
ignore-file hint, the host calls no method.

An extension that needs the global object calls `SetupSite::global_object` in
`after_setup`. The documentation of that method gives the context in which the
expression is correct.

An extension must not decide which counters exist, so it must not change the
state of the host in `TraverseCtx::state`. A host that needs that decision uses the `TransformHooks` trait of
[`oxc_coverage_transform`](https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/README.md).

#### Migration from `0.24`

| `0.24` | Now |
|:-------|:----|
| `InstrumentExtension::coverage_map` | Removed. Read `coverage_map` of the result after the run. See the note below. |
| `CoverageMapFacts` | Removed, without a replacement. |
| `FileCoverage::x_fallow_function_map` | Removed, without a replacement. |
| The function identity overlay of `fallow_coverage_extensions`, from Git | Removed, without a replacement. |
| The wall-time sampling of `fallow_coverage_extensions`, from Git | Removed. `@fallow-cli/instrument` has wall-time sampling. |

The result has the final coverage map. With `InputMapCoverage::Compose`, its path
and positions are those of the original source. The removed hook got the map
before the composition, with the positions of the generated code. The API has no
hook before the composition.

### Composing the input source map eagerly

The default flow is lazy: `instrument()` embeds the `inputSourceMap` and a
downstream remap walks every entry back at report time. Collectors that dump
`window.__coverage__` directly pay that round trip once per collected file. Set
`InputSourceMap::coverage` to `InputMapCoverage::Compose` to fold the map in
during instrumentation instead. The resulting coverage map is keyed by the
original source path, carries original-source positions, and has no
`inputSourceMap`. The runtime `__coverage__` baked into the emitted code is keyed
the same way, so a later remap is a no-op.

An entry drops exactly when the lazy path with
`RemapOptions::new().with_drop_unmapped(true)` would drop it: both resolve each
span through the same `getMapping` lookup, so a statement whose generated column
sits just before its line's first mapping is kept by both. Dropping is unconditional here, because the eager path
bakes positions into the runtime `__coverage__` literal with no later remap
opportunity, and an unmapped entry would otherwise be stranded at a generated
coordinate past the end of the original file.

The composed result therefore keeps the same surviving entries at the same
original-source positions as instrument-without-compose followed by
`remap_coverage` with `RemapOptions::new().with_drop_unmapped(true)`, and the
two are equal when nothing drops. When entries do drop, eager composition and
the map-level remap APIs renumber the surviving ids contiguously, while the
single-file `remap_coverage` preserves original ids including gaps. Istanbul
treats the two shapes as equivalent, because it merges entries by location.

Some input maps cannot compose. The coverage map then keeps the path and the
positions of the input code, and the instrumenter returns no error:

- **Valid JSON that is not a usable source map**, for example a map without a
  source: the coverage map gets the JSON as `inputSourceMap`, and each entry
  stays.
- **A source map with several sources, whose mappings do not lead to exactly one
  of them**: the coverage map gets the `inputSourceMap`, for a later remap.
  Entries without a mapping are dropped.
- **Text that is not JSON**: the coverage map has no `inputSourceMap`, so a
  later remap needs the map from another place.

`range_ends` selects how range ends resolve in this composition.
`RangeEnds::NextToken` is the rule of `istanbul-lib-source-maps`. The output
source map also chains through the input map. Set `InputSourceMap::chain_output`
to `false` when the host chains source maps itself, as Vite does. The output map then points to the source that the
instrumenter received.

## Istanbul conformance

Output is checked against `istanbul-lib-instrument` on a shared fixture corpus
covering every branch type, function form, Unicode columns, pragma boundaries,
hashbangs, directive prologues, binding collisions, class fields, stripped
TypeScript, and edge cases. The corpus lives in `tests/conformance/`. The suite
asserts that statement, function, and branch counts match exactly, that branch
types and per-branch location counts match, that the JSON has the required
Istanbul fields, and that the instrumented output re-parses as valid JavaScript.

CI also compares the coverage maps of both tools over the same corpus under the
strict Istanbul profile, without divergence filters. The `path`, location, name,
type, and initial counter fields must be equal. The check catches span-level and
counter-shape drift which count-only tests miss. It does not compare the
instrumented code.

All `start.column` and `end.column` values in `statementMap`, `fnMap`,
`branchMap`, and `unhandledPragmas` are UTF-16 code units (JavaScript string
indices), matching Babel and `istanbul-lib-instrument`. Sources containing
non-ASCII characters (`π`, accented identifiers, emoji) produce the same column
numbers as the reference tool, pinned by the `26-non-ascii-identifiers.js`
fixture.

### Strict Istanbul compatibility profile

Set `with_compat(Some(CompatProfile::Istanbul))` in Rust or `compat: 'istanbul'` in
Node.js when the coverage shape must match `istanbul-lib-instrument` exactly.
The profile disables logical-assignment and optional-chain branches, uses
`(anonymous_N)` for inferred function names, truncates class and object method
declaration spans to the first character of the method, and emits Istanbul's
empty synthetic `else` locations. Explicitly named functions keep their names.

The profile reads only the `istanbul ignore next`, `if`, `else`, and `file`
pragmas, and reports the `v8`, `c8`, `start`, `stop`, and `/*!` forms in
`unhandledPragmas`. Each pragma applies to the node that Babel attaches it to
(see difference 8). There is one exception. For a decorated `abstract class`
without `export` before its decorators, Babel reads the pragma before `abstract`
and not the one before the decorator. This profile does the opposite.

The profile is authoritative over the individual extension options. In
particular, optional-chain tracking and callback-argument name inference remain
off under the profile. `ignore_class_methods` matches only the methods with an
identifier key, as in Istanbul, and not `'name'() {}`. With no profile, all
existing Oxc defaults and the extensions below remain unchanged.

## Differences from istanbul-lib-instrument

### 1. Logical-assignment operators are instrumented as branches

`x ??= y`, `x ||= y`, and `x &&= y` each contain a short-circuit conditional:
the right-hand side is evaluated, and the assignment happens, only when the left
operand matches the operator's polarity. This instrumenter emits one
`binary-expr` branch entry per logical assignment with two locations, left
always reached and right conditional. `istanbul-lib-instrument` has no
`AssignmentExpression` visitor entry and emits no branches for these operators.

The strict Istanbul profile disables these entries.

Pinned by `conformance.rs::logical_assignment_is_intentional_branch_superset`.

A codebase that uses `??=`, `||=`, or `&&=` heavily will see a higher branch
denominator, and so a slightly lower branch percentage, after switching from
`@vitest/coverage-istanbul`. To rebaseline CI thresholds:

```bash
vitest run --coverage --coverage.reporter=json-summary
jq '.total.branches.pct' coverage/coverage-summary.json
```

### 2. Inferred function names over `(anonymous_N)`

For an anonymous function expression assigned to a binding or declared as a
class method, this instrumenter uses the name the JavaScript runtime assigns to
`Function.prototype.name`:

| Source | `fnMap[].name` here | istanbul |
|---|---|---|
| `const f = function() {}` | `f` | `(anonymous_0)` |
| `const g = () => 1` | `g` | `(anonymous_0)` |
| `x = () => 1` | `x` | `(anonymous_0)` |
| `o.x = (function() {})` | `x` | `(anonymous_0)` |
| `const f = function g() {}` | `g` | `g` |
| `class C { bar() {} }` | `bar` | `(anonymous_0)` |
| `(function() {})()` | `(anonymous_0)` | `(anonymous_0)` |

Pinned by `conformance.rs::fn_name_inference_is_intentional_superset`.

The strict Istanbul profile uses `(anonymous_N)` instead.

### 3. Full method-key spans in `fnMap[*].decl`

For class and object methods with a non-computed key, the whole key is the
declaration span. `istanbul-lib-instrument` marks only the first character of
the method, which can be a decorator or a modifier, so
`class C { static bar() {} }` gives `bar` here and `s` there. A computed key
keeps the one-character marker. The default-profile check accepts a key span only
between that marker and the body. It still pins the line, the body `loc`, and
every non-method declaration span.

The strict Istanbul profile uses the truncated span.

### 4. Real coordinates for synthetic `else` arms

For an `if` with no `else`, `istanbul-lib-instrument` records the synthetic
alternate slot as `{ start: {}, end: {} }`. This instrumenter anchors it as a
real zero-width `Location` at the consequent's end. Reporters that read
`loc.start.line` on every arm crash on the empty form; real coordinates make the
slot safe to walk without special-casing. The same applies to the surviving arm
when `/* istanbul ignore if */` drops the consequent of a no-else `if`.

The strict Istanbul profile emits the empty Istanbul location.

### 5. Optional-chain short-circuits tracked as branches

Receiver-safe `?.` links appear in `branchMap` as `optional-chain` entries with
two arms: arm 0 when the observed value is `null` or `undefined` and the link
short-circuits, arm 1 when it continues. The location of arm 0 is the observed
value, and that of arm 1 is the link. Receiver-bound optional calls such as
`object.method?.()` stay native so instrumentation preserves their `this`
binding. `istanbul-lib-instrument` does not track optional chains. Reporters
that walk `branchMap` by shape pick the entries up automatically; reporters
that hard-code the Istanbul type names need to learn the label.

Set `with_track_optional_chain(false)` to opt out. Optional chains are then left
native, with no `_oc` helper and no `optional-chain` branches.
`istanbul-lib-instrument` also records no branch for `?.`. The option removes
the per-operand helper call in optional-chain-dense code. Statement, function,
and other branch coverage are unaffected. Defaults to `true`.

The strict Istanbul profile always leaves optional chains native.

### 6. Callback-argument names from the callee (off by default)

Section 2 recovers names from a binding. A function passed directly as a call or
`new` argument has no binding, so both instrumenters fall back to
`(anonymous_N)`. In callback-heavy code (route handlers, `.map`, `.filter`,
promise `.then`, `describe`, `it`, `new Promise`) that fallback dominates the
`fnMap`.

Set `with_name_callback_arguments(true)` to name these from the callee:

| Source | with the option | default |
|---|---|---|
| `arr.map((x) => x)` | `map` | `(anonymous_0)` |
| `el.addEventListener("click", () => {})` | `addEventListener` | `(anonymous_0)` |
| `new Promise((resolve) => {})` | `Promise` | `(anonymous_0)` |
| `(function () {})()` | `(anonymous_0)` | `(anonymous_0)` |

Only the callee is used, never a sibling string argument such as a route path or
a test description: the traversal ancestor for an argument position exposes the
callee but not the other arguments. A binding name and an explicit named
function expression both take precedence; this only replaces the
`(anonymous_N)` fallback. Because the name comes from the callee rather than a
running counter, it is stable across rebuilds, where the `(anonymous_N)` index
renumbers whenever an unrelated function is added. Defaults to `false`, so
default output keeps the `(anonymous_N)` name of Istanbul for these callbacks.

### 7. Anonymous class-field values lose inferred runtime names

Class-field initializer counters use Istanbul-style sequence wrapping:
`field = (++cov.s[N], function () {})`. The wrapper keeps the counter inside
the original field and therefore does not add enumerable properties or change
`Object.keys()` output. It also prevents JavaScript NamedEvaluation from
inferring `"field"` as the anonymous function, arrow, or class value's runtime
`name`; those values keep an empty name after instrumentation. Explicitly named
function and class expressions keep their declared names.

Pinned by `integration.rs::sequence_wrapped_class_field_functions_are_anonymous`
and the per-kind class-field runtime counter tests.

The `default-arg` counter wraps a default value the same way, so an anonymous
function default of a parameter or a destructuring target
(`({ a = () => 1 } = o)`) also keeps an empty runtime `name`. Istanbul does the
same.

The right side of a logical assignment (`a ??= () => 1`) also has a counter in
the default profile. An anonymous function there keeps the runtime `name` that
JavaScript gives it. The strict Istanbul profile does not wrap it.

### 8. Ignore pragmas that reach further than in Istanbul

These `ignore next` placements ignore more than Istanbul does:

| Source | Here | istanbul |
|---|---|---|
| `({ /* istanbul ignore next */ a: b \|\| c })` | value ignored | counted |
| `var { /* istanbul ignore next */ a = 1 } = o` | default ignored | counted |
| `switch (x) { case 1: /* istanbul ignore next */ y(); }` | case ignored | `y()` ignored |
| `class A { static /* istanbul ignore next */ m() {} }` | method ignored | counted |
| `if (a) {} /* istanbul ignore else */ else if (b) {} else {}` | inner `else` ignored | no effect |
| `if (a) {} /* istanbul ignore next */ else if (b) {}` | `else if` ignored | no effect |
| `if (x) { /* istanbul ignore next */ }` then `{ a(); }` | next block ignored | no effect |
| `<a /* istanbul ignore next */ b={() => 1} />` | attribute ignored | counted |
| `<a>{/* istanbul ignore next */ b.map(() => 1)}</a>` | child ignored | counted |
| `class A extends /* istanbul ignore next */ (b \|\| c) {}` | superclass ignored | counted |
| `switch (x) { case 1: const f = /* istanbul ignore next */ () => 1; }` | function ignored | counted |
| `@dec /* istanbul ignore next */ export class A {}` | class ignored | counted |
| `x = /* istanbul ignore next */ <T>(x: T) => x` | arrow ignored | counted |
| `/* istanbul ignore next */ namespace N { a(); }` | namespace ignored | counted |

The `switch` row also applies to a declaration in a class static block, in a
namespace body and after a label. A pragma after a modifier (`static`, `get`, `set`, `async`, `*`) applies to the
method. A pragma before `else if` applies to the chained `if`, and a pragma
alone in an empty block applies to the next block or JSX element. This
instrumenter also reads the `v8 ignore` and `c8 ignore` forms and the `/*!`
legal-comment form at every placement. The strict Istanbul profile does none of
this and follows Istanbul.

All other placements follow Istanbul in both profiles. Istanbul wraps some
values in a counter with Babel's `replaceWith`, which moves the leading
comments of the value to the wrapper, so an `ignore next` before such a value
has no effect: `var x = /* istanbul ignore next */ a || b` keeps its branch,
and `class A { m = /* istanbul ignore next */ () => 1 }` keeps its function. A
pragma before a whole default, conditional, or logical expression ignores
everything in it: `function f(/* istanbul ignore next */ x = () => 1) {}`
ignores the arrow too. The same holds for a pragma before a block body, a
`catch`, `finally` or `try` block, a variable declarator
(`var /* .. */ a = b || c`), a variable declaration (`export /* .. */ const a =
b || c`), or a class declaration (`export default /* .. */ class {}`). A pragma
before a decorator (`/* .. */ @dec export class A {}`) ignores the class and its
decorators. A class expression stays counted. Before the expression of a concise
arrow body, the pragma ignores that expression but not the statement counter of
the body: `() => /* istanbul ignore next */ a || b` keeps its statement and
loses its branch.

### 9. Consequent location for arm 0 of an `if` (off by default)

`istanbul-lib-instrument` records the whole `IfStatement` as the location of
arm 0 of an `if` branch. Arm 0 then covers the condition and the `else` too, so
a consumer cannot read from `branchMap` which lines run only when the
condition is true. Set `with_if_consequent_location(true)` (npm:
`ifConsequentLocation`) to record the consequent instead:

| Location | default | with the option |
|---|---|---|
| branch `loc` | the whole `if` | the whole `if` |
| arm 0 | the whole `if` | the consequent block or statement |
| arm 1, with `else` | the alternate | the alternate |
| arm 1, no `else` | zero width at the consequent end | the same |

For `if (a) return;` arm 0 is `return;`. In an `else if` chain, arm 1 of the
outer branch is the inner `if`, and arm 0 of the inner branch is its own
consequent. The option changes no counter, no statement or function entry, and
no other branch type. V8 conversion already resolves arm 0 against the
consequent body, so its counts do not change. Defaults to `false`, because
reporters that highlight arm 0 expect the Istanbul range. The strict Istanbul
profile ignores the option.

Pinned by `if_consequent_location.rs`.

### 10. Statements for enums and namespaces with the strip pass

With `typescript` set, the strip pass lowers `enum` and `namespace` before the
counters go in. Each lowered enum, each enum member and each lowered namespace
then has a statement at its source location. Istanbul adds no statement counter
for an enum declaration, its members, or a namespace declaration. Both profiles
have these statements. The lowered code adds no function and no branch.

This crate is the entry point of the oxc-coverage suite; the source-map,
V8, and reporting layers live in sibling crates.
