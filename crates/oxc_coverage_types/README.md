# oxc_coverage_types

Istanbul-compatible coverage data types for the oxc-coverage suite.

## Overview

First-party serde types derived from Istanbul's JSON schema
(`@istanbuljs/schema`). They read and write the `coverage-final.json` format. The
`json` reporters of Jest, Vitest, c8, and nyc write this format, and nyc and
Codecov read it.

This crate is the data-model layer of the suite. The instrumenter, the source-map
remapper, the V8-to-Istanbul converter, and the reporters all share these types
rather than defining their own, so a `FileCoverage` can move between layers with
no conversion step.

## Key Features

- `FileCoverage` with the `statementMap`, `fnMap`, `branchMap`, `s`, `f`, `b`,
  and `bT` fields under their Istanbul names. `bT` and `inputSourceMap` are
  optional. The JSON omits each one that has no value.
- `FnEntry`, `BranchEntry`, `Location`, and `Position` as the shared span
  vocabulary: 1-based line, 0-based UTF-16 column.
- `UnhandledPragma` for coverage pragma comments that were recognized but not
  applied.
- `parse_coverage_map` to read a whole `coverage-final.json` into a map of path
  to `FileCoverage`.
- `merge_coverage_map` to merge the hit counts of two coverage maps with the
  semantics of `istanbul-lib-coverage`, for sharded or repeated runs. Read the
  inputs as `MergeableCoverageMap`, which keeps an unknown column that
  `Position` reads as `0`. The `UnknownColumns` argument says how the inputs
  carry such a column: `Null` for JSON read from a report (the usual case),
  `Infinity` only for maps that mirror `istanbul-lib-coverage` in memory.
- `FileCoverage::set_hit_counts` to set the counts of a map from slices with the
  counter id as the index. It checks each id and each branch arm first.

```rust
use oxc_coverage_types::parse_coverage_map;

let json = std::fs::read_to_string("coverage-final.json").unwrap();
let map = parse_coverage_map(&json).unwrap();

for (path, coverage) in &map {
    println!("{}: {} statements, {} functions, {} branches",
        path, coverage.s.len(), coverage.f.len(), coverage.b.len());
}
```

## Architecture

The types are plain serde structs with no dependency on Oxc, on a source-map
library, or on any encoding assumption. Coordinate conversion happens in the
crates that own an encoding boundary (UTF-8 spans in the instrumenter, UTF-16
offsets in the V8 converter, 0-based positions in the source-map remapper), which
keeps this crate a stable interchange format rather than a leaky one. Entries are
stored in `BTreeMap`s so serialized key order is deterministic across runs.

`FileCoverage` drops each key of a coverage file that it does not know.

Depend on this crate directly when you need to read or write Istanbul coverage
data without instrumenting anything.

## Migration from `0.24`

| `0.24` | Now |
|:-------|:----|
| `FileCoverage::x_fallow_function_map` | Removed, without a replacement. |
| `FunctionIdentity` | Removed, without a replacement. |
| The `x_fallow_functionMap` key of a coverage file | Dropped on read. Removed, without a replacement. |
