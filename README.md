# oxc-coverage

[![CI](https://github.com/fallow-rs/oxc-coverage/actions/workflows/ci.yml/badge.svg)](https://github.com/fallow-rs/oxc-coverage/actions/workflows/ci.yml)
[![Coverage](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/fallow-rs/oxc-coverage/badges/coverage.json)](https://github.com/fallow-rs/oxc-coverage/actions/workflows/coverage.yml)
[![Crates.io](https://img.shields.io/crates/v/oxc_coverage_instrument.svg)](https://crates.io/crates/oxc_coverage_instrument)
[![npm](https://img.shields.io/npm/v/oxc-coverage-instrument.svg)](https://www.npmjs.com/package/oxc-coverage-instrument)
[![docs.rs](https://docs.rs/oxc_coverage_instrument/badge.svg)](https://docs.rs/oxc_coverage_instrument)
[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Faster Istanbul coverage for JavaScript and TypeScript. It replaces the step
of Istanbul coverage that inserts the coverage counters into your code, with
Rust code built on the [Oxc](https://oxc.rs) parser. With
`compat: 'istanbul'`, the coverage numbers stay the same.

> **Unofficial.** This is an independent community project that builds on Oxc
> crates. It is not part of, affiliated with, or endorsed by the Oxc project.

## Use it with Vitest

You need Vitest 4.1.5 or newer.

**1. Install** the Istanbul coverage provider and this package:

```bash
npm install -D @vitest/coverage-istanbul oxc-coverage-instrument
```

**2. Add the instrumenter** to the coverage config in `vitest.config.ts`. This
is the only change. `compat: 'istanbul'` keeps the coverage numbers equal to
those of Vitest's own instrumenter:

```ts
import { defineConfig } from 'vitest/config';
import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest';

export default defineConfig({
  test: {
    coverage: {
      provider: 'istanbul',
      instrumenter: (options) => createOxcInstrumenter({ ...options, compat: 'istanbul' }),
    },
  },
});
```

**3. Run your tests** with coverage, as before:

```bash
npx vitest run --coverage
```

TypeScript, TSX, and JSX work without extra setup: Vite compiles them as usual,
and the coverage points at your `.ts` and `.tsx` lines. Your other coverage
settings (`include`, `exclude`, `reporter`, `thresholds`, Vitest projects,
browser mode) stay as they are.

**4. Optional: see more untested cases.** Remove `compat: 'istanbul'` to use
the default profile. It also counts the branches of optional chains, `??=`,
`||=`, and `&&=`, and gives anonymous functions the name that they get at
runtime. Your branch percentage can then change, so check your branch
thresholds (see [More detail with the default profile](#more-detail-with-the-default-profile)).

**5. Optional: use the complete coverage provider.** With Vitest 5.1 or newer,
this package can also merge and remap the coverage and write some of the reports
in Rust. It replaces `@vitest/coverage-istanbul`, and the coverage numbers stay
the same:

```bash
npm install -D oxc-coverage-instrument @vitest/istanbul-lib-coverage @vitest/istanbul-lib-report
```

```ts
coverage: {
  provider: 'custom',
  customProviderModule: 'oxc-coverage-instrument/vitest-provider',
},
```

Use `oxc-coverage-instrument/vitest-provider/v8` to replace
`@vitest/coverage-v8`. See the
[npm package README](crates/oxc_coverage_instrument_napi/README.md#vitest-coverage-provider)
for the reports and the limits, and [`examples/vitest-provider`](examples/vitest-provider/)
for a project that compares the providers.

The [examples](examples/) show React, a monorepo with Vitest projects, and CI
reports (`lcov`, `cobertura`, coverage thresholds).

## Is it worth it?

Vitest has two coverage providers. `v8` reads the coverage that the V8 engine
collects. `istanbul` inserts counters into your code before the tests run; that
works in every browser that Vitest's browser mode supports, and gives Istanbul's
exact statement, branch, and function counts. This package replaces the step
that inserts the counters.

The table shows the test suites of four open-source projects with Vitest
5.1.1, `oxc-coverage-instrument` 0.21.2 from npm, and the setup above
(`compat: 'istanbul'`). It comes from one
[CI run](https://github.com/fallow-rs/oxc-coverage/actions/runs/44543640971)
on 2026-11-19: a GitHub-hosted runner (4 cores), a cold Vitest cache before
each run, and the median of 3 runs per mode
([method and full results](examples/vitest-real-projects/#vitest-51)).

"Instrumentation" is the time of all Vitest workers together in the
instrumenter step. The other columns are the time of the whole `vitest run`:

| Project | Instrumentation, Vitest 5.1.1 | Instrumentation, `oxc-coverage-instrument` | Run without coverage | Run, Istanbul with Vitest's instrumenter | Run, Istanbul with `oxc-coverage-instrument` | Run, V8 |
|:--|--:|--:|--:|--:|--:|--:|
| [h3](https://github.com/unjs/h3) (HTTP framework) | 0.2 s | < 0.1 s | 12.4 s | 15.0 s | 14.8 s | 14.6 s |
| [hono](https://github.com/honojs/hono) (web framework) | 1.1 s | 0.4 s | 20.5 s | 23.7 s | 23.4 s | 23.7 s |
| [date-fns](https://github.com/date-fns/date-fns) (date library, browser mode) | 0.6 s | 0.3 s | 21.5 s | 33.4 s | 31.1 s | 24.7 s |
| [es-toolkit](https://github.com/toss/es-toolkit) (utility library) | 0.8 s | 0.2 s | 157.9 s | 165.6 s | 165.5 s | 170.0 s |

- **The coverage numbers stay the same.** The covered and total counts of
  lines, statements, functions, and branches are equal to those of Vitest's own
  instrumenter in all four projects.
- **In Node.js tests, a Vitest 5.1 run gains little or nothing.** The
  instrumentation step is 3.1x to 3.6x faster, but it takes about 1 s or less
  with both instrumenters. h3 is 0.2 s (about 1%) shorter, and its ranges did
  not overlap in this run or in two earlier runs with the same adapter. hono is
  0.3 s shorter here, but its ranges overlapped in the two earlier runs.
  es-toolkit shows no measurable difference (0.1 s shorter here, 0.2 s longer
  in an earlier run).
- **In browser mode, the run is about 2.3 s shorter.** For date-fns (2.4x
  faster instrumentation), the coverage overhead goes from 11.9 s to 9.6 s.
  The median is clear, but the runs with `oxc-coverage-instrument` vary more
  (30.3 s to 33.7 s, against 33.3 s to 34.0 s), so the ranges overlap. Two
  earlier runs with the same adapter, on another CPU, gave 2.3 s and 2.4 s;
  the ranges overlapped in one of them.
- **V8 is not always the fastest.** In browser mode it is much faster (24.7 s
  for date-fns), but it works only in Chromium. Its counts also differ a little
  from Istanbul's. In the Node.js tests it is
  0.2 s faster than `oxc-coverage-instrument` for h3, 0.3 s slower for hono,
  and 4.5 s slower for es-toolkit.
- **Use 0.21.2 or newer with Vitest 5.1.** Releases up to 0.21.1 embed the
  input source maps in the coverage of each module. With Vitest 5.1, that made
  date-fns 3.8 s (13%) slower than Vitest's own instrumenter
  ([CI run](https://github.com/fallow-rs/oxc-coverage/actions/runs/44496407604)).
- **Older Vitest versions gain more.** With Vitest 5.0 and 4.1 the step was
  5.7x to 13.4x faster and the whole run 2.1 s to 3.3 s shorter. That
  measurement is from another day, with Node.js 24 and
  `oxc-coverage-instrument` 0.18.0, so do not compare its times with this table
  ([earlier results](examples/vitest-real-projects/#vitest-50-and-41)).
- **Local reruns gain less.** Vitest 5 caches the instrumented files on disk,
  so a rerun with a warm cache skips this step.
- **The projects run with small limits.** hono runs only its `main` project,
  and 2 of its test files fail in every mode, also without coverage. h3
  excludes one test file that times out in some runs. See the
  [notes per project](examples/vitest-real-projects/#notes-per-project).

The complete [coverage provider](#use-it-with-vitest) gains more than the
instrumenter alone, because it also replaces the merge and the remap. Another
run on 2026-12-22, with Vitest 5.1.2 and 3 cold runs per mode, compared it with
`@vitest/coverage-istanbul`
([full results](examples/vitest-real-projects/#coverage-providers)):

| Project | Merge and remap, Vitest | Merge and remap, provider | Run without coverage | Run, `@vitest/coverage-istanbul` | Run, provider |
|:--|--:|--:|--:|--:|--:|
| h3 | 0.40 s | 0.03 s | 9.0 s | 10.8 s | 10.4 s |
| hono | 1.51 s | 0.11 s | 15.6 s | 18.3 s | 17.5 s |
| date-fns (browser mode) | 1.49 s | 0.11 s | 17.2 s | 28.8 s | 21.5 s |
| es-toolkit | 0.77 s | 0.22 s | 104.5 s | 110.3 s | 109.6 s |

The coverage totals are equal in all four projects. In browser mode, the run
with the provider was also shorter than the run with V8 coverage (22.3 s). For
hono and es-toolkit, the ranges of the whole run overlap.

With Vitest 5.1, the reasons to use this package are the provider, the default
profile (next section), browser-mode runs, and the tools that still use
`istanbul-lib-instrument`: Karma, `babel-plugin-istanbul`, and
`vite-plugin-istanbul`. Against `istanbul-lib-instrument` the instrumenter
alone is about 30x faster (see [Benchmarks per component](#benchmarks-per-component)).
In a Babel run the gain is small, because Babel still parses and prints the
code.

### More detail with the default profile

The numbers above use the strict profile (`compat: 'istanbul'`), which gives
the same coverage data as Vitest's instrumenter. The default profile, without
`compat`, records more. It adds a branch entry for each optional chain
(`a?.b`) and each `??=`, `||=`, and `&&=`. It also gives anonymous functions the
name that they get at runtime: the report shows `const onRequest = () => {}`
as `onRequest`, not as `(anonymous_12)`. A branch entry has two or more
paths, for example the two sides of `a ?? b`. On the same four projects:

| Project | Branch entries | Branch paths that no test ran | Functions without a name | Branch coverage |
|:--|--:|--:|--:|--:|
| hono | 2143 → 2375 | 296 → 385 | 1055 → 414 | 93.3% → 92.1% |
| h3 | 1302 → 1491 | 195 → 276 | 268 → 157 | 92.7% → 91.0% |
| date-fns | 776 → 1064 | 211 → 254 | 252 → 45 | 88.4% → 89.4% |
| es-toolkit | 1609 → 1668 | 54 → 68 | 332 → 274 | 98.4% → 98.0% |

Each extra untested path is a case that your tests do not check, for example
`user?.name` when `user` is `null`. The default profile shows you where these
cases are. Your branch percentage changes by up to 1.7 points, up or
down, so check your branch thresholds when you switch.

Choose:

| You use now | Then |
|:--|:--|
| `istanbul` | Add the `instrumenter` line with `compat: 'istanbul'`. Same numbers, less time. |
| `v8` and you are happy | Stay on `v8`. Switch when you need coverage in Firefox or WebKit, or Istanbul's exact counts. |
| `babel-plugin-istanbul` (nyc, Babel builds) | Replace it with `oxc-coverage-instrument/babel` in the Babel config. The coverage is the same. Flow and some syntax proposals are not supported. See the [npm package README](crates/oxc_coverage_instrument_napi/README.md#babel-jest-and-nyc). |
| `vite-plugin-istanbul` | Use the `instrumenter` option of `vite-plugin-istanbul` 9 and newer. See the [npm package README](crates/oxc_coverage_instrument_napi/README.md). |
| Karma with `karma-coverage` | Register `oxc-coverage-instrument/karma` in `coverageReporter.instrumenters`. See [Karma](#karma). |
| `@storybook/addon-coverage` (Vite builder) | Give `istanbul.instrumenter` to the addon and make it use `vite-plugin-istanbul` 9. See [`examples/storybook-vite`](examples/storybook-vite/). The webpack builder does not accept an instrumenter yet. |
| Jest with `coverageProvider: 'babel'` | Add `['oxc-coverage-instrument/babel', { onlyWithIstanbul: true }]` to the Babel config. `coverage-final.json` stays the same. See [`examples/jest-babel`](examples/jest-babel/). |

## The parts

Istanbul coverage has four steps and one data format. This project has one
part for each, and a sixth part for coverage from the V8 engine:

```
your code ─► 1 Instrument ─► tests run ─► 2 Coverage data ─► 3 Remap ─► 4 Summary ─► 5 Reports
                        V8 engine coverage ─► 6 V8 conversion ─┘
```

With the `instrumenter` option above, Vitest uses part 1 only, and does steps 2
to 5 with its own Istanbul packages. With the
[coverage provider](#use-it-with-vitest), Vitest uses parts 1 to 3, or parts 2,
3, and 6 for V8 coverage. The provider also uses part 5 for some of the reports.
The threshold check and the other reports use the JavaScript packages of Vitest,
and `json` is a direct copy of the coverage data. You can also use each part in
your own scripts, for example in a CI step that writes the reports, and in tools
that you build.

| Part | What it does | npm function | Rust crate | Replaces |
|:--|:--|:--|:--|:--|
| 1. Instrument | Adds a counter to each statement, function, and branch. | `instrument()`, `createOxcInstrumenter()`, `oxc-coverage-instrument/babel` | [`oxc_coverage_instrument`](crates/oxc_coverage_instrument/README.md) | `istanbul-lib-instrument`, `babel-plugin-istanbul`, `swc-plugin-coverage-instrument` |
| 2. Coverage data | Sets the format of the counts: `coverage-final.json`. | plain JSON, `mergeCoverageMaps()` | [`oxc_coverage_types`](crates/oxc_coverage_types/README.md) | the data model and the merge of `istanbul-lib-coverage` |
| 3. Remap | Moves the positions from the built JavaScript back to your source files. | `remapCoverageMap()` | [`oxc_coverage_source_maps`](crates/oxc_coverage_source_maps/README.md) | `istanbul-lib-source-maps` |
| 4. Summary | Calculates the totals and the percentages, per file and for the project. | `summarizeCoverage()` | [`oxc_coverage_reports`](crates/oxc_coverage_reports/README.md) | the summaries of `istanbul-lib-coverage` and `istanbul-lib-report` |
| 5. Reports | Writes `text`, `lcov`, `cobertura`, `html`, and other formats. | `createReport()`, `writeHtmlReport()` | [`oxc_coverage_reports`](crates/oxc_coverage_reports/README.md) | a part of `istanbul-reports` |
| 6. V8 conversion | Turns the coverage that V8 records into the format of part 2. | `v8ToIstanbul()`, `mergeV8Functions()` | [`oxc_coverage_v8`](crates/oxc_coverage_v8/README.md) | `ast-v8-to-istanbul`; more detail than `v8-to-istanbul` |

All npm functions are in the `oxc-coverage-instrument` package. They take and
return the coverage data as a JSON string. `summarizeCoverage()` and
`writeHtmlReport()` return the metrics as an object.

In the snippets below, `coverageJson` is a coverage map: one entry per file,
keyed by the file path. Vitest writes it to `coverage/coverage-final.json` when
the `json` reporter is on (it is on by default):

```javascript
import { readFileSync } from 'node:fs';

const coverageJson = readFileSync('coverage/coverage-final.json', 'utf8');
```

`instrument()` and `v8ToIstanbul()` return the data of one file, not a map.
Put it in a map before you pass it on:
`JSON.stringify({ [file.path]: file })`, where `file` is the parsed result.

### 1. Instrument

**What it does.** It reads a source file and writes a copy with a counter on
each statement, function, and branch. When the tests run the copy, each counter
adds one each time its code runs.

**Why use it.** On its own, it is about 30x faster than
`istanbul-lib-instrument`, which Karma, `babel-plugin-istanbul`, and
`vite-plugin-istanbul` use, and about 10x faster than a Babel transform with
`babel-plugin-istanbul`. A full Babel build gains much less, because Babel still
parses and prints the code (see [Benchmarks per component](#benchmarks-per-component)). In Vitest it is
2.4x to 3.6x faster than the instrumenter of Vitest 5.1 and 5.7x to 13.4x
faster than that of Vitest 5.0 and 4.1. With Vitest 5.1 that step takes about
1 s or less, so a run in Node.js gains little (see
[Is it worth it?](#is-it-worth-it)).

**How.** In Vitest, use the setup at the top of this README. In
`vite-plugin-istanbul` 9 and newer, pass `createOxcInstrumenter()` as its
`instrumenter` option. In Storybook with the Vite builder, give the same
instrumenter to `@storybook/addon-coverage` (see
[`examples/storybook-vite`](examples/storybook-vite/)). In your own build
step or plugin, call `instrument()`:

```javascript
import { instrument } from 'oxc-coverage-instrument';

const result = instrument(source, 'src/app.ts', { sourceMap: true, stripTypescript: true });
// result.code: the JavaScript code with the counters
// result.coverageMap: the coverage data of this file, as JSON, with all counts at 0
// result.sourceMap: the source map of result.code
```

When the code runs, the counters go into `globalThis.__coverage__`, keyed by the
file path. That object is the coverage map that the other parts read.

#### Karma

`karma-coverage` 2 accepts a custom instrumenter. Register
`oxc-coverage-instrument/karma` and select it for your files:

```javascript
// karma.conf.js
module.exports = (config) => {
  config.set({
    preprocessors: { 'src/**/*.js': ['coverage'] },
    reporters: ['progress', 'coverage'],
    coverageReporter: {
      instrumenters: { oxc: require('oxc-coverage-instrument/karma') },
      instrumenter: { '**/*.js': 'oxc' },
      instrumenterOptions: { oxc: { compat: 'istanbul' } },
    },
  });
};
```

`karma-coverage` matches the `instrumenter` patterns against the absolute file
path, so start each pattern with `**/`. With `compat: 'istanbul'`, the
statement, function, and branch maps and the hit counts are the same as with
the default instrumenter of `karma-coverage`. The [Karma example](examples/karma/) runs both on lodash in
headless Chrome and compares the `coverage-final.json` files.

`stripTypescript: true` removes the TypeScript types. Without it, the output
keeps the types, and plain Node.js cannot run it. JSX stays JSX either way, so
compile it after this step. The Vitest adapter strips the types for you. The
type declarations of the npm package list all options: `index.d.ts` for
`instrument()`, and `vitest.d.ts` for the Vitest adapter.

### 2. Coverage data

**What it does.** It is the format of the result. For each file it records each
statement, function, and branch, its position, and how many times it ran. This
is the `coverage-final.json` that Vitest's `json` reporter writes.

**Why use it.** Every part reads and writes this format, and it is the same as
Istanbul's. nyc and the other Istanbul tools read the output of this project,
and this project reads their output.

**How.** In JavaScript it is plain JSON: `JSON.parse()` it. In Rust, use the
types of `oxc_coverage_types` (`FileCoverage`, `CoverageMap`). To merge coverage
files, use `mergeCoverageMaps()`, which takes a list of JSON strings.

### 3. Remap

**What it does.** Your tests often run built JavaScript, not your TypeScript
source. The counts then point at lines of the built file. A source map tells
which built line comes from which source line. This part uses the source map
to move each position back to your `.ts` or `.tsx` file.

**Why use it.** You need it when you instrument built output, for example a
bundle, and want the coverage on your source files. Vitest remaps on its own.

**How.** Each file entry of the coverage data can hold its source map in
`inputSourceMap`. `remapCoverageMap()` uses it:

```javascript
import { remapCoverageMap } from 'oxc-coverage-instrument';

const remapped = remapCoverageMap(coverageJson);
```

The file path in the result comes from `sources` in the source map, so set
`sources` (or `sourceRoot`) to the path that you want in the report. A source that
starts with `./` or `../` is relative to the built file. When the
maps are separate files, read them first and pass them to
`remapCoverageMapWithLoader(coverageJson, { [filePath]: mapJson })`. To skip
this step, pass the source map to `instrument()` as `inputSourceMap` and set
`composeInputSourceMap: true`. The coverage data then points at the source from
the start.

### 4. Summary

**What it does.** It counts the covered and total lines, statements, functions,
and branches, and calculates the percentages. It does this per file and for the
whole project.

**Why use it.** Use it for a coverage threshold in CI, a badge, or a comment on
a pull request. It is about as fast as `istanbul-lib-coverage`; the gain is
that the same package also writes the reports. The command line does the same
check with `report --fail-under 80`, which exits with code 2 under the
threshold.

**How.**

```javascript
import { summarizeCoverage } from 'oxc-coverage-instrument';

const { total, files } = summarizeCoverage(coverageJson);
if (total.lines.pct < 80) process.exitCode = 1;
```

### 5. Reports

**What it does.** It writes the coverage in the formats that people and tools
read:

| Format | For |
|:--|:--|
| `text`, `text-summary` | The table in your terminal. |
| `json-summary` | Scripts and badges. |
| `lcov` | Codecov, Coveralls, SonarQube, and editor plugins. Writes `lcov.info`. |
| `cobertura` | GitLab, Azure DevOps, and Jenkins. |
| `html` | People: a page per file that marks the lines that did not run. |

It does not write `clover`, `json`, `teamcity`, `text-lcov`, or `html-spa`.

**Why use it.** One script writes all the formats from one
`coverage-final.json`. The `lcov` and `cobertura` reports are 2.5x to 2.6x
faster than `istanbul-reports`. The `text` reports take about the same time.
The `html` report of the npm package shows the source code without syntax
colors. The command line adds the syntax colors when it writes the pages (see
the [benchmarks](#benchmarks-per-component)).

**How.**

```javascript
import { writeFileSync } from 'node:fs';
import { createReport, writeHtmlReport } from 'oxc-coverage-instrument';

writeFileSync('coverage/lcov.info', createReport(coverageJson, 'lcov', { rootDir: process.cwd() }));
writeHtmlReport(coverageJson, 'coverage/html', { rootDir: process.cwd() });
```

`rootDir` makes the paths in the reports relative to your project. The
[`vitest-ci-reports`](examples/vitest-ci-reports/) example writes `lcov`,
`cobertura`, and `html` after a Vitest run, and fails the run under a
threshold. The WebAssembly build has no `html` report.

Other reporters read the same `coverage-final.json`. For
[monocart-coverage-reports](https://github.com/cenfun/monocart-coverage-reports),
give the parsed file to `add()` and call `generate()`. No adapter is necessary.
The [`monocart`](examples/monocart/) example does this after a Vitest run and on
the real lodash build, and checks that the totals are the same.

### 6. V8 conversion

**What it does.** This is a different way to get coverage. The V8 engine in
Node.js and Chrome can record which byte ranges of a script ran, with no
counters in the code. This part turns that record into the coverage data of
part 2, with statements, functions, and branches from the source code.

**Why use it.** Use it when you collect V8 coverage yourself, for example with
`node:inspector` or with Playwright's `page.coverage`, and want Istanbul data and
reports. In Vitest, use the `oxc-coverage-instrument/vitest-provider/v8` provider.

**How.** Pass the script source and the `functions` array that V8 gives for
that script:

```javascript
import { v8ToIstanbul } from 'oxc-coverage-instrument';

const file = JSON.parse(v8ToIstanbul(source, 'src/app.js', JSON.stringify(script.functions)));
const coverageJson = JSON.stringify({ [file.path]: file });
```

V8 does not record each branch path. When a count is the same as the count of
the code around it, V8 removes that range. A branch path with no range of its
own therefore gets a count from the code around it:

- The implicit `else` of an `if`, and the path of an optional chain (`?.`) that
  stops, get the count of the code where the branch starts, minus the count of
  the other path.
- Each other path gets the count of the code around it.

V8 has no range for a default value, so a default parameter gets the call
count of its function, not the number of calls that used the default. A branch
in a default value can be too high for the same reason. V8 also
has no range for the test and the update of a loop, so a branch there can get a
count from the code around the loop. The right side of `||=`, `&&=` and `??=`
gets 0. When an `istanbul ignore` comment removes the body of an `if`, the
implicit `else` gets 0.

On the lodash 4.17.21 build, this rule gives a branch total within 1% of the
Istanbul instrumentation of the same workload.

### Rust and the command line

Each part is a separate Rust crate, so a Rust tool takes only the parts it
needs:

```toml
[dependencies]
oxc_coverage_instrument = "0.24"
```

```rust
use oxc_coverage_instrument::{instrument, InstrumentOptions};

let source = "function add(a, b) { return a + b; }";
let result = instrument(source, "add.js", &InstrumentOptions::default()).unwrap();

assert_eq!(result.coverage_map.fn_map["0"].name, "add");
println!("{}", result.code);
```

The default build of `oxc_coverage_instrument` is core coverage and the
TypeScript strip pass. See
[Cargo features](crates/oxc_coverage_instrument/README.md#cargo-features). The
Fallow extensions (the function identity overlay and wall-time sampling) are in
[`fallow_coverage_extensions`](crates/fallow_coverage_extensions/README.md),
which is not on crates.io.

The `oxc-coverage-instrument` command instruments files and writes reports. It
is not on crates.io, so install it from Git. It keeps TypeScript types in its
output unless you add `--strip-typescript`. Add `--compat istanbul` for the
strict profile:

```bash
cargo install --git https://github.com/fallow-rs/oxc-coverage oxc_coverage_instrument_cli
oxc-coverage-instrument src/app.js -o dist/app.js --source-map
oxc-coverage-instrument --compat istanbul --strip-typescript src/app.ts -o dist/app.js
oxc-coverage-instrument report --format text coverage-final.json
```

### How this compares with Vitest's Istanbul packages

Vitest maintains forks of the Istanbul packages in
[`vitest-dev/istanbuljs`](https://github.com/vitest-dev/istanbuljs).
`@vitest/istanbul-lib-instrument` keeps the Istanbul API and replaces Babel
with the Oxc parser of `rolldown` and with `magic-string`. The forks of the
other packages are JavaScript ports of the Istanbul packages. This project does
the same steps with Rust code behind a native or WebAssembly binding. It writes
only a part of the report formats, and its Vitest coverage provider still uses
two of the Vitest packages.

The instrumenter is checked against `istanbul-lib-instrument` on a shared
fixture corpus. The Rust tests compare the counts, and a CI check compares the
coverage-map fields under the strict profile. This repository was previously
named `oxc-coverage-instrument`; that name now belongs to the npm package, the
instrumenter crate, and the CLI binary.

## Benchmarks per component

Each part measured on its own, against the package it replaces. Times on the
five pinned library builds of `scripts/real-world-corpus.json`, in one Node.js
process, as the median of 15 runs after 2 warm-up runs, from
`scripts/replacement-benchmarks.mjs`. Measured on 2026-11-19 on a GitHub
Actions `ubuntu-24.04` runner (AMD EPYC 9V74, Linux), Node.js 26.13.1, with the
release build of the native binding. The time is the sum over the five files,
in milliseconds. A ratio above 1 means that `oxc-coverage-instrument` is
faster.

| Stage | Package | Package (ms) | `oxc-coverage-instrument` (ms) | Ratio |
|:--|:--|--:|--:|--:|
| Instrument | `istanbul-lib-instrument` 6.0.3 | 4798 | 156 | 30.8x |
| Instrument | `@vitest/istanbul-lib-instrument` 2.1.0 | 799 | 156 | 5.1x |
| V8 to Istanbul | `ast-v8-to-istanbul` 1.0.8, with `oxc-parser` | 750 | 162 | 4.6x |
| V8 to Istanbul | `v8-to-istanbul` 9.3.0 | 64 | 162 | 0.4x |
| Source-map remap | `istanbul-lib-source-maps` 5.0.6 | 365 | 250 | 1.5x |
| Source-map remap | `@vitest/istanbul-lib-source-maps` 2.1.0 | 364 | 250 | 1.5x |
| Summary | `istanbul-lib-coverage` 3.2.2 | 68 | 75 | 0.9x |
| `text` report | `istanbul-lib-report` 3.0.1 + `istanbul-reports` 3.2.0 | 82 | 71 | 1.2x |
| `text-summary` report | same | 58 | 64 | 0.9x |
| `json-summary` report | same | 57 | 64 | 0.9x |
| `lcov` report | same, as `lcovonly` | 200 | 76 | 2.6x |
| `cobertura` report | same | 257 | 102 | 2.5x |
| `html` report, with syntax colors | same | 249 | 7939 | 0.03x |

How to read the slower rows:

- `v8-to-istanbul` does less work. It gives one statement per source line and
  no branch locations from the AST: 51876 statements and 123 branches for
  three.js, where `oxc-coverage-instrument` and `ast-v8-to-istanbul` give the 20247 statements and
  4018 branches that the instrumenter records.
- The summary and the `text`, `text-summary`, and `json-summary` reports spend
  most of their time in parsing the coverage JSON, on both sides.
- The binding of this run highlighted each source file in Rust for the `html`
  report, as the command line does. The Istanbul `html` report highlights in the
  browser. The npm package writes the report without syntax colors, and this
  table has no time for that.

The Vitest fork took the same time as the Istanbul packages for the summary and
the reports, within about 4%, so the table leaves it out for these rows.

`scripts/benchmark-comparison.sh` compares the instrumenter with
`babel-plugin-istanbul` and `swc-plugin-coverage-instrument`. It runs each tool
and file in its own Node.js process, as the median of 5 runs, and installs the
current release of each tool. Measured on the same runner and day, with
`@babel/core` 7.29.13 and `@swc/core` 1.16.22:

| Package | Package (ms) | `oxc-coverage-instrument` (ms) | Ratio |
|:--|--:|--:|--:|
| `babel-plugin-istanbul` 8.0.0 | 1526 | 148 | 10.3x |
| `swc-plugin-coverage-instrument` 0.0.33 | 2654 | 148 | 17.9x |

`swc-plugin-coverage-instrument` runs as WebAssembly inside SWC's plugin
sandbox, so its time includes that overhead.

These numbers are for the instrumenter alone. The Babel plugin
`oxc-coverage-instrument/babel` does not make a Babel run much faster. Babel
must still parse the instrumented code and print it with its source map, and
that work is most of the time. On the 191 source files of a real Jest project,
with `@babel/preset-env`, the plugin added 308 ms to the Babel run and
`babel-plugin-istanbul` added 470 ms. Without a preset, and on two large files
(1.2 MB and 0.8 MB), the two plugins took the same time within 10%.

<details>
<summary>Per-file times</summary>

Instrument (ms). The last column is the statement, function, and branch count of
Istanbul, of the Vitest fork, and of `oxc-coverage-instrument` in the strict profile. They are equal
for every file.

| File | KB | `istanbul-lib-instrument` | `@vitest/istanbul-lib-instrument` | `oxc-coverage-instrument` | s/f/b |
|:--|--:|--:|--:|--:|:--|
| React 18.2.0 | 107 | 106 | 17 | 3.1 | 1194/176/332 |
| lodash 4.17.21 | 531 | 402 | 74 | 13 | 3714/691/1303 |
| Vue 3.3.4 | 463 | 876 | 141 | 25 | 7799/1157/3117 |
| D3 7.8.5 | 573 | 1344 | 225 | 38 | 11935/2518/2971 |
| three.js 0.155.0 | 1237 | 2070 | 342 | 77 | 20247/2210/4018 |

V8 to Istanbul (ms), on the precise coverage of one run of each build.

| File | V8 functions | `v8-to-istanbul` | `ast-v8-to-istanbul` | `oxc-coverage-instrument` |
|:--|--:|--:|--:|--:|
| React 18.2.0 | 133 | 2.3 | 19 | 2.7 |
| lodash 4.17.21 | 611 | 10 | 84 | 13 |
| Vue 3.3.4 | 755 | 8.9 | 121 | 27 |
| D3 7.8.5 | 1620 | 13 | 197 | 49 |
| three.js 0.155.0 | 1775 | 30 | 329 | 70 |

Source-map remap (ms), on the coverage of a `@babel/core` build of each file,
mapped back to the file. All three give the same entry counts.

| File | `istanbul-lib-source-maps` | `@vitest/istanbul-lib-source-maps` | `oxc-coverage-instrument` |
|:--|--:|--:|--:|
| React 18.2.0 | 9.5 | 8.9 | 5.2 |
| lodash 4.17.21 | 35 | 39 | 24 |
| Vue 3.3.4 | 68 | 68 | 42 |
| D3 7.8.5 | 101 | 98 | 76 |
| three.js 0.155.0 | 151 | 150 | 103 |

</details>

Regenerate these numbers with:

```bash
node scripts/prepare-real-world-corpus.mjs
npm --prefix crates/oxc_coverage_instrument_napi run build
node scripts/replacement-benchmarks.mjs --runs=15
./scripts/benchmark-comparison.sh
```

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) for the pipeline, the crate map, and the
  cross-cutting concerns, including how to run the benchmark comparison.
- [`oxc_coverage_instrument`](crates/oxc_coverage_instrument/README.md) replaces
  `istanbul-lib-instrument`, and documents the deliberate divergences from it.
- [`oxc_coverage_instrument_napi`](crates/oxc_coverage_instrument_napi/README.md)
  is the `oxc-coverage-instrument` npm package, including the runtime matrix.
- [`oxc_coverage_instrument_cli`](crates/oxc_coverage_instrument_cli/README.md)
  is the `oxc-coverage-instrument` binary.
- [`oxc_coverage_transform`](crates/oxc_coverage_transform/README.md) is the
  coverage AST pass alone, for a bundler or a test runner that owns the parser
  and the printer.
- [`oxc_coverage_types`](crates/oxc_coverage_types/README.md) replaces the data
  model and the merge of `istanbul-lib-coverage`.
- [`oxc_coverage_source_maps`](crates/oxc_coverage_source_maps/README.md)
  replaces `istanbul-lib-source-maps`.
- [`oxc_coverage_v8`](crates/oxc_coverage_v8/README.md) replaces
  `ast-v8-to-istanbul` and `v8-to-istanbul`.
- [`oxc_coverage_reports`](crates/oxc_coverage_reports/README.md) replaces
  `istanbul-lib-report` and provides a selected set of
  `istanbul-reports`-compatible formats.
- [`fallow_coverage_extensions`](crates/fallow_coverage_extensions/README.md)
  adds the Fallow extensions to the instrumenter.
- [`examples/`](examples/) has runnable projects for Vitest, monocart, Karma,
  Storybook, Jest and nyc, Node.js with WebAssembly, and Cloudflare Workers.

## Compatibility

- Rust 1.98 or newer, 2024 edition
- Oxc 0.164.x
- Istanbul `coverage-final.json` v3 or newer
- Node.js 18 or newer for the native bindings, through napi-rs. CI tests
  Node.js 22, 24, and 26. The WebAssembly packages need Node.js 20.19, 22.13, or
  23.5 and later.

## Related projects

| Project | AST |
|:--------|:----|
| [`istanbul-lib-instrument`](https://github.com/istanbuljs/istanbuljs) | Babel |
| [`babel-plugin-istanbul`](https://github.com/istanbuljs/babel-plugin-istanbul) | Babel |
| [`swc-plugin-coverage-instrument`](https://github.com/kwonoj/swc-plugin-coverage-instrument) | SWC |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), and [AGENTS.md](AGENTS.md) for the
workspace layout and the check profiles.

## License

MIT
