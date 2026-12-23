# Architecture

This document describes the high-level structure of the oxc-coverage suite: how
source flows through the crates, what each crate owns, and which concerns cut
across all of them. For usage, see the README of the crate you need.

## Bird's Eye View

Coverage instrumentation is an AST transform. No regular expression rewrites
the input source, and no step edits the printed output. The counters and the
coverage setup are both AST nodes, so the printer writes them and the source
map in one pass.

```
source code (JS/TS)
    |
    v
oxc_parser            parse to AST
    |
    v
SemanticBuilder       build scopes, symbols and references
    |
    v
instrument_counters   traverse AST, inject ++cov().s[N] counters
    |
    v
insert_coverage_setup add the declarations the counters call
    |
    v
oxc_codegen           emit instrumented code and source map
    |
    v
instrumented code + coverage map
```

The transform kernel does the two middle steps. It is the crate
[`oxc_coverage_transform`](crates/oxc_coverage_transform/README.md), and it uses
the Oxc AST, semantic and traverse crates only.

- `instrument_counters` is an `oxc_traverse` visitor. It gives each statement,
  function and branch an id, records its byte span, and injects the counter
  expression that increments the matching slot at runtime.
- `insert_coverage_setup` inserts the coverage function and its helpers at the
  start of the program body, after the hashbang and the directives. The
  coverage object is one template literal that `JSON.parse` reads, so the size
  of the setup AST does not grow with the number of counters. A program that
  declares its own `JSON` normally gets an object literal instead.
  The setup reads host globals such as `globalThis`. It does not read a name
  that a root binding of the program makes unusable at that time.

Each generated identifier is a reference to a declared symbol, and each
generated function and block has a scope. The scoping stays valid for the
instrumented program, so a later transform or the printer needs no second
semantic pass. The setup nodes have empty spans, so the mappings of the
original nodes need no adjustment. The Oxc printer gives a generated line
without a segment the original position of the segment before it.
`oxc_coverage_instrument` removes these segments, so the generated code has no
original position in its source map.

### Kernel and adapter

| Responsibility | Kernel (`oxc_coverage_transform`) | Adapter (`oxc_coverage_instrument`) |
|:---------------|:----------------------------------|:------------------------------------|
| Parse, TypeScript strip, print | no | yes |
| Counter placement, ids, function names, ignore pragmas | yes | no |
| Coverage records | byte spans | Istanbul `FileCoverage` with lines and UTF-16 columns |
| Coverage setup | AST, from JSON text of the host | serializes the `FileCoverage` to that JSON |
| Scopes, symbols, references of generated code | yes | no |
| Source maps: output map, input-map composition | no | yes |
| Eager input-map gate (`InputMapCoverage::Compose`) | hook calls only | hook implementation |
| Extension API (`InstrumentExtension`) | hook calls only | yes |
| V8-to-Istanbul conversion | records only | yes |

The kernel is generic over a `TransformHooks` type. With `()`, the compiler
removes each hook call. The adapter passes one hooks type that holds the eager
input-map gate and the extension of the run. The adapter is generic over the
extension, and `()` is the run without one.

The kernel is a published crate, so a bundler or a test runner can be its host
in place of the adapter. Its manifest lists seven Oxc crates and no other
dependency. A kernel file that uses an adapter dependency does not compile. The
crate also holds the host contract tests and a benchmark of the kernel steps.

