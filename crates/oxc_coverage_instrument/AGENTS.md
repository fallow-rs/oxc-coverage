# Coding agent guides for `crates/oxc_coverage_instrument`

The crate README covers the public API and the documented divergences from
`istanbul-lib-instrument`. This file covers how to test a change to that
behavior.

## Kernel and adapter

The transform is in `crates/oxc_coverage_transform`. This crate is the adapter:
the parse, the TypeScript strip, the Istanbul coverage map, the source maps, the
printer, and the extension API.

- Change the kernel for counter placement, ids, function names, ignore hints, or
  the coverage setup. The kernel returns byte spans and has no Istanbul type.
- Change `src/adapter.rs` for the conversion of the kernel records and for the
  `TransformHooks` implementation.
- Change `src/extension.rs` for what an extension can do. Add a method or a fact
  only when an extension needs it, and describe it without the name of that
  extension. The crate has no extension of its own.

A kernel change needs the tests of both crates. The conformance suite and the
snapshots of this crate cover the output of the kernel.

## Running the tests

Every integration test compiles into one binary, `tests/instrument/main.rs`,
which declares its sibling modules. Run the whole crate with:

```sh
cargo test -p oxc_coverage_instrument
```

The kernel has unit tests, a README example, and the host contract tests:

```sh
cargo test -p oxc_coverage_transform
```

Scope to one module or one test with a filter passed to that binary:

```sh
cargo test -p oxc_coverage_instrument --test instrument conformance_suite::c06_if_else
```

Test the public API (`instrument(source, filename, &InstrumentOptions)` then
assert on `InstrumentResult`); do not reach into internals. Follow the
permanent-test keep bar in [AGENTS.md](../../AGENTS.md#testing-policy): add a
permanent test only when it guards a distinct invariant or syntax construct,
and prefer ephemeral fix proof for narrow regressions already covered by the
suite.

Changes behind the experimental `ast-api` feature have a separate compile,
test, lint, doctest, and documentation gate:

```sh
./scripts/check.sh ast-api
```

The default build of this crate is core coverage and the TypeScript strip pass
(`typescript` feature). The core build is the build with
`--no-default-features`. Gate a test that uses `InstrumentOptions::typescript`
or `oxc_transformer` with `#[cfg(feature = "typescript")]`.

The Fallow extensions are in `crates/fallow_coverage_extensions`, which uses the
extension API. A change to `src/extension.rs`, or to the order of the calls,
needs the tests of both crates:

```sh
cargo test -p oxc_coverage_instrument --features ast-api --test instrument extension
cargo test -p fallow_coverage_extensions
```

A workspace command such as `cargo test --workspace` enables `typescript` and
`ast-api`, because the extensions crate does. Only the feature matrix compiles
the core build, the default build, and each of them with `ast-api`. It also
proves that no build of this crate reaches the extensions. For the core build
and the default build, it proves that the example executable has no wall-time
helper and no identity prefix:

```sh
./scripts/check.sh feature-matrix
```

After a change that can affect production bundles, prepare the pinned corpus
and run both real-project gates before the push:

```sh
node scripts/prepare-real-world-corpus.mjs
./scripts/check.sh real-world-gates
```

The check dispatcher never downloads corpus files. Review any manifest update
for its exact version, immutable URL, license metadata, and SHA-256 digest.

## Adding a conformance fixture

Conformance fixtures pin coverage-map shape against istanbul's canonical output
for the same source. Each fixture is three edits:

1. Add the source at `tests/conformance/fixtures/NN-name.js`.
2. Generate the istanbul reference (needs `npm install` at the repo root for
   `istanbul-lib-instrument`):

   ```sh
   node crates/oxc_coverage_instrument/tests/conformance/generate-reference.mjs
   ```

   This writes `tests/conformance/reference/NN-name.json` for every fixture.
3. Register it in `tests/instrument/conformance_suite.rs`:

   ```rust
   conformance_test!(cNN_name, "NN-name");
   ```

The `conformance_test!` macro emits one `#[test]` per dimension per fixture:
function count, branch count, branch types, per-branch location counts,
statement count, plus the serialized JSON shape and a re-parse of the emitted
code. Keep them separate. A merged `assert_eq!` stops at the first failure and
hides which dimension regressed. The seven tests of a fixture share one
instrumentation and one parsed reference through a `OnceLock`. The fixture and
reference loaders `panic!` on a missing file, so a fixture added without its
reference JSON fails in all seven tests instead of passing green.

## Reviewing snapshots

Coverage-map and instrumented-code snapshots live in
`tests/instrument/snapshots/` and are driven by `tests/instrument/snapshot.rs`
(`assert_json_snapshot!` for the map, `assert_snapshot!` for the code). A change
to either output writes `.snap.new` files; accept or reject them with:

```sh
cargo insta review
```

`cargo insta test -p oxc_coverage_instrument` runs the suite and collects the
pending snapshots in one step.

## Coverage-map parity with Istanbul

The count-based Rust tests miss span-level and counter-shape drift. The blocking
CI check that catches it is a leaf-by-leaf diff of the emitted coverage map
against `istanbul-lib-instrument` over the same fixture corpus:

```sh
./scripts/check.sh istanbul-diff
```

It runs `node scripts/istanbul-diff.mjs`, so it needs `npm install` and the
native binding built once:

```sh
npm --prefix crates/oxc_coverage_instrument_napi run build:debug
```

When a change makes the output diverge from istanbul on purpose, add a targeted
filter in `scripts/istanbul-diff.mjs` and document the divergence in the README
under "Differences from istanbul-lib-instrument". An unfiltered divergence fails
the check.
