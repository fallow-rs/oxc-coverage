# Helper scripts

This table lists the helper scripts in this folder, their tests, and their data.
`./scripts/check.sh --list` prints the check profiles.

| Script | Purpose |
|:-------|:--------|
| `scripts/check.sh` | Dispatcher for every local verification profile. |
| `scripts/istanbul-diff.mjs` | Strict-profile comparison of the coverage-map fields, plus the default-profile documented-delta gate. |
| `scripts/istanbul-upstream-specs.mjs` | Runtime cases taken from upstream Istanbul specs. |
| `scripts/real-world-output.mjs` | Runtime behaviour and counter placement on production-like sources. |
| `scripts/real-world-parity.mjs` | Strict-profile entry parity and default-profile count parity over the benchmark corpus. |
| `scripts/prepare-real-world-corpus.mjs` | Explicit download and SHA-256 verification of the pinned real-project corpus. |
| `scripts/v8-inspector-smoke.mjs` | Conversion of real Node inspector coverage. |
| `scripts/generate-v8-merge-fixtures.mjs` | Regenerates the `oxc_coverage_v8` merge fixtures from `@bcoe/v8-coverage`; `--check` fails on drift. |
| `scripts/v8-branch-parity.mjs` | V8 branch arm counts against istanbul-lib-instrument, case by case. |
| `scripts/native-vs-wasm-parity.mjs` | Native binding output against the WASM binding, fixture by fixture. |
| `scripts/compose-eager-smoke.mjs` | Eager compose parity with the deferred remap, plus the mapping-boundary sweep. |
| `scripts/compose-real-map-parity.mjs` | The same parity over real babel-emitted maps for the benchmark corpus. |
| `scripts/benchmark-comparison.sh` | Timing comparison against the Istanbul, Babel, and SWC instrumenters. |
| `scripts/wall-time-overhead.mjs` | Multi-run CPU overhead of opt-in wall-time sampling on real workloads. |
| `scripts/replacement-benchmarks.mjs` | Timing of each coverage stage against the Istanbul package it replaces and its Vitest fork. |
| `scripts/generate-lcov-fixtures.mjs` | Regenerates the `oxc_coverage_reports` LCOV fixtures from `istanbul-reports`; `--check` fails on drift. |
| `scripts/generate-types-merge-fixtures.mjs` | Regenerates the `oxc_coverage_types` merge fixtures from `@vitest/istanbul-lib-coverage`; `--check` fails on drift. |
| `scripts/compare-istanbul.mjs` | Reference-output dumper for investigating shape differences. |
| `scripts/tests/` | Tests of the helper scripts. `./scripts/check.sh script-tests` runs them, the self-test of `benchmark-comparison.sh`, and `npm-pack-surface-check.test.mjs`. |
| `scripts/check-feature-boundaries.test.mjs` | Test of the boundary check. The `feature-matrix` profile runs it. |
| `scripts/npm-pack-surface-check.test.mjs` | Test of the package surface check. The `script-tests` profile runs it. |
| `scripts/version.test.mjs`, `scripts/release-workflow-policy.test.mjs` | Tests of `version.py` and of the release workflow. The `version-sync` profile runs them. |
| `scripts/real-world-corpus.json` | Versions, URLs, digests, and licenses of the pinned corpus. |
| `scripts/wall-time-fixtures/` | Workloads of `wall-time-overhead.mjs`. |
| `scripts/version.py` | `set <version>` writes the workspace version for the crates, the npm package and its platform packages. `check` fails when one of them has another version, or when the publish list of the release workflow is not complete. `unpublished` selects the crates that a release publishes. |
| `scripts/check-feature-boundaries.mjs` | Dependency and binary proof that the instrumenter does not reach the Fallow extensions, that the core build and the extensions do not reach the TypeScript strip pass, that the transform kernel uses its Oxc crates only, and that the CLI has the syntax highlighter and the npm binding does not. |
| `scripts/pack-local-package.mjs` | Packs the npm package with the locally built native binary, so a project can install the code of a branch. |
| `scripts/prepare-package-surface.sh` | Builds both generated WASI packages for `package-surface`. |
| `scripts/npm-pack-surface-check.mjs` | File list and metadata check of the npm package and its platform packages. |
| `scripts/force-local-wasm-artifacts.mjs` | Removes installed WASI package binaries, so a test loads the locally built one. |
| `scripts/prepare-local-wasm-package.mjs` | Writes a local WASI package from the built artifact into an install root. |
| `scripts/wasm-instrument-smoke.mjs` | Instruments one generated fixture through the binding that loads. |
| `scripts/wasm-size-check.mjs` | Maximum Brotli size of a WebAssembly binary. |
