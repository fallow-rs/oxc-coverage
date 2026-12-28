# oxc-coverage-instrument for Node.js

Istanbul-compatible JavaScript and TypeScript coverage instrumentation, built on
the [Oxc](https://oxc.rs) parser and exposed to Node.js through napi-rs.

> **Unofficial.** Independent community project built on Oxc crates. Not part
> of, affiliated with, or endorsed by the Oxc project.

## Overview

The `oxc-coverage-instrument` npm package wraps the native instrumenter. It
exposes instrumentation, coverage remapping, V8-to-Istanbul conversion, coverage
summaries, and a part of the Istanbul reporters. It also has two Vitest coverage
providers, and a Babel plugin that replaces `babel-plugin-istanbul`. Adapters
connect it to Vitest's Istanbul provider, `vite-plugin-istanbul`, and
`karma-coverage`.

```bash
npm install oxc-coverage-instrument
```

```javascript
import { instrument } from 'oxc-coverage-instrument';

const result = instrument(source, 'file.js', {
  coverageVariable: '__coverage__',
  sourceMap: true,
});

result.code;                                         // instrumented source
const coverageMap = JSON.parse(result.coverageMap);  // Istanbul format
result.coverageHash;                                 // `hash` of the runtime coverage object
result.sourceMap;                                    // source map JSON, when enabled
```

Pass `{ compat: 'istanbul' }` when replacing an existing
`istanbul-lib-instrument` instance without changing coverage denominators or
metadata shape. The profile disables Oxc's logical-assignment and optional-chain
branches, uses Istanbul's anonymous function names and method spans, and emits
its empty synthetic `else` locations. Without the profile, existing Oxc
extensions remain enabled.

## Key Features

### Vitest

Requires `vitest` and `@vitest/coverage-istanbul` 4.1.5 or newer, which is where
the `coverage.instrumenter` option was added.

```typescript
import { defineConfig } from 'vitest/config'
import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest'

export default defineConfig({
  test: {
    coverage: {
      provider: 'istanbul',
      instrumenter: (options) => createOxcInstrumenter(options),
    }
  }
})
```

The factory forwards `coverageVariable` and `ignoreClassMethods` to the native
instrumenter. Collection, merging, and reporting in the Istanbul provider are
untouched.

The adapter auto-detects raw TypeScript: when the filename ends in `.ts`,
`.tsx`, `.mts`, or `.cts` and no `inputSourceMap` was supplied, it runs an
in-process TypeScript-strip pass, so the output is executable JavaScript and the
coverage map points at the original `.ts` source. No `@babel/preset-typescript`
or upstream `tsc` step is needed.

Set `stripTypescript: false` when running under a toolchain that pre-transforms
TypeScript without emitting an `inputSourceMap`
(`@vitejs/plugin-react-swc` in some configurations, Bun's TypeScript runner,
Node 23 and newer with `--experimental-strip-types`). Set `stripTypescript: true`
to force the strip pass regardless of filename or `inputSourceMap`.

The adapter embeds the input source map in each file coverage, as
`inputSourceMap`, so that the remap can find it. `@vitest/coverage-istanbul`
5.1 and newer keep the maps themselves, so the adapter does not embed them
there. The copy would go into the code of each module and into each coverage
dump. The adapter finds the version from the current working directory. When
Vitest runs from another directory than its `root`, set
`embedInputSourceMap: true` (Vitest 5.0) or `false` (Vitest 5.1 and newer).

See `examples/vitest-typescript/` in the repository for a working project.

### Vitest coverage provider

The package also has two complete coverage providers. They replace
`@vitest/coverage-istanbul` and `@vitest/coverage-v8`: the native code
instruments or converts, merges, remaps, and writes some of the reports. They
need Vitest 5.1 or newer and two Istanbul packages of Vitest:

```bash
npm install -D oxc-coverage-instrument @vitest/istanbul-lib-coverage @vitest/istanbul-lib-report
```

```typescript
import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    coverage: {
      provider: 'custom',
      customProviderModule: 'oxc-coverage-instrument/vitest-provider',
    }
  }
})
```

| `customProviderModule` | Replaces | Counts |
|:--|:--|:--|
| `oxc-coverage-instrument/vitest-provider` | `@vitest/coverage-istanbul` | Istanbul counters in the code. Works in browser mode. |
| `oxc-coverage-instrument/vitest-provider/v8` | `@vitest/coverage-v8` | The coverage that V8 measures in Node.js. |

The `coverage` options of Vitest work as before: `include`, `exclude`,
`reporter`, `thresholds`, `watermarks`, `ignoreClassMethods`, and the other
shared options. `thresholds.autoUpdate` also needs the `magicast` package.

With the Istanbul provider, each worker writes only its counters. The main
process keeps the location maps in native memory and adds the counters there.
With the V8 provider, each worker writes the coverage that V8 measured, and the
main process converts it. In both cases, JavaScript gets the coverage map only
after the merge, for the thresholds and the reports. When Vitest caches modules
on disk, the Istanbul provider also gives Vitest the location maps of each
module as JSON for that cache.

**Reports.** The `json-summary`, `lcovonly`, `cobertura`, and `native-html`
reports are native. The provider writes `json` itself, in JavaScript. `lcov` is
the native `lcovonly` plus the HTML report of Vitest. `text`, `text-summary`,
`html`, and all other reporters come from `@vitest/istanbul-lib-report`. Of the
default reporters of Vitest, only `json` does not come from that package.

The native `lcovonly` writes `anonymous_0` for `(anonymous_0)`, and `-` for a
branch in code that never ran. The native `json-summary` has no `branchesTrue`
entry. For a report without files, the native `cobertura` writes `1.0000` for the
rates, not `NaN`.

`native-html` writes the HTML report of this package. Its source view has no
syntax colors.

A native report, or `json`, uses `@vitest/istanbul-lib-report` instead, and logs
a line, in these cases:

- The reporter has an option that the native version does not support, for
  example `skipEmpty`.
- The `file` option is an absolute path or `-`.
- The reporter is `json-summary`, `lcovonly`, or `cobertura`, and a covered file
  is outside the project root.
- `native-html` has watermarks that differ per metric, or a low watermark other
  than 50.
- `native-html` runs on the WebAssembly binding, which has no HTML reporter.

**Differences from the Vitest providers.**

- The `instrumenter` option has no effect. For the default profile, use
  `createOxcInstrumenter` with `@vitest/coverage-istanbul`.
- The Istanbul provider needs Vite to transform the modules. A project with
  `experimental.viteModuleRunner: false` stops the run with an error.
- The V8 provider does not support browser mode or `coverage.ignoreNode`. Both
  stop the run with an error.
- The V8 provider reads `istanbul`, `v8`, `c8`, and `node:coverage` ignore
  comments. For `node:coverage` it supports `ignore start`, `ignore stop`, and
  `ignore next N`, but not `ignore if` and `ignore else`.
- The V8 provider gives some functions a better name than
  `@vitest/coverage-v8`, for example `label` in place of `(anonymous_0)`.

Vitest loads a custom provider from `node_modules`. In a project that uses
`happy-dom` or `jsdom`, a symlink to a package outside the project root does
not work. Install the package from npm or from a tarball.

See `examples/vitest-provider/` in the repository for a project that compares
all four providers.

### Legacy decorators

By default, decorator syntax (Stage 3 and legacy `experimentalDecorators` alike)
flows through the strip pass verbatim. Counters land on the surrounding class
bodies and methods, and a downstream tool (Babel, `tsc`, SWC, or native Node
decorators) lowers them at runtime.

Set `experimentalDecorators: true` on the instrument call, or on
`createOxcInstrumenter`, to lower legacy decorators in-process into
`_decorate(...)` calls. Add `emitDecoratorMetadata: true` to also emit
`_decorateMetadata("design:type", ...)`,
`_decorateMetadata("design:paramtypes", ...)`, and
`_decorateMetadata("design:returntype", ...)`. NestJS dependency injection,
TypeORM column type inference, and class-validator all read that metadata.

`createOxcInstrumenter` promotes `emitDecoratorMetadata: true` to also enable
`experimentalDecorators`, matching `tsconfig.json` semantics. The bare
`instrument()` binding rejects that combination with an `Error` instead, so the
underlying Rust `DecoratorMode` keeps invalid states unrepresentable.

With `emitDecoratorMetadata` on, `strictNullChecks` decides how a nullable union
is written into `design:type`, mirroring the `tsconfig.json` flag of the same
name. It defaults to `true`, matching `tsc` under `strict`, so `foo: string |
null` emits `Object`. Set it to `false` if your sources are compiled without
`strictNullChecks`: `null` and `undefined` are then elided from the union first
and the same property emits `String`. A mismatch is silent. The instrumented code
runs either way, but the metadata consumers above resolve a different type than
`tsc` produced.

Lowered output imports helpers from
[`@oxc-project/runtime`](https://www.npmjs.com/package/@oxc-project/runtime):

```bash
npm install @oxc-project/runtime
```

`Cannot find module '@oxc-project/runtime/helpers/decorate'` at test time means
the package is missing from the consumer. Install it as a regular dependency,
not a dev dependency, so it is present wherever the instrumented code runs. The
relationship mirrors `babel-plugin-transform-typescript-metadata` and
`@babel/runtime` in a Babel pipeline.

### vite-plugin-istanbul

Requires `vite-plugin-istanbul` 9.0.0 or newer, which is where the
`instrumenter` option was added.

```typescript
import { defineConfig } from 'vite'
import istanbul from 'vite-plugin-istanbul'
import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest'

export default defineConfig({
  plugins: [
    istanbul({
      instrumenter: createOxcInstrumenter(),
      include: ['src/**/*.{js,ts,jsx,tsx}'],
      exclude: ['node_modules', 'test/'],
    }),
  ],
})
```

### Karma

Requires `karma-coverage` 2. The `oxc-coverage-instrument/karma` subpath
exports an `Instrumenter` class with the shape that
`coverageReporter.instrumenters` expects: `instrument(code, filename,
callback, inputSourceMap)`, `instrumentSync()`, `lastSourceMap()`, and
`lastFileCoverage()`.

```javascript
// karma.conf.js
module.exports = (config) => {
  config.set({
    preprocessors: { 'src/**/*.js': ['coverage'] },
    reporters: ['progress', 'coverage'],
    coverageReporter: {
      instrumenters: { oxc: require('oxc-coverage-instrument/karma') },
      // karma-coverage matches these patterns against the absolute path.
      instrumenter: { '**/*.js': 'oxc' },
      instrumenterOptions: { oxc: { compat: 'istanbul' } },
    },
  });
};
```

`instrumenterOptions.oxc` accepts the options of `createOxcInstrumenter()`,
for example `compat`, `coverageVariable`, `ignoreClassMethods`, and
`reportLogic`. The exception is `embedInputSourceMap`, which has no effect.
Keep the default `coverageVariable` under Karma. The `karma-jasmine` adapter
sends only `window.__coverage__` to the reporter, so a different variable gives
an empty report. The istanbul instrumenter has the same limit. The adapter does
not use the Babel code-generation options that `karma-coverage` adds, for
example `autoWrap` and `codeGenerationOptions`.
`lastSourceMap()` returns a map only when `karma-coverage` sets
`produceSourceMap`, which it does when the input file has a source map. An
input source map composes into the output map and stays on the file coverage,
so the reports point at the original source.

With `compat: 'istanbul'`, the statement, function, and branch maps and the
hit counts are the same as with the default instrumenter of `karma-coverage`. The
[Karma example](../../examples/karma/) checks this in headless Chrome.

### Storybook

`@storybook/addon-coverage` gives its `istanbul` options to
`vite-plugin-istanbul` on the Vite builder. Version 3.0.2 of the addon depends
on `vite-plugin-istanbul` 6, which has no `instrumenter` option. Install
version 9 and make the addon use it with an override:

```bash
npm install -D @storybook/addon-coverage vite-plugin-istanbul@^9 oxc-coverage-instrument
```

```json
{
  "overrides": {
    "vite-plugin-istanbul": "$vite-plugin-istanbul"
  }
}
```

With pnpm, put the same entry in `pnpm.overrides`. Yarn `resolutions` does
not accept a `$` reference, so give a version range:

```json
{
  "resolutions": {
    "vite-plugin-istanbul": "^9.0.1"
  }
}
```

Then give the instrumenter to the addon:

```typescript
// .storybook/main.ts
import type { StorybookConfig } from '@storybook/react-vite'
import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest'

const config: StorybookConfig = {
  framework: '@storybook/react-vite',
  stories: ['../src/**/*.stories.tsx'],
  addons: [
    {
      name: '@storybook/addon-coverage',
      options: {
        istanbul: { instrumenter: createOxcInstrumenter({ compat: 'istanbul' }) },
      },
    },
  ],
}

export default config
```

`test-storybook --coverage` then collects coverage from the
`oxc-coverage-instrument` counters. The
[`examples/storybook-vite`](https://github.com/fallow-rs/oxc-coverage/tree/main/examples/storybook-vite)
project compares this coverage with the coverage of `istanbul-lib-instrument`.
The webpack builder does not accept an instrumenter yet: the addon makes its
own `istanbul-lib-instrument` instance there.

### Babel, Jest, and nyc

`oxc-coverage-instrument/babel` is a Babel plugin that replaces
`babel-plugin-istanbul`. It accepts the options of `babel-plugin-istanbul`.
For a file that it instruments, it gives the same coverage: the same
statement, function, and branch entries, the same key order, and the same
`hash`. Some syntax is not supported (see the limits below). Babel 7 and
Babel 8 are supported. `@babel/core` is an optional peer dependency.

```javascript
// babel.config.js
module.exports = {
  plugins: ['oxc-coverage-instrument/babel'],
};
```

Options, with the same meaning as in `babel-plugin-istanbul`: `cwd`,
`include`, `exclude`, `extension`, `excludeNodeModules`,
`useInlineSourceMaps`, `inputSourceMap`, `ignoreClassMethods`,
`coverageVariable`, `reportLogic`, and `onCover`. After the transform,
`result.metadata.coverage` holds the coverage object of the file.

Two options are new:

| Option | Default | Effect |
|:--|:--|:--|
| `compat` | `'istanbul'` | `null` turns on the branch entries of `oxc-coverage-instrument` for `??=`, `\|\|=`, `&&=`, and optional chains. |
| `onlyWithIstanbul` | `false` | Instrument a file only when `babel-plugin-istanbul` is in the same Babel run, and use its options. |

**Jest.** With `coverageProvider: 'babel'` (the default), `babel-jest` adds
`babel-plugin-istanbul` for `jest --coverage`. Set `onlyWithIstanbul: true`:

```javascript
// babel.config.js
module.exports = {
  presets: ['@babel/preset-env', '@babel/preset-typescript'],
  plugins: [['oxc-coverage-instrument/babel', { onlyWithIstanbul: true }]],
};
```

The plugin then runs only for `jest --coverage`. It takes the options that
Jest gives to `babel-plugin-istanbul`, and `babel-plugin-istanbul` skips the
file because it finds the counters. Untested files in
`collectCoverageFrom` are also reported.

**nyc.** Use the plugin in place of `istanbul` in the Babel config, and keep
`"sourceMap": false` and `"instrument": false` in the nyc config. With no
plugin options, the plugin reads `include`, `exclude`, and `extension` from
the `NYC_CONFIG` environment variable that nyc sets. The plugin does not read
`.nycrc` files itself, so outside nyc, give the options in the Babel config.

`examples/jest-babel/` in the repository runs Jest and nyc with mocha with
both plugins and compares the `coverage-final.json` files.

How it works, and the limits:

- The plugin instruments the source text in `parserOverride`, before Babel
  parses it. The coverage therefore describes the original source, as with
  `babel-plugin-istanbul`, and the position of the plugin in the list has no
  effect.
- Babel permits only one plugin that overrides the parser in a run. Do not
  use this plugin together with another plugin that returns an AST from
  `parserOverride`. With `onlyWithIstanbul`, the plugin instruments in
  `Program.enter` instead, so put it first in the list.
- The plugin parses a file with the language of the Babel parser plugins.
  The `jsx` plugin (from `@babel/preset-react`) and the `typescript` plugin
  apply also to a `.js` file. These files do not work, and Babel stops with a
  parse error that names the file. `babel-plugin-istanbul` instruments them:
  - Flow syntax.
  - Syntax proposals that the native parser does not parse, for example the
    `pipelineOperator`, `doExpressions`, and `exportDefaultFrom` parser
    plugins.
  - `allowReturnOutsideFunction` together with JSX or TypeScript. Without
    JSX and TypeScript, a `return` at the top level works.
- Do not give `onCover` to `babel-plugin-istanbul` in the same Babel run.
  For a file that this plugin instrumented, `babel-plugin-istanbul` cannot
  call its `onCover`, so the plugin stops with an error that tells you this.
  Give `onCover` to this plugin.
- `include` and `exclude` use `test-exclude` when it is installed (Jest, nyc,
  and `babel-plugin-istanbul` install it). Without it, the plugin applies the
  same rules with `path.matchesGlob()` of Node.js.
- `coverageGlobalScope` is not supported. The coverage object is always on
  `globalThis`.
- The plugin is not much faster than `babel-plugin-istanbul` in a Babel run.
  Babel still parses and prints the instrumented code, and that is most of the
  time.

### Custom Vite or Rollup plugin

```javascript
import { instrument } from 'oxc-coverage-instrument';

export function coveragePlugin() {
  return {
    name: 'coverage-instrument',
    transform(code, id) {
      if (process.env.COVERAGE && /\.[jt]sx?$/.test(id) && !id.includes('node_modules')) {
        const result = instrument(code, id, { sourceMap: true });
        return { code: result.code, map: result.sourceMap ? JSON.parse(result.sourceMap) : undefined };
      }
    },
  };
}
```

### Function counters only

Set `counters: 'functions'` to add a counter to each function of `fnMap` and to
nothing else. The code is smaller and runs fewer increments:

```js
const result = instrument(source, 'file.js', { counters: 'functions' });
```

The coverage map is a valid Istanbul map with an empty `statementMap` and
`branchMap`. Its `fnMap` is equal to the `fnMap` of the default, `'all'`. The
[Rust README](https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_instrument/README.md#function-counters-only)
gives the one exception. `reportLogic: true` and
`trackOptionalChainBranches: true` need branch counters, so `instrument` throws
an error for them. The Vitest, Karma, and Babel integrations accept only
`'all'`.

### External coverage maps

The coverage map is most of the size of the instrumented code. Set
`coverageMapStorage: 'external'` to keep it out of the code. The code then has
the counters only:

```js
const result = instrument(source, 'src/a.js', { coverageMapStorage: 'external' });

globalThis.__coverage__['src/a.js'];
// { path: 'src/a.js', s: [1, 0], f: [4], b: [[3, 1]], hash: '88c81dc1c3615a18' }
```

Keep `result.coverageMap` and `result.coverageHash`. No Istanbul tool can read
the runtime object without the map. `result.coverageHash` is equal to `hash` of
the runtime object when the counters belong to that map. The hash finds stale
counters. It is not an identity: two files, or two versions of one file, can have
equal hashes.

The index in `s`, `f`, and `b` is the counter id. An id without a counter has `0`
in `s` and `f`, and `[]` in `b`. `f` is always present. `s` and `b` are absent when
the file has no such counter. With `reportLogic: true`, `bT` is an object with
branch ids as keys.

The Vitest, Karma, and Babel integrations read the map from the runtime object,
so they accept only `'inline'`.

### Production coverage

Use both options to find the functions that run in production. The page then
downloads function counters and no map:

1. In the build, instrument each module and keep its map and its hash. Do not
   publish them with the page.

   ```js
   const result = instrument(source, 'src/a.js', {
     counters: 'functions',
     coverageMapStorage: 'external',
   });
   const entry = { coverageMap: result.coverageMap, coverageHash: result.coverageHash };
   ```

2. In the page, send the entries of `globalThis.__coverage__` to your server.
   Send the version of the build with them.
3. On the server, find the entry of that build and that path. Then apply the
   counters:

   ```js
   import { applyCounters } from 'oxc-coverage-instrument';

   const fileCoverage = JSON.parse(
     applyCounters(entry.coverageMap, entry.coverageHash, JSON.stringify(counters)),
   );
   ```

`fileCoverage` is a usual Istanbul `FileCoverage`. `applyCounters` throws an error
when the hash, the path, or the number of counters does not agree with the map.
Each call replaces the counts of the map. To add the counts of many pages,
merge their results. `mergeCoverageMaps` reads objects with the path as the key:

```js
import { mergeCoverageMaps } from 'oxc-coverage-instrument';

const total = JSON.parse(
  mergeCoverageMaps(fileCoverages.map((file) => JSON.stringify({ [file.path]: file }))),
);
```

The hash finds counters of another build, but it does not identify a file. Find
the entry by build and path, not by hash.

### Remapping coverage

`remapCoverageMap` walks a coverage map through its embedded `inputSourceMap`.
Pass `{ dropUnmapped: true }` to drop statement, function, and branch entries that
fail to remap along with their `s`, `f`, `b`, and `bT` slots:

```js
import { remapCoverageMap } from 'oxc-coverage-instrument';

const remapped = JSON.parse(
    remapCoverageMap(JSON.stringify(coverageMap), { dropUnmapped: true }),
);
```

Set `composeInputSourceMap: true` alongside `inputSourceMap` on the `instrument`
call to fold the input map in eagerly instead. The coverage map is then keyed by
the original source path, carries original-source positions, and has no
`inputSourceMap`, so a later `remapCoverageMap` is a no-op.

### Summaries and reports

`summarizeCoverage` returns the total and per-file metrics of a coverage map.
The numbers match `istanbul-lib-coverage`, including the truncation of `pct` to
two decimals:

```js
import { summarizeCoverage } from 'oxc-coverage-instrument';

const { total, files } = summarizeCoverage(JSON.stringify(coverageMap));
total.lines.pct; // for example 66.66
```

`pct` is always a number. For a map without files it is `100`, where
`istanbul-lib-coverage` gives `"Unknown"`. Before you compare `pct` with a
threshold, make sure that `files` has an entry.

`createReport` renders the `text`, `text-summary`, `json-summary`, `lcov`, or
`cobertura` report and returns it as a string. Pass `rootDir` to make the `lcov`
and `cobertura` source paths relative; without it, paths stay as the coverage map
records them. Pass `process.cwd()` to match `istanbul-reports`:

```js
import { createReport } from 'oxc-coverage-instrument';
import { writeFileSync } from 'node:fs';

const json = JSON.stringify(coverageMap);
writeFileSync('coverage/lcov.info', createReport(json, 'lcov', { rootDir: process.cwd() }));
console.log(createReport(json, 'text'));
```

`writeHtmlReport` writes the html report into a directory and creates it when
needed. It reads the source files from disk, remaps entries that carry an
`inputSourceMap`, and accepts a `greenThreshold` in `[0, 100]` (default `80`):

```js
import { writeHtmlReport } from 'oxc-coverage-instrument';

writeHtmlReport(JSON.stringify(coverageMap), 'coverage/html', { rootDir: process.cwd() });
```

`writeHtmlReport` returns the total metrics that the pages show, in the shape of
`summarizeCoverage().total`. Use them for a threshold when the map carries an
`inputSourceMap`. For a report without files, the pages show `Unknown%` and each
`pct` is `100`.

The pages show the source code without syntax colors. The html report of the
`oxc-coverage-instrument` command line has syntax colors.

The html reporter is only in the native bindings. The WebAssembly binding returns
an error for `writeHtmlReport` and keeps the other reports.

`createReport` and `summarizeCoverage` do not remap. Call `remapCoverageMap`
first when the map carries an `inputSourceMap`.

## Migration from `0.24`

Remove these options from your configuration:

- `instrument()` rejects a removed option, as it rejects each unknown option.
- The integrations for Vitest and Karma ignore it.
- The Babel plugin counts it as an explicit plugin option, as
  `babel-plugin-istanbul` does with an unknown option. The plugin then does not
  read the nyc config, so it can instrument a file that the nyc config excludes.

| `0.24` | Now |
|:-------|:----|
| `functionIdentityOverlay` of `instrument()`, Vitest, and Karma | Removed, without a replacement. |
| `x_fallow_functionMap` in a coverage map | Removed, without a replacement. |
| The `IstanbulFunctionIdentity` type of `oxc-coverage-instrument/vitest` | Removed, without a replacement. |
| `wallTime` of `instrument()`, Vitest, Babel, and Karma | Removed. `@fallow-cli/instrument` has wall-time sampling. |
| The `WallTimeOptions`, `FunctionWallTime`, and `FileWallTime` types | Removed. `@fallow-cli/instrument` has wall-time sampling. |
| The `OxcWallTimeOptions` and `WallTimeStore` types of `oxc-coverage-instrument/vitest` | Removed. `@fallow-cli/instrument` has wall-time sampling. |

## Migration from `0.22`

| Before | After |
|:-------|:------|
| `writeHtmlReport` writes source code with syntax colors (`stok-` classes) | `writeHtmlReport` writes source code without syntax colors. The command line writes the report with syntax colors. |

The npm package does not contain the command line.
[Install it from Git](https://github.com/fallow-rs/oxc-coverage#rust-and-the-command-line),
then give it the coverage file. `--root` is the directory of your project:

```bash
oxc-coverage-instrument report --format html --root /repo coverage-final.json --output-dir coverage/
```

## Architecture

The package is a napi-rs binding over the crates of this repository.
The instrumentation, remapping, conversion, and reporters of the binding are
Rust code. The integrations for Vitest, Babel, and Karma are JavaScript code on
top of the binding.
Coverage maps cross the boundary as JSON strings rather than as object graphs,
which keeps one serialization format between the native and WebAssembly bindings.

### Runtime matrix

The npm package ships prebuilt native bindings for seven platforms plus two
WebAssembly fallbacks: `@oxc-coverage-instrument/binding-wasm32-wasi` for
runtimes with `SharedArrayBuffer`, and a single-threaded `wasm32-wasip1` variant
for runtimes without it. The WASM binding is selected when no matching native
binary is available, or explicitly through `NAPI_RS_FORCE_WASI`. npm installs both
WebAssembly packages on each operating system and CPU, because the `browser`
export selects one of them at run time. Their `engines` field requires Node.js
20.19, 22.13, or 23.5 and later.

| Runtime | Binding | Notes |
|:--------|:--------|:------|
| Node 18+ on macOS, Linux with glibc, and Windows (x64 and arm64), and on Linux with musl (x64) | native | Preferred when a matching `.node` is installed. CI tests Node 22, 24, and 26. |
| Node 20.19, 22.13, or 23.5 and later on other platforms, for example Linux with musl on arm64 | wasm | Loads via `node:wasi` and emits an experimental-feature warning. |
| Deno 2.x | wasm | Uses Deno's `node:wasi` polyfill. Live deploy smoke tracked in [#88](https://github.com/fallow-rs/oxc-coverage/issues/88). |
| Browser with COOP/COEP | threaded wasm | Imports the `browser` export and uses the `wasm32-wasip1-threads` binding when `SharedArrayBuffer` is available. Requires `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp`, and an ESM bundler with top-level await. webpack 4 and Parcel 1 are not supported. |
| Browser without COOP/COEP | single-threaded wasm | Falls back to the `wasm32-wasip1` binding. |
| Bun (supported targets) | native | Bun's `node:wasi` is incomplete ([oven-sh/bun#16156](https://github.com/oven-sh/bun/issues/16156)), so the native binding is used. |
| Cloudflare Workers | single-threaded wasm | Workers has no `SharedArrayBuffer`; the `browser` export selects `wasm32-wasip1`. |
| StackBlitz / WebContainer | partial | Newer WebContainer images load the wasm binding; older ones may fall through. Live smoke tracked in [#88](https://github.com/fallow-rs/oxc-coverage/issues/88). |

`examples/wasm-node/` is an end-to-end Node smoke exercising native and WASM.
`examples/cloudflare-workers/` checks that the parsed `FileCoverage` of the Worker
equals the native one, without credentials.

`NAPI_RS_FORCE_WASI` opts out of the native binding even when one is available.
Set it to `1` to prefer WASM and fall back to native if the WASM binding cannot
load, or to `error` to fail loudly instead of falling back. The variable is read
by the napi-rs 3 loader, not by this package.

The type declarations of this package describe each option: `index.d.ts` for the
functions, and `vitest.d.ts`, `babel.d.ts`, and `karma.d.ts` for the integrations.
The Rust crate has the same instrumentation semantics.
[Its README](https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_instrument/README.md)
describes them, and lists the differences from `istanbul-lib-instrument`.