When an `inputSourceMap` is supplied, the instrumenter composes the codegen
output map with the input map, so downstream remappers (Vitest, nyc, monocart)
resolve coverage positions back to the original source. Composition is delegated
to [`srcmap-remapping`](https://crates.io/crates/srcmap-remapping), which mirrors
`@ampproject/remapping` semantics, the primitive `istanbul-lib-source-maps` and
the major bundlers rely on.

## Code Map

The workspace provides a broad Istanbul-compatible coverage pipeline, with one
crate per responsibility. It does not claim to port every Istanbul package or
reporter; the reporting crate implements the formats named below.

| Crate | Replaces |
|:------|:---------|
| [`oxc_coverage_instrument`](crates/oxc_coverage_instrument/README.md) | `istanbul-lib-instrument` |
| [`oxc_coverage_types`](crates/oxc_coverage_types/README.md) | `istanbul-lib-coverage` (data model and merge) |
| [`oxc_coverage_source_maps`](crates/oxc_coverage_source_maps/README.md) | `istanbul-lib-source-maps` |
| [`oxc_coverage_v8`](crates/oxc_coverage_v8/README.md) | `ast-v8-to-istanbul`, `v8-to-istanbul` |
| [`oxc_coverage_reports`](crates/oxc_coverage_reports/README.md) | `istanbul-lib-report`, `istanbul-reports` (partial) |

[`oxc_coverage_transform`](crates/oxc_coverage_transform/README.md) is the
transform kernel below the first row. It replaces no Istanbul package. A host
that owns the parser and the printer uses it without the other crates.

Three more crates are workspace-local rather than published to crates.io:
[`oxc_coverage_instrument_cli`](crates/oxc_coverage_instrument_cli/README.md)
ships the `oxc-coverage-instrument` binary, and
[`oxc_coverage_instrument_napi`](crates/oxc_coverage_instrument_napi/README.md)
ships the `oxc-coverage-instrument` npm package. The npm package exposes the
instrumenter, remapping, V8 conversion, summaries, and reporters; the html
reporter is in the native bindings only, to keep the WebAssembly binding under
its size ceiling. The third crate,
[`fallow_coverage_extensions`](crates/fallow_coverage_extensions/README.md),
holds the Fallow extensions, and the other two use it.

At runtime the crates compose into one pipeline, from source on disk to a
rendered report.

```
   source code (JS/TS)
        |
        v
   +-----------------------------+
   | oxc_coverage_instrument     |  parse, transform, codegen
   +-----------------------------+
        |
        |  instrumented code + composed source map
        v
   +-----------------------------+
   | runtime collection          |  browser / Node / V8
   | (writes __coverage__)       |
   +-----------------------------+
        |
        |  raw FileCoverage objects
        v
   +-----------------------------+
   | oxc_coverage_source_maps    |  remap to original source paths
   +-----------------------------+
        |
        |  remapped FileCoverage
        v
   +-----------------------------+
   | oxc_coverage_reports        |  tree, summary, visitor; text,
   |                             |  text-summary, json-summary,
   |                             |  lcov, cobertura, html
   +-----------------------------+
```

`oxc_coverage_types` sits underneath every box in that diagram. The transform
kernel is the exception: it returns byte spans. `oxc_coverage_types` defines
`FileCoverage`, `FnEntry`, `BranchEntry`, `Location`, and `Position`, and it owns
the serde representation that has to round-trip `coverage-final.json` unchanged.
The other crates consume those types rather than defining their own.

`oxc_coverage_v8` is a second entry point into the same model: instead of
instrumenting source, it fills the hit-count maps of a `FileCoverage` from V8
inspector ranges, so V8-collected data joins the pipeline at the same place
runtime-collected `__coverage__` does.

With the experimental `ast-api` feature, an Oxc host can enter the first box at
the transform boundary. `instrument_program` accepts a host-owned `Program` and
`Scoping`. It adds the counters and the coverage setup to the AST, and returns
the coverage metadata and the scoping of the instrumented program. The host
keeps the parse, TypeScript or JSX lowering, later transforms and code
generation. The host parses once and builds semantic data once.

`oxc_coverage_instrument` re-exports the remap, V8, and data-model surfaces, so a
consumer that only needs the default path can depend on that one crate.

## Core Coverage and Extensions

The workspace has two goals. The instrumenter does not reach the extensions or
their dependencies, and its binary has no code of an extension. The binary does
have the key `x_fallow_functionMap`, because its serializer writes that field of
the data model.

- **Core coverage** is the Istanbul and V8 pipeline: instrumentation, the data
  model, source-map remapping, V8 conversion, coverage merging, and the
  reporters.
- **Extensions** add data for the Fallow ecosystem: the `x_fallow_functionMap`
  identity overlay and per-function wall-time sampling.

The crates set the boundary. `oxc_coverage_instrument` has the extension API
and no extension. `fallow_coverage_extensions` has the extensions, and it
depends on the instrumenter. The core build of the instrumenter is the build
with `--no-default-features`. The default build adds the TypeScript strip pass.

| Part | Where | Cost that a core build does not pay |
|:-----|:------|:------------------------------------|
| TypeScript strip pass | `typescript` feature (default) of `oxc_coverage_instrument` | The `oxc_transformer` dependency tree. |
| Extension API | `ast-api` feature of `oxc_coverage_instrument` | None. The feature makes items public. |
| Function identity overlay | `ExtensionOptions::function_identity_overlay` | The `sha2` dependency tree and one hash for each function. |
| Wall-time sampling | `ExtensionOptions::wall_time` | The wall-time transform and its helper text. |

Each distribution selects its parts:

| Distribution | TypeScript pass | Extensions | `html` reporter |
|:-------------|:----------------|:-----------|:----------------|
| `oxc_coverage_instrument` on crates.io | By default | No | Not a dependency |
| `oxc-coverage-instrument` binary | Yes | Yes, but only wall-time sampling has a flag (`--wall-time`) | With `highlight` |
| npm package, native bindings | Yes | Yes | Without `highlight` |
| npm package, WebAssembly binding | Yes | Yes | No |

Four rules keep the boundary.

1. **An extension uses the public API only.** An extension implements
   `InstrumentExtension`. The host, `src/instrument.rs` and `src/adapter.rs`,
   calls the methods of the trait. The trait has no method that selects
   counters, and no name or fact of a specific extension. The host is generic
   over the extension type, so a run without an extension has no call and no
   branch for one. The TypeScript strip pass is not an extension: it runs
   before the instrumentation, in `src/typescript.rs`, which one `cfg` attribute
   gates. It builds the semantic data, gives it to the transformer, and returns
   the scoping of the stripped program.
2. **No extension code in the transform kernel.** `oxc_coverage_transform` has
   no Cargo feature for an extension and no extension text. The kernel calls a
   `TransformHooks` value. `src/adapter.rs` implements it and passes the calls
   for function bodies to the extension.
3. **An extension does not reach a reporter.** `oxc_coverage_instrument` does
   not depend on `oxc_coverage_reports`, and neither does
   `fallow_coverage_extensions`, so a user of the extensions does not build a
   reporter. `oxc_coverage_reports` has no default feature. Its `html` feature
   adds the HTML reporter and the use of `oxc_coverage_source_maps`. Its
   `highlight` feature adds the syntax highlighter to that reporter. The
   wall-time view of the HTML reporter has no
   gate of its own: each build with the `html` feature contains it.
4. **The data model has no gate.** `FileCoverage::x_fallow_function_map` and
   `FunctionIdentity` are always in `oxc_coverage_types`. The field has no
   dependency. A feature that adds a public field breaks each `FileCoverage`
   struct literal in a build that enables it. A core build without the field
   would also lose the overlay of each coverage file that it reads and writes.
   The remap and merge code of `oxc_coverage_source_maps` keeps an overlay
   aligned with `fnMap`. For coverage without an overlay, that code does one
   `Option` check for each function and no allocation.

`./scripts/check.sh feature-matrix` checks the dependencies and the binary text.
It tests and lints the instrumenter in four builds: the core build, the default
build, and each of them with `ast-api`. It lints the extensions without the
TypeScript strip pass. The `codspeed` feature is not in the matrix: its
benchmark target runs only under `cargo codspeed`. It then runs
`scripts/check-feature-boundaries.mjs`, which does three checks:

- It compares the dependencies in the manifest of the transform kernel with an
  exact list of seven Oxc crates.
- It reads the normal and build dependencies from `cargo tree` for each
  feature set. No build of the instrumenter may reach
  `fallow_coverage_extensions` or `sha2`. A core build must not reach
  `oxc_transformer`, and the default build must reach it. Without default
  features, the extensions must not reach `oxc_transformer`. Their default
  `typescript` feature adds it. No instrumenter build may reach the reporter crate
  or an `html` dependency. No reporter build may reach the instrumenter. A
  reporter build without `html` must not reach `oxc_coverage_source_maps`. A
  reporter build without `highlight` must not reach `syntect` or `two-face`. The
  npm binding must not reach them, and the CLI must. The CLI must also reach
  `fallow_coverage_extensions`, and it must not reach the npm binding. The
  transform kernel must not reach a parser, a printer, a source-map library, or
  another crate of the workspace.
- It builds the `instrument` example of the instrumenter with no feature and
  with `typescript` alone, and the `extensions` example of the extensions. It
  searches each executable for text that only one part writes: the name of the
  wall-time store (`__fallow_wall_time__`), the prefix of an identity
  (`fallow:fn:`), and the module of the decorator helpers. A build with a part
  must contain the text of that part, which proves that the search can find it.
  No build may contain the text of a part that it does not have. The
  instrumenter builds with `ast-api` have the dependency check only.

The Binary Size workflow tracks the size of the CLI, of the core example, and of
the example of the extensions. Neither example has the TypeScript strip pass, so
the difference between them is the cost of the extensions.

## Cross-Cutting Concerns

### Istanbul conformance

Output is checked against `istanbul-lib-instrument` on a shared fixture corpus
covering every branch type, function form, Unicode columns, pragma boundaries,
hashbangs, directive prologues, binding collisions, class fields, stripped
TypeScript, and edge cases. The corpus lives in
`crates/oxc_coverage_instrument/tests/conformance/`. The suite asserts that
statement, function, and branch counts match exactly, that branch types and
per-branch location counts match, that the JSON has the required Istanbul fields,
and that the instrumented output re-parses as valid JavaScript.

CI also compares the coverage maps of both tools over the same corpus under the
strict Istanbul compatibility profile, without divergence filters. The `path`,
location, name, type, and initial counter fields must be equal. The check does
not compare the instrumented code. A separate gate compares the default profile
with that strict shape and permits only documented name, method-span,
synthetic-else, logical-assignment, and optional-chain extensions. The default
Oxc extensions are enumerated in
[the instrumenter's README](crates/oxc_coverage_instrument/README.md#differences-from-istanbul-lib-instrument),
and `scripts/istanbul-diff.mjs` is the tool that enforces profile parity.

### Position semantics

Istanbul's `Position` is a 1-based line plus a 0-based UTF-16 column. Every
public `Location` in this workspace uses that convention, so `statementMap`,
`fnMap`, `branchMap`, and `unhandledPragmas` columns match Babel and
`istanbul-lib-instrument` on non-ASCII sources.

The internal representations disagree, and each boundary converts explicitly:

- Oxc spans are UTF-8 byte offsets.
- V8 inspector ranges are absolute UTF-16 code-unit offsets.
- `srcmap-sourcemap`'s `original_position_for` is 0-based on both axes.

Conversion happens at the lookup boundary in each crate rather than being pushed
into the shared types, which keeps `oxc_coverage_types` free of any encoding
assumption.

### Benchmarks

`./scripts/benchmark-comparison.sh` times this instrumenter against
`istanbul-lib-instrument`, `babel-plugin-istanbul`, and
`swc-plugin-coverage-instrument` on five pinned library builds (React, lodash,
Vue, D3, three.js), reporting the median of several runs per file. The Node.js
table runs each tool in its own Node.js process and starts the timer inside that
process, so the numbers do not include process startup. A second table times the
native CLI, which pays process startup on top.

The script downloads the pinned library builds but installs the current release
of each competing instrumenter, so results are only meaningful alongside the
resolved versions and the machine they were produced on.

`node scripts/replacement-benchmarks.mjs` times every stage of a coverage run
against the package it replaces, and the Vitest fork of that package where one
exists: instrumentation, V8 conversion, source-map remapping, summaries, and
each reporter. It installs exact package versions into
`.bench-tmp/replacements`, uses real V8 inspector coverage and real
`@babel/core` source maps of the same five builds. For instrumentation, V8
conversion, and remapping it prints the statement, function, and branch counts
of each tool next to its time, so a fast result that produces less output is
visible. For the summary it checks that the totals of both sides are equal. The
Istanbul side of the `lcov` row runs `lcovonly`, because Istanbul's `lcov` also
writes an HTML tree. The README tables come from this script; regenerate them with the
release build of the N-API binding (`npm --prefix
crates/oxc_coverage_instrument_napi run build`) and update the date and machine
line when you change them.

`swc-plugin-coverage-instrument` is written in Rust but runs as a WASM module
inside SWC's plugin sandbox, so its numbers include WASM and serialization
overhead at every AST boundary rather than measuring native Rust.

CodSpeed runs the Rust benchmarks under `crates/*/benches/` on pull requests to
`main` and on pushes to `main`. Such a run starts only when the change touches one
of these paths:

- `crates/`
- `Cargo.toml` or `Cargo.lock` of the workspace
- `rust-toolchain.toml`
- `.github/workflows/bench.yml` or `.github/actions/setup-rust/`

A maintainer can also start the workflow by hand.
