# Contributing

Thanks for your interest in contributing.

## Getting started

```bash
git clone https://github.com/fallow-rs/oxc-coverage
cd oxc-coverage
cargo build
cargo test --workspace --features oxc_coverage_instrument/ast-api
cargo run -p oxc_coverage_instrument --example instrument
```

[AGENTS.md](AGENTS.md) describes the workspace layout, the check profiles, and
which checks only run in CI. [scripts/README.md](scripts/README.md) lists the
helper scripts.

## Git hooks

The hooks under `.githooks/` run a fast part of the CI checks.

- `pre-push` runs `./scripts/check.sh pre-push`: the format check, clippy, and
  `typos`.
- `commit-msg` lints the message against the Conventional Commits rules. It
  skips itself when commitlint is not installed, so a Rust-only contributor is
  never blocked on a Node toolchain.

Enable them once per clone:

```bash
git config core.hooksPath .githooks
```

`typos` is optional but recommended, since the pre-push aggregate skips it when
absent and says so:

```bash
cargo install typos-cli
```

Two environment variables change what `pre-push` does:

```bash
RUN_TESTS=1 git push      # also run the workspace tests, with ast-api
SKIP_PRE_PUSH=1 git push  # skip the hook entirely
```

## Dependency and supply-chain gates

CI runs `cargo audit`, `cargo deny`, and `cargo fallow` on every pull request to
`main` and every push to `main`. Reproduce them before touching a `Cargo.toml`:

```bash
cargo install cargo-audit && ./scripts/check.sh audit
cargo install cargo-deny && cargo deny check
cargo install cargo-fallow --locked && ./scripts/check.sh fallow
```

## Workflow files

CI runs `zizmor` against `.github/`. CI does not run `actionlint`, so run it
locally against `.github/workflows/`:

```bash
brew install actionlint
brew install uv
./scripts/check.sh actionlint
./scripts/check.sh zizmor
```

Install `uv` rather than `zizmor` itself. CI pins an exact zizmor version in the
`zizmor` job of `ci.yml`, because a new release can add an audit that reddens a
workflow which passed review. `./scripts/check.sh zizmor` reads that pin back
out of the workflow and runs the identical build through `uvx`. With a
system-installed zizmor it falls back to whatever version happens to be present
and warns that a local pass no longer implies CI will pass. To move the pin,
edit the version in `ci.yml`; the local target follows.

Every external action is SHA-pinned with a version comment
(`uses: owner/action@<40-hex> # vX.Y.Z`). Floating `@v6` and `@main` tags are
rejected by zizmor's policy.

## Commit messages

CI enforces Conventional Commits via commitlint. Config lives in
`commitlint.config.mjs`. Allowed types: `build`, `chore`, `ci`, `docs`, `feat`,
`fix`, `perf`, `refactor`, `revert`, `style`, `test`.

```bash
npm ci --ignore-scripts
./scripts/check.sh commitlint
```

## Version policy

The workspace crates, the npm package and its platform packages have one
version, the workspace version. The crates that are not published have it too.
The private root `package.json` and the examples do not have it.

`[workspace.package] version` in the root `Cargo.toml` is the source:

- Each crate has `version.workspace = true`.
- Each suite crate in `[workspace.dependencies]` has the version as a literal,
  because `cargo publish` needs it.
- The npm manifest, its lock file, and the platform manifests have the version
  as a literal.
- An install snippet in a README has the major and the minor version only.

One command writes the version in each of these places and in `Cargo.lock`:

```bash
./scripts/version.py set 1.2.3
```

A version is `MAJOR.MINOR.PATCH`. The release workflow has no npm distribution
tag for a prerelease, so the script rejects a version such as `1.2.3-rc.1`.

`./scripts/check.sh version-sync` fails when one of these places has another
version. It also fails when a publishable crate is not in the publish list of
`release-npm.yml`, or is before a crate that it depends on.

A release publishes every publishable crate, also a crate without a change since
the last release.

### Oxc version

The workspace follows the latest Oxc minor version. The target is a release
within 14 days of an Oxc minor version.

A new Oxc minor version needs a new minor version of the suite. It breaks each
host of `oxc_coverage_transform` and each user of the `ast-api` feature, because
they exchange Oxc types with the suite.

For each new Oxc minor version:

1. Change the `oxc_*` versions in the root `Cargo.toml`, and the Oxc version in
   `README.md`.
2. Set `rust-version` to the minimum Rust version of Oxc or higher. Change it
   also in `AGENTS.md` and `README.md`.
3. Add a row to the version table in `crates/oxc_coverage_transform/README.md`.
4. Run `./scripts/check.sh istanbul-diff` and
   `./scripts/check.sh real-world-gates`.
5. Compare the instrumented code and the source maps before and after the change
   on the real-world corpus. No gate compares them. State each difference in the
   pull request and in the release notes.

## Releasing

A maintainer releases from `main`:

1. Run `./scripts/version.py set <version>`.
2. Open a pull request with the change, and merge it. The merge commit is the
   release commit.
3. If a publishable crate is not on crates.io, do its first publish as described
   below.
4. Push the tag `v<version>` on the release commit.

The tag starts `.github/workflows/release-npm.yml`. The workflow publishes the
crates first, then the npm packages. It fails before the build when the tag is
not `v<workspace version>`.

Before the first publish, the workflow compares each crate that crates.io
already has at this version with the source of the tag. An equal crate gets no
second publish, so you can run a failed workflow again. A different crate fails
the job. Then use a new version.

### First publish of a crate

crates.io trusted publishing cannot create a crate. For each new publishable
crate, a maintainer does these steps one time, before step 4 of the release:

1. Check out the release commit. A publish from another commit can fail the
   comparison in the workflow.
2. Run `cargo publish -p <crate>` with a crates.io API token.
3. Register the trusted publisher in the crates.io settings of the crate:
   - repository: `fallow-rs/oxc-coverage`
   - workflow: `release-npm.yml`
   - environment: `release`

## Submitting changes

1. Fork the repository and branch from `main`.
2. Make the change and prove it works. Keep permanent CI tests only when they
   meet the keep bar in [AGENTS.md](AGENTS.md#testing-policy).
3. Run the profiles that the change touches. The pre-push hook runs
   `pre-push`. Run `all-local` when the change touches the N-API binding, the
   package surface or more than one crate.
4. Open a pull request. Describe what changed, why it changed, and the test
   plan (including ephemeral verification or `Tests kept: none` for narrow
   fixes).

When the pull request closes an issue, put `Closes #N`, `Fixes #N`, or
`Resolves #N` in its body. GitHub closes the issue when you merge the pull
request into `main`. A bare `#N` does not close it.

## License

By contributing, you agree that your contributions will be licensed under the
MIT License.
