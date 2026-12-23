# oxc-coverage-instrument CLI

The `oxc-coverage-instrument` binary: instrument a file, or render a coverage
report.

> **Unofficial.** Independent community project built on Oxc crates. Not part
> of, affiliated with, or endorsed by the Oxc project.

## Overview

The CLI is a thin front end over the suite. It instruments a single file and
writes the result to stdout or to disk, and it renders a `coverage-final.json`
into any of the shipped report formats.

```bash
cargo install --git https://github.com/fallow-rs/oxc-coverage oxc_coverage_instrument_cli
```

## Key Features

Instrumentation, either bare or through the explicit `instrument` subcommand:

```bash
oxc-coverage-instrument src/app.js                          # instrumented code to stdout
oxc-coverage-instrument src/app.js -o dist/app.js           # and <output>.map.json beside it
oxc-coverage-instrument src/app.js --coverage-map           # coverage map only
oxc-coverage-instrument src/app.js -o dist/app.js --source-map
oxc-coverage-instrument src/app.js --compat istanbul        # same coverage data as istanbul-lib-instrument
oxc-coverage-instrument src/app.ts --strip-typescript       # no TypeScript syntax in the output
```

Options go before the file, after it, or both. `--` ends the options, so a file
whose name starts with `-` is usable:

```bash
oxc-coverage-instrument --coverage-map src/app.js
oxc-coverage-instrument --coverage-map -- -app.js
```

`--source-map` writes `<output>.map`. Without `-o`, it prints the source map to
stderr. A file with an ignore-file comment gets no source map.

`--coverage-map` writes JSON to stdout and cannot be combined with `-o` or
`--source-map`.

`--compat istanbul` selects the
[strict Istanbul profile](../oxc_coverage_instrument/README.md#strict-istanbul-compatibility-profile).
Without `--compat`, the default profile records more branches and function names.

`--strip-typescript` removes types, interfaces, and other TypeScript syntax.
Without it, the output of a TypeScript file is TypeScript. The flag can change
the coverage map:

- Interfaces, type aliases, and type annotations have no coverage entries, with
  or without the flag.
- The span of an entry can become shorter where the flag removes syntax inside
  an expression: `as`, `satisfies`, or a non-null `!`. For example, the statement
  span of `const x = 1 as number` covers `1 as number` without the flag and `1`
  with it.
- An `enum`, or a `namespace` with runtime code, becomes JavaScript code that has
  its own entries.

`--wall-time` and `--wall-time-sample-rate <r>` add per-function wall-time
sampling to the output. This is a Fallow extension from
[`fallow_coverage_extensions`](../fallow_coverage_extensions/README.md). A
sampled call of a non-async function that returns a plain `Promise`
[can return a new promise](../fallow_coverage_extensions/README.md#non-async-functions-that-return-a-promise).

Reporting, through the `report` subcommand:

```bash
oxc-coverage-instrument report --format text         coverage-final.json
oxc-coverage-instrument report --format text-summary coverage-final.json
oxc-coverage-instrument report --format json-summary coverage-final.json -o coverage-summary.json
oxc-coverage-instrument report --format lcov         --root . coverage-final.json -o lcov.info
oxc-coverage-instrument report --format cobertura    --root . coverage-final.json -o cobertura.xml
oxc-coverage-instrument report --format html         --root . coverage-final.json --output-dir coverage/

# Render, then exit 2 if aggregate line coverage falls below the floor
oxc-coverage-instrument report --format text-summary coverage-final.json --fail-under 80
```

Exit codes are part of the CLI contract:

| Code | Meaning |
| ---: | :--- |
| 0 | Success |
| 1 | Usage, parsing, I/O, or rendering failure |
| 2 | Aggregate line coverage is below `--fail-under` |
| 3 | The coverage map is valid but contains no files, or `--fail-under` applies to an HTML report without files |

`lcov` and `cobertura` use `--root` to relativize source paths, defaulting to the
working directory. Repo-relative paths are required by self-hosted Codecov, the
GitLab merge-request widget, Jenkins, and Azure DevOps.

`html` writes a self-contained directory tree to `--output-dir`, defaulting to
`coverage/`. Detail pages show the original source with per-line hit, miss, and
partial-branch colouring, reading source from disk via `--root`. Files carrying
an `inputSourceMap` are remapped through `oxc_coverage_source_maps`, so
TypeScript and JSX projects show original source rather than instrumented
JavaScript.

The other formats (`text`, `text-summary`, `json-summary`, `lcov`, and
`cobertura`) do not remap. When the coverage map carries an `inputSourceMap`,
they show the paths, positions, and totals of the generated code. To get original
positions there, remap the coverage map first, for example with
`remapCoverageMap` of the npm package.

`--fail-under` compares the aggregate line percentage that the selected report
shows. For a coverage map with an `inputSourceMap`, that is the percentage of the
original source for `html`, and of the generated code for the other formats. The
result can therefore depend on the format.

`--wall-time-file` adds per-function wall time to the `html` report. The file is
the JSON form of `globalThis.__fallow_wall_time__`, which code instrumented with
`--wall-time` fills. Save it in the same run as the coverage file:

```bash
oxc-coverage-instrument report --format html coverage-final.json --wall-time-file wall-time.json
```

Run `oxc-coverage-instrument --help` for the full flag list.

## Architecture

The binary owns argument parsing, file IO, and the process exit code, and nothing
else. It instruments through `fallow_coverage_extensions`, which adds wall-time
sampling to `oxc_coverage_instrument`. `oxc_coverage_reports` summarizes and
renders. Its `Format` enum renders each format that writes one stream. When the
reporters crate gets a new stream format, the CLI gets a new `--format` value and
no new rendering code. `html` writes a directory tree through `html::write`.

This crate is workspace-local and not published to crates.io; install it from git
or build it from a checkout.
