//! Istanbul-compatible JavaScript/TypeScript coverage instrumentation using the Oxc AST.
//!
//! This crate parses JS/TS source with [`oxc_parser`], identifies statements,
//! functions, and branches, injects coverage counter expressions, and emits
//! instrumented code. The coverage map output is compatible with Istanbul's
//! `coverage-final.json` format (consumed by Jest, Vitest, c8, nyc, Codecov).
//!
//! ## Example
//!
//! ```
//! use oxc_coverage_instrument::{instrument, InstrumentOptions};
//!
//! let source = "function add(a, b) { return a + b; }";
//! let result = instrument(source, "add.js", &InstrumentOptions::default()).unwrap();
//!
//! println!("Instrumented code:\n{}", result.code);
//! println!("Functions found: {}", result.coverage_map.fn_map.len());
//! ```
//!
//! ## Coverage model
//!
//! The coverage map tracks three dimensions:
//!
//! - **Statements**: every executable statement gets a counter
//! - **Functions**: every function declaration, expression, arrow, and method
//! - **Branches**: if/else, ternary, switch cases, logical &&/||
//!
//! Function names are inferred from the binding an anonymous function is
//! attached to (declarator, property key, assignment target) where
//! `istanbul-lib-instrument` emits `(anonymous_N)`. See the README section
//! "Differences from istanbul-lib-instrument" for the full list.
//!
//! ## Options
//!
//! [`InstrumentOptions`] defaults to the extended Oxc coverage shape described
//! in the README. Set [`InstrumentOptions::compat`] to
//! [`CompatProfile::Istanbul`] for strict `istanbul-lib-instrument` parity.
//! The fields whose semantics do not fit on a single line are expanded below.
//! An experimental host-owned AST entry point is available with the `ast-api`
//! crate feature. The default feature set exposes only the source-to-source API.
//!
//! ## Cargo features
//!
//! The default build is core coverage and the TypeScript strip pass. It has no
//! Fallow extension and no `sha2` dependency. Set `default-features = false`
//! for core coverage alone, without the `oxc_transformer` dependency.
//!
//! | Feature | Adds |
//! |:--------|:-----|
//! | `typescript` (default) | `InstrumentOptions::typescript`, `TypeScriptOptions`, and `DecoratorMode`. Adds the `oxc_transformer` dependency. |
//! | `function-identity` | `InstrumentOptions::function_identity_overlay`, which writes the `x_fallow_functionMap` overlay. Adds the `sha2` dependency. |
//! | `wall-time` | `InstrumentOptions::wall_time`, `WallTimeOptions`, and `WALL_TIME_VARIABLE`. |
//! | `fallow` | Both extensions. |
//! | `ast-api` | The experimental host-owned AST entry point and the extension API. |
//!
//! A feature adds fields to [`InstrumentOptions`]. Features are additive: the
//! struct is `#[non_exhaustive]`, so callers build it from
//! [`InstrumentOptions::default`] with the `with_*` methods, and a new field
//! breaks no caller.
//!
//! ### Composing an input source map
//!
//! [`InputMapCoverage::Compose`] folds the
//! [`InstrumentOptions::input_source_map`] into the coverage map during
//! instrumentation. The default, [`InputMapCoverage::Embed`], stores the input
//! map on the coverage map for downstream composition.
//!
//! The resulting [`FileCoverage`] (and the `coverageData` literal baked into
//! the coverage setup of the instrumented code, hence the runtime coverage
//! variable) carries original-source positions, is re-keyed by the original source
//! `path`, and has no `inputSourceMap` field. A subsequent [`remap_coverage`]
//! / `remapCoverageMap` on the result is a no-op. This trades the
//! per-collection remap round-trip (instrument, then walk every entry through
//! its embedded map at report time) for a one-time composition at instrument
//! time.
//!
//! A coverage point whose positions do not remap through the input source map
//! is not instrumented at all: it gets no `statementMap` / `fnMap` /
//! `branchMap` entry and no counter in the emitted code, so the runtime
//! `__coverage__` object and the emitted counters cannot disagree. Composition
//! is then a pure remap of the surviving positions, and never emits past-EOF
//! entries.
//!
//! Some input maps cannot compose. The coverage map then keeps the path and the
//! positions of the input code, and the instrumenter returns no error:
//!
//! - Valid JSON that is not a usable source map, for example a map without a
//!   source: the coverage map gets the JSON as `inputSourceMap`, and each entry
//!   stays.
//! - A source map with several sources, whose mappings do not lead to exactly
//!   one of them: the coverage map gets the `inputSourceMap`, for a later remap.
//!   Entries without a mapping are dropped.
//! - Text that is not JSON: the coverage map has no `inputSourceMap`.
//!
//! ### TypeScript and decorators
//!
//! `InstrumentOptions::typescript` (default crate feature `typescript`) runs `oxc_transformer`'s
//! TypeScript-strip pass on the parsed AST before coverage instrumentation.
//! Set it when passing raw TypeScript that has not been pre-transformed by
//! Babel / tsc / esbuild. The output is instrumented JavaScript whose
//! `statementMap` / `branchMap` positions are lines and UTF-16 columns of the
//! original TypeScript source, because surviving AST nodes retain their `Span`
//! through the strip pass. **If it is left off and raw TypeScript is passed, the output
//! contains TypeScript syntax and is not executable as JavaScript** (no error
//! is returned). JSX is preserved verbatim on `.tsx` files: the codegen pass
//! emits it unchanged.
//!
//! By default, decorator syntax (Stage 3 and legacy `experimentalDecorators`
//! alike) flows through unchanged. NestJS / Angular / TypeORM users who need
//! `@Injectable()` / `@Controller()` classes lowered into `_decorate(...)`
//! calls, with or without `design:type` / `design:paramtypes` metadata, set
//! `TypeScriptOptions::decorators` to `DecoratorMode::Experimental` or
//! `DecoratorMode::ExperimentalWithMetadata`.
//!
//! The `strict_null_checks` field of
//! `DecoratorMode::ExperimentalWithMetadata` decides how a nullable union is
//! written into the emitted `design:type` metadata. With
//! `true`, `foo: string | null` emits `Object`, matching what `tsc` does under
//! `strictNullChecks`. With `false`, `null` and `undefined` are elided from
//! the union first, so the same property emits `String`. Getting this wrong is
//! silent: the instrumented code still runs, but NestJS dependency injection,
//! TypeORM column inference, and class-validator all read that metadata and
//! will see a different type than `tsc` would have produced. Set it to match
//! the `tsconfig.json` the source is compiled with.
//!
//! ### Naming callback arguments
//!
//! [`InstrumentOptions::name_callback_arguments`] names a function or arrow
//! expression that is a direct argument of a call or `new` expression and has
//! no other inferable name, deriving the name from the callee:
//! `arr.map(x => x)` gives `"map"`, `el.addEventListener("click", () => {})`
//! gives `"addEventListener"`, `new Promise((res) => {})` gives `"Promise"`.
//! `istanbul-lib-instrument` leaves these `(anonymous_N)`, so this is an
//! opt-in enhancement rather than the default. Names inferred from a binding
//! (variable declarator, property key, assignment target, default value) still
//! take precedence; only the `(anonymous_N)` fallback is replaced. Because the
//! name comes from the callee it is stable across rebuilds, where the
//! `(anonymous_N)` counter renumbers as unrelated functions are added, which
//! matters for downstream tools that key function identity on the name.
//!
//! Only the callee is used, never a sibling string argument such as a route
//! path or a test description: the traversal ancestor for an argument position
//! exposes the callee but not the other arguments.
//!
//! ### The `if` consequent location
//!
//! An `if` branch has two arms in `branchMap`. `istanbul-lib-instrument`
//! records the whole `IfStatement` as the location of arm 0, so arm 0 does not
//! tell which lines run only when the condition is true. With
//! [`InstrumentOptions::if_consequent_location`], arm 0 records the consequent:
//! the block, or the single statement, after the condition.
//!
//! | Arm | Default | With the option |
//! |---|---|---|
//! | `loc` of the branch | the whole `if` | the whole `if` |
//! | arm 0 | the whole `if` | the consequent |
//! | arm 1, with `else` | the alternate | the alternate |
//! | arm 1, no `else` | zero width at the consequent end | the same |
//!
//! For `if (a) { b(); } else if (c) { d(); }`, arm 1 of the outer branch is the
//! inner `if`, and arm 0 of the inner branch is `{ d(); }`. The option changes
//! no counter and no other entry of the coverage map. The strict Istanbul
//! profile ignores it.
//!
//! ### Wall-time instrumentation
//!
//! With the `wall-time` crate feature, `InstrumentOptions::wall_time` turns on
//! per-function wall-time sampling. When unset, the instrumenter emits
//! identical code and coverage maps.
//!
//! Each wrapped function checks an inline `Int32Array` countdown. Unsampled
//! calls do not read a clock or allocate an object. Sampled calls update
//! `globalThis.__fallow_wall_time__[path]` with monotonic totals keyed by the
//! `fnMap` ids from `globalThis.__coverage__`:
//! `{ path, hash, sampleRate, sampleEvery, f: { [id]: { samples, totalMs, selfMs, maxTotalMs, histogram } } }`.
//!
//! - **Total time (`totalMs`)**: measures elapsed wall time from entry to
//!   return or throw. For `async` functions and non-async functions that
//!   return a native `Promise`, measurement continues until settlement.
//! - **Self time (`selfMs`)**: measures active synchronous time. It excludes
//!   nested sampled calls (including cross-file calls) and awaited idle time.
//!   An `async` function with `for await` or `await using` records `totalMs`
//!   and `0` `selfMs` to keep the sync stack balanced.
//! - **Histogram (`histogram`)**: counts sampled calls by total time in 16
//!   log2 buckets. Bucket `0` counts calls below 0.25 ms, bucket `k` counts
//!   calls in `[2^(k-3), 2^(k-2))` ms, and bucket `15` counts calls of
//!   4096 ms or more.
//! - **Skipped functions**: the instrumenter skips generators (`function*`,
//!   `async function*`) and pragma-ignored functions. It also skips bodies
//!   whose top-level function declarations collide with a parameter, a `var`,
//!   another function declaration, or a direct `eval` call.
//!
//! ## References
//!
//! - <https://github.com/istanbuljs/istanbuljs/tree/istanbul-lib-instrument-v6.0.3/packages/istanbul-lib-instrument>

