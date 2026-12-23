# Repository guidelines

Unofficial Istanbul-compatible coverage tooling built on Oxc: instrumentation, the
Istanbul data model, source-map remapping, V8-to-Istanbul conversion, and report
emitters, as one Cargo workspace with a Node binding on top.

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, commit rules, version policy,
and how to submit a change.

## Workspace layout

| Crate | Published | Owns |
|:------|:----------|:-----|
| `crates/oxc_coverage_transform` | crates.io | The transform kernel: counters, coverage setup, ignore hints. An AST pass for any Oxc host. |
| `crates/oxc_coverage_instrument` | crates.io | Parse, codegen, Istanbul output. The instrumenter itself, and the host of the kernel. |
| `crates/fallow_coverage_extensions` | no | The Fallow extensions: wall-time sampling and the `x_fallow_functionMap` overlay. Uses the public extension API of the instrumenter. |
| `crates/oxc_coverage_types` | crates.io | `FileCoverage`, `FnEntry`, `BranchEntry`, `Location`. |
| `crates/oxc_coverage_source_maps` | crates.io | Remapping `FileCoverage` back through a source map. |
| `crates/oxc_coverage_v8` | crates.io | V8 inspector range coverage to Istanbul. |
| `crates/oxc_coverage_reports` | crates.io | Summary metrics, report tree, visitor protocol, and the reporters: `text`, `text-summary`, `json-summary`, `lcov`, `cobertura`, `html`. |
| `crates/oxc_coverage_instrument_cli` | no | The `oxc-coverage-instrument` binary. |
| `crates/oxc_coverage_instrument_napi` | npm | N-API binding and the published npm package. |

Rust source and tests live with their owning crate: unit tests in `src/`,
integration tests in `tests/`, benchmarks in `benches/`. The conformance corpus
and its Istanbul reference output are in
`crates/oxc_coverage_instrument/tests/conformance/`.

Before you change `crates/oxc_coverage_instrument` or
`crates/oxc_coverage_transform`, read
`crates/oxc_coverage_instrument/AGENTS.md`.

## Core coverage and extensions

Core coverage is the Istanbul and V8 pipeline. The Fallow extensions are the
`x_fallow_functionMap` overlay and wall-time sampling. They are in
`crates/fallow_coverage_extensions`, which the CLI and the binding use.
`oxc_coverage_instrument` has no extension. Its `ast-api` feature has the
extension API: the `InstrumentExtension` trait, `instrument_with`, and
`instrument_program_with`. Some extension code is outside the extensions crate:

- The HTML reporter has the wall-time view in each build with the `html`
  feature.
- `FileCoverage` in `oxc_coverage_types` has `x_fallow_function_map` in each
  build, and `oxc_coverage_source_maps` remaps and merges it.

