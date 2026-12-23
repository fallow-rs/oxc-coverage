# fallow_coverage_extensions

The Fallow extensions of
[`oxc_coverage_instrument`](../oxc_coverage_instrument/README.md):

- per-function wall-time sampling, and
- the `x_fallow_functionMap` identity overlay.

This crate is not published to crates.io. It will move to the Fallow repository.
Until then, the `oxc-coverage-instrument` command and the npm package use it from
this workspace.

The crate uses only the public API of `oxc_coverage_instrument`. It implements
the `InstrumentExtension` trait, which that crate has behind its `ast-api`
feature. The instrumenter does not depend on this crate.

## Usage

`instrument` and `instrument_program` are the entry points of
`oxc_coverage_instrument` with one more argument, the options of the extensions.

```rust
use fallow_coverage_extensions::{ExtensionOptions, WallTimeOptions, instrument};
use oxc_coverage_instrument::InstrumentOptions;

let extensions = ExtensionOptions::default()
    .with_wall_time(Some(WallTimeOptions::default()))
    .with_function_identity_overlay(true);
let source = "function add(a, b) { return a + b; }";
let result = instrument(source, "add.js", &InstrumentOptions::default(), &extensions)?;

let overlay = result.coverage_map.x_fallow_function_map.expect("the overlay is on");
assert!(overlay["0"].id.starts_with("fallow:fn:"));
assert!(result.code.contains("__fallow_wall_time__"));
```

With the default `ExtensionOptions`, the code and the coverage map equal those of
`oxc_coverage_instrument`.

`ExtensionError::InvalidWallTimeSampleRate` reports a sample rate that is not a
finite number in `(0, 1]`, or that has a stride above `i32::MAX`. The stride is
`1 / rate`, rounded to the nearest integer.
`ExtensionError::Instrument` holds each error of the instrumenter.

The `typescript` feature, a default feature, enables the feature of the same name
in `oxc_coverage_instrument`.

## Function identity overlay

Set `with_function_identity_overlay(true)` (npm: `functionIdentityOverlay`) to
attach an `x_fallow_functionMap` to the coverage map. The overlay carries a
`fallow:fn:<8 hex>` identity per function,
keyed by the same ids as `fnMap`, computed as
`SHA-256(path + name + decl.start.line + "function")` truncated to the first 4
bytes. That is bit-equal to `fallow_cov_protocol::function_identity_id`, so
consumers can join the overlay against V8 dumps, Istanbul ingesters, and
source-mapped findings without recomputing.

Renaming a function or moving it to another line changes the id; column-level
edits on the same line do not. Columns survive on the overlay's `decl` and `loc`
fields for display and same-line disambiguation, but are excluded from the hash
so producers observing the same function at different positional fidelity agree
on the id.

This is not part of Istanbul. Standard consumers ignore `x_`-prefixed fields,
and with the option off the coverage map has no overlay. When an
`inputSourceMap` is consumed the overlay still references pre-remap positions,
so a consumer that remaps downstream must recompute identity against the
post-remap positions. The remap does not change an identity. It keys the overlay
by the ids of the remapped `fnMap` and removes the identities of dropped
functions. When merged functions have different identities, it removes the
overlay of that file.

The path enters the hash verbatim from the `filename` argument. `./app.js`,
`app.js`, and `/abs/repo/app.js` all hash differently, so callers that need
stable ids across tools must normalize paths before instrumentation. Pick one
canonical form per project, typically a workspace-root-relative POSIX path.

## Wall-time sampling

Set `with_wall_time(Some(WallTimeOptions::default()))` (npm: `wallTime: true` or
`wallTime: { sampleRate: 0.01 }`) to add wall-time sampling to each eligible
function. The list below gives the functions that the extension skips.

- Unsampled calls check an inline `Int32Array` countdown. They do not read a
  clock or allocate an object.
- Sampled calls write monotonic totals to
  `globalThis.__fallow_wall_time__[path]`. Each entry holds `{ path, hash,
  sampleRate, sampleEvery, f }`. Each `f[id]` holds `{ samples, totalMs,
  selfMs, maxTotalMs, histogram }` under the `fnMap` id of the coverage object.
  That object is in the global coverage variable that
  `InstrumentOptions::coverage_variable` selects, `__coverage__` by default.
- `histogram` is an array of 16 monotonic call counts by total wall time.
  Bucket `0` counts calls below 0.25 ms. Bucket `k` counts calls in
  `[2^(k-3), 2^(k-2))` ms. Bucket `15` counts calls of 4096 ms or more.
- Nested synchronous calls subtract child time from the parent `selfMs`. This
  works inside one file and across files.
- An `async` function measures `totalMs` until settlement (fulfilled or
  rejected) and excludes awaited idle time from `selfMs`. It preserves return
  values, rejection reasons, and unhandled-rejection events.
- A non-async function that returns a native `Promise` measures `totalMs`
  until settlement and preserves unhandled rejections. It does not call `.then`
  on custom thenables or Promise subclasses.
- The extension skips generators (`function*`, `async function*`) and
  ignored functions. It also skips bodies whose top-level function declarations
  collide with a parameter, a `var`, another top-level function declaration, or
  a function declaration in a nested block. It also skips a body that has a
  top-level function declaration and a direct `eval` call.
- An `async` function that uses `for await` or `await using` records `totalMs`
  and `0` `selfMs`.

The wrappers and the helpers have no semantic data. `instrument_program` with
wall-time sampling thus returns the scoping of a new semantic pass. Discard each
scope, symbol and reference id of the earlier scoping, also when a value is
equal to a new id. A file with an ignore-file hint is the exception: the program
does not change, and the function returns the scoping of the caller.

## License

MIT
