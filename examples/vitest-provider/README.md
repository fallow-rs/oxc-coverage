# Vitest coverage provider example

One small project with the two coverage providers of `oxc-coverage-instrument`,
and a test that compares them with the providers of Vitest.

## What this shows

- `vitest.config.ts` uses `oxc-coverage-instrument/vitest-provider`, which
  replaces `@vitest/coverage-istanbul`.
- `vitest.config.v8.ts` uses `oxc-coverage-instrument/vitest-provider/v8`, which
  replaces `@vitest/coverage-v8`.
- The sources are TypeScript, JavaScript, a Vue component, and a JSON file, in a
  Node.js project and a `happy-dom` project. Two files have ignore comments, and
  no test loads `src/untested.ts`. `src/types.ts` has only types, so it has no
  code to count.

## Run

```bash
cd examples/vitest-provider
npm install
npm run coverage
npm run coverage:v8
npm run verify
```

`npm run verify` checks these points:

- The Istanbul provider gives the same coverage map, summary, and `lcov.info` as
  `@vitest/coverage-istanbul`.
- The V8 provider gives the same metrics per file as `@vitest/coverage-v8`.
- Thresholds, watch reruns, the file system cache, and the HTML report work.

## Use a local build

`npm install` copies the package, but not its native binary. To test a branch,
build the binding and install a tarball that contains it:

```bash
npm --prefix ../../crates/oxc_coverage_instrument_napi run build:debug
npm install --no-save "$(node ../../scripts/pack-local-package.mjs /tmp/oxc-coverage-pack)"
```

A symlink to the package does not work here. Vitest loads the provider through
Vite in the `happy-dom` project, and Vite cannot resolve a file outside the
project root.