mod adapter;
mod coverage_builder;
mod coverage_json;
mod extension;
#[cfg(feature = "function-identity")]
mod function_identity;
mod in_tree_extensions;
mod input_source_map;
mod instrument;
mod source_text;
#[cfg(feature = "typescript")]
mod typescript;
mod v8_to_istanbul;
mod vite_code;
#[cfg(feature = "wall-time")]
mod wall_time;

#[cfg(feature = "ast-api")]
pub use extension::{CoverageMapFacts, InstrumentExtension, SetupSite, TransformSite};
pub use input_source_map::{InputMapCoverage, InputSourceMap};
pub use instrument::{
    CompatProfile, InstrumentError, InstrumentOptions, InstrumentResult, InstrumentSourceType,
    instrument,
};
#[cfg(feature = "ast-api")]
pub use instrument::{
    InstrumentProgramResult, instrument_program, instrument_program_with, instrument_with,
};
#[cfg(feature = "wall-time")]
pub use instrument::{WALL_TIME_VARIABLE, WallTimeOptions};
pub use oxc_coverage_source_maps::{
    PositionRemapper, RangeEnds, RemapOptions, SourceMapStore, SourceMaps, remap_coverage,
    remap_coverage_map, remap_coverage_to_map,
};
pub use oxc_coverage_types::{
    BranchEntry, CoverageMapValidationError, FileCoverage, FnEntry, Location, Position,
    UnhandledPragma, parse_coverage_map, parse_coverage_map_validated,
};
#[cfg(feature = "typescript")]
pub use typescript::{DecoratorMode, TypeScriptOptions};
pub use v8_to_istanbul::{
    V8CoverageRange, V8FunctionCoverage, V8ToIstanbulError, V8ToIstanbulOptions, v8_to_istanbul,
    v8_to_istanbul_with_loader, v8_to_istanbul_with_options,
};