[ARCHITECTURE.md](ARCHITECTURE.md#core-coverage-and-extensions) has the rules.
When you change either side:

- Put extension code in `fallow_coverage_extensions`. Use only the public API of
  the other crates.
- Do not add an extension option, field, or branch to `oxc_coverage_instrument`.
  When an extension needs more, add a general method or fact to
  `InstrumentExtension`.
- Do not add a dependency of `oxc_coverage_instrument` on a reporter crate or on
  `fallow_coverage_extensions`.
- Do not add a dependency or extension code to `oxc_coverage_transform`.
- A workspace build enables `typescript` and `ast-api`. Only
  `./scripts/check.sh feature-matrix` compiles the core build. Run it after each
  change to `crates/oxc_coverage_instrument`, `crates/oxc_coverage_transform`,
  `crates/fallow_coverage_extensions`, or a manifest.

`crates/oxc_coverage_instrument_napi/package.json` is the published npm
manifest. The root `package.json` is a private helper manifest for the scripts
in `scripts/`. Platform manifests under
`crates/oxc_coverage_instrument_napi/npm/` must stay consistent with the
published manifest.

## Generated artifacts

In `crates/oxc_coverage_instrument_napi/`, the files `index.js`, `index.d.ts`,
`browser.js`, the native binaries, the WebAssembly binaries, and the WASI
loaders and workers are build outputs. They are produced by `napi build` and the
patch scripts under `crates/oxc_coverage_instrument_napi/scripts/`. Change the
input or the patch script, regenerate, then confirm no unexpected drift remains.

## Commands

`./scripts/check.sh` is the entry point for every check that can run on a
developer machine. `./scripts/check.sh --list` prints all profiles. The ones
used most often:

```bash
./scripts/check.sh rust-check      # cargo check --workspace
./scripts/check.sh rust-test       # cargo test --workspace --all-targets
./scripts/check.sh doc-test        # cargo test --workspace --doc
./scripts/check.sh clippy          # all + pedantic + nursery, warnings denied
./scripts/check.sh fmt             # cargo fmt --all --check
./scripts/check.sh rust-doc        # cargo doc with RUSTDOCFLAGS=-D warnings
./scripts/check.sh ast-api         # feature tests, doctests, clippy, and rustdoc; separate from defaults
./scripts/check.sh feature-matrix  # core and default builds, ast-api, and the boundary proof
./scripts/check.sh typos           # requires typos-cli
./scripts/check.sh version-sync    # one version for the crates and npm packages, and release topology
./scripts/check.sh real-world-gates # both pinned production-source parity checks
./scripts/check.sh pre-push        # what the pre-push hook runs
./scripts/check.sh all-local       # every host-reproducible profile
```

Each profile fails with the exact prerequisite command when a tool or artifact
is missing. It never installs a Rust target or an npm dependency on your behalf.
A profile that loads the native N-API artifact also fails when the artifact is
older than a source file, `build.rs`, `Cargo.toml`, or `Cargo.lock` of the
binding. Rebuild the artifact after a revert or a branch switch.

`all-local` needs Node.js 26, npm dependencies installed at the repository root,
in the N-API crate, and in the Vitest example, plus `typos`, `cargo-audit`,
`cargo-shear`, `actionlint`, `uv`, and Python 3.11 or newer. Build the native
N-API artifact and both generated WASI package surfaces first:

```bash
npm install
npm --prefix crates/oxc_coverage_instrument_napi install
npm --prefix crates/oxc_coverage_instrument_napi run build:debug
npm --prefix examples/vitest-typescript install
node scripts/prepare-real-world-corpus.mjs
./scripts/check.sh prepare-package-surface
./scripts/check.sh all-local
```

`check.sh` verifies the real-world corpus but never downloads it. Corpus updates
are deliberate: review the upstream source and license, update the exact version,
URL, SHA-256 digest, filename, and SPDX identifier in
`scripts/real-world-corpus.json`, then regenerate dated comparison evidence.

`crates/oxc_coverage_instrument_napi/test.mjs` uses `node:assert` and is run
directly by `node`, not through a test runner.

`scripts/README.md` lists each helper script.

## Conformance

The conformance tests compare output against `istanbul-lib-instrument` on a
shared fixture corpus. `./scripts/check.sh istanbul-diff` runs both profile
gates over the same corpus: the coverage-map fields of the strict profile must
equal those of Istanbul, and the default profile may differ only through
extensions documented in the README. The gates do not compare the instrumented
code. The crate guide has the fixture steps.

## What only runs in CI

CI owns the operating-system and target matrices, MSRV toolchain selection, the
clean-worktree postcondition, WASM builds and tests, native-versus-WASM parity,
the platform examples, coverage generation and upload, artifact handling, and
release publication. The Typos and Cargo Deny jobs are action-owned; their
setup, matrices, and artifact inputs are not reproduced by `all-local`, which
prints that remainder rather than claiming it passed.

`.github/workflows/release-npm.yml` is authoritative for release topology and
publication behaviour.

## Code conventions

- Rust 2024 edition, MSRV 1.97.
- Strict clippy: all, pedantic, nursery, plus the workspace restriction lints.
- `cargo fmt` with `style_edition = "2024"` and `use_small_heuristics = "Max"`.
- `#[expect(..., reason = "...")]` rather than `#[allow]`.
- Doc comments on public types and functions.
- A new statement, branch, or function construct needs a test that pins its
  shape against Istanbul.
- Sign commits (`git commit -S`). CI checks Conventional Commit subjects with
  commitlint. Inspect the staged scope before committing and leave unrelated
  worktree changes alone.

## Testing policy

Separate ephemeral fix proof from permanent CI tests.

- **Ephemeral fix proof:** Prove a narrow bug fix locally before you ship it.
  Run a minimal reproduction, test the fix against at least one real project
  (`./scripts/check.sh real-world-gates` does this for instrumentation
  output), and record the evidence in the PR test plan. `Tests kept: none` is
  valid when existing suites already guard the invariant.
- **Permanent-test keep bar:** Keep a test in the suite only when it guards a
  real behavior boundary, public contract, or non-obvious regression. Put the
  test in the owning crate or module, and keep it fast and deterministic.
- **High-consequence invariants (keep sole guards):**
  - Istanbul and Oxc AST instrumentation correctness (statements, branches,
    functions, JSX/TSX, ESM, and CJS syntax).
  - Counter placement, coverage-map shape, and source-map remap or compose
    alignment.
  - Public API contracts across the Rust crates, CLI, N-API binding, WASM
    packages, and Vite or Vitest integration.
  - Ignore-hint (`istanbul ignore` and `c8 ignore`) semantics.
  - HTML output path safety, escaping, CSP, and asset integrity.
  - Exact test targets and scripts invoked by `.github/workflows/`.
- **Do not keep:** Redundant sibling tests on the same code path,
  duplicate-layer integration tests already covered by owning unit tests,
  trivial builder or derive boilerplate, cosmetic wording checks, or
  wall-clock sleep timers where a deterministic test works.
- **No private data:** Never copy private project names, sources, output, or
  credentials into fixtures, documentation, commit messages, or release notes.

## Write for the reader

Write code comments, docs, commit messages, PR text, and changelog entries
for a reader who did not see the session. Do not put the conversation, the
prompt, discarded attempts, or the edit history into them. Describe the code
as it is now. For a regression, state what breaks without the code, and link
the issue.
