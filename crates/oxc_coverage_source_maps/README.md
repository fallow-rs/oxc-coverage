# oxc_coverage_source_maps

Istanbul-compatible source-map remapping for `FileCoverage`, a Rust port of
`istanbul-lib-source-maps`.

## Overview

Istanbul coverage data carries an `inputSourceMap` on each `FileCoverage` when
the instrumented input was itself a transform output, such as TypeScript emitted
by `tsc` and then instrumented. Downstream reporters (nyc,
`@vitest/coverage-istanbul`, monocart) walk that map and rewrite every coverage
position back to the original source. This crate covers both upstream usage
modes: a remap at report time, and a remap during collection.

Three functions cover both modes. The function selects the shape of the result:

| Function | Input | Result |
|:---------|:------|:-------|
| `remap_coverage` | one `FileCoverage` | one original file, or `None` |
| `remap_coverage_to_map` | one `FileCoverage` | each original file with surviving coverage, or `None` |
| `remap_coverage_map` | a `coverage-final.json` shaped map | a map keyed by original path |

Each function takes a `SourceMaps` value, which selects where the remap finds
the source map of a file:

| Variant | First | For a file without that map |
|:--------|:------|:----------------------------|
| `SourceMaps::Embedded` | the embedded `inputSourceMap` | no source map |
| `SourceMaps::Loader(&load)` | the embedded `inputSourceMap` | the JSON that the loader returns |
| `SourceMaps::Store(&store)` | the `SourceMapStore` entry | the embedded `inputSourceMap` |

A store entry that did not parse gives no source map. The remap does not use the
embedded map in that case.

`SourceMaps` is not `Send` and not `Sync`, whichever variant it holds. A caller
with worker threads builds the value inside each worker.

`remap_coverage_to_map` returns `None` only when there is no usable source map.
When no coverage survives, it returns an empty map. `remap_coverage_map` then has
no entry for that file.

`remap_coverage_map` keeps an entry without a usable source map under its key. It
sets `FileCoverage.path` to that key, and removes orphan counters.

The path of an original file comes from `sources`, joined to `sourceRoot`. A path
that starts with `./` or `../` resolves against the directory of the generated
file, so `../src/index.ts` of two packages gives two files. With an absolute
`sourceRoot`, it resolves against that root. Any other path stays as the source
map gives it.

Mode A, remap at report time: use `SourceMaps::Embedded`. When the map sits next
to the instrumented file on disk rather than embedded, use `SourceMaps::Loader`.
It matches the `sourceStore` semantics `istanbul-lib-source-maps` exposes to nyc:

```rust
use oxc_coverage_source_maps::{RemapOptions, SourceMaps, remap_coverage};

let load = |path: &str| std::fs::read_to_string(format!("{path}.map")).ok();
let remapped = remap_coverage(&fc, SourceMaps::Loader(&load), RemapOptions::new());
```

Mode B, remap during collection: record each map in a `SourceMapStore` and pass
the store to a remap function as coverage arrives. Runners that hand maps in
incrementally (Jest with `transform`, plugins with their own transform pipeline)
consult the store as files are instrumented rather than once at report time:

```rust
use oxc_coverage_source_maps::{RemapOptions, SourceMapStore, SourceMaps, remap_coverage};

let mut store = SourceMapStore::new();
store.add_map_json("dist/app.js", &source_map_json);
let remapped = remap_coverage(&fc, SourceMaps::Store(&store), RemapOptions::new());
```

## Key Features

- One-to-many remapping. `remap_coverage` returns `Some` only when the mapped
  locations all belong to one original file. Use `remap_coverage_to_map` when one
  generated bundle carries mappings for several sources. `remap_coverage_map`
  takes that path for every entry, so each original source receives its own
  `FileCoverage`.
- Merging rather than replacement. When several generated chunks map to the same
  original path, statements merge by location, functions by declaration location,
  and branches by ordered arm locations, matching `istanbul-lib-source-maps`. The
  first function or branch supplies metadata such as name, body, type, and
  umbrella location. Matching `s`, `f`, `b`, and `bT` counts use saturating `u32`
  addition.
- Istanbul `getMapping` range semantics. Starts resolve by greatest lower bound,
  ends resolve to the next original segment or to the end of the original line.
  A test of the npm package compares the statement, function, and branch spans
  with `createSourceMapStore().transformCoverage` for single-source maps. An
  exclusive end that lands between source-map segments therefore widens to the
  full token instead of truncating backwards, and a sub-segment span such as a
  one-character arrow declaration widens to its enclosing span. Line numbers and
  coverage percentages are unaffected, but `istanbul-lib-coverage`'s `keyFromLoc`
  includes columns, so flush coverage caches written before 0.4.0 before merging
  them with newer runs.
- Optional pruning of unmappable entries, via `RemapOptions`.

### Dropping unmapped entries

A position whose lookup returns `None` keeps its generated coordinates for an
unambiguous single-source map. In a multi-source map it has no safe original
owner and is omitted. Set `drop_unmapped` to drop statement, function, and branch
entries that fail to remap along with their `s`, `f`, `b`, and `bT` slots:

```rust
use oxc_coverage_source_maps::{RemapOptions, SourceMaps, remap_coverage_map};

let options = RemapOptions::new().with_drop_unmapped(true);
let remapped = remap_coverage_map(&coverage_map, SourceMaps::Embedded, options);
```

Drop semantics follow `istanbul-lib-source-maps`'s `transformer.js`: a statement
drops when its start or end fails, a function drops when any of `decl` or `loc`
start or end fails, and branch arms drop per arm. The whole branch drops when no
arm survives, or when the retained mapped arms disagree on their source. Branch
ownership comes from the arms, so an unmapped umbrella falls back to the first
retained arm, and a mapped umbrella stays branch metadata even when it resolves
elsewhere. This is what you want when instrumenting compiler-emitted boilerplate
that has no original-source mapping, such as the `?vue&type=script` chunk
`@vitejs/plugin-vue` produces, where the alternative is reporters rendering
chunk-line positions against `.vue` paths.

### Exact range ends

By default a range ends where the next mapped token starts, as in
`istanbul-lib-source-maps` 5, so an end can include the space after the range.
`@vitest/istanbul-lib-source-maps` 2 keeps the exact column where the source map
gives it. Set `RangeEnds::Exact` on a `PositionRemapper` for that rule:

```rust
use oxc_coverage_source_maps::{PositionRemapper, RangeEnds, RemapOptions};

let remapper = PositionRemapper::from_json(&source_map)?.with_range_ends(RangeEnds::Exact);
let options = RemapOptions::new().with_drop_unmapped(true);
let files = remapper.remap_coverage_to_map(&coverage, options);
```

With `RangeEnds::Exact`, an end without a usable mapping on its generated line
resolves to the last mapping of an earlier line, also when that line is before
the range. `RangeEnds::ExactInRange` is the rule of `ast-v8-to-istanbul` 1: it
uses only the generated lines of the range, and a range without a mapped end has
no original position. It also drops a branch whose own range has no original
position.

### Unresolved range ends

Istanbul has no position for some range ends. A range without a next token on its
line ends at the column `Infinity`. An empty range without a next token has an end
line of `null`. By default, a remap gives these ends the nearest valid position.

A merge of two remapped files compares the ends to find the range around an
entry, so it needs the difference. Set `with_unresolved_ends(true)` on the
`PositionRemapper`. Merge the files with `merge_file_coverage` of
`oxc_coverage_types`, then call `FileCoverage::resolve_ends`.

## Migration from `0.24`

| `0.24` | Now |
|:-------|:----|
| Remap and merge of `FileCoverage::x_fallow_function_map` | Removed, without a replacement. |

## Migration from `0.9`

In this table, `*` is `coverage`, `coverage_to_map` or `coverage_map`. The new
function has the same suffix as the old one.

| `0.9` | Now |
|:------|:----|
| `remap_*(c)` | `remap_*(c, SourceMaps::Embedded, RemapOptions::new())` |
| `remap_*_with_options(c, options)` | `remap_*(c, SourceMaps::Embedded, options)` |
| `remap_*_with_loader(c, load)` | `remap_*(c, SourceMaps::Loader(&load), RemapOptions::new())` |
| `remap_*_with_loader_and_options(c, load, options)` | `remap_*(c, SourceMaps::Loader(&load), options)` |
| `store.transform_*(c)` | `remap_*(c, SourceMaps::Store(&store), RemapOptions::new())` |
| `store.transform_*_with_options(c, options)` | `remap_*(c, SourceMaps::Store(&store), options)` |
| `RemapOptions { drop_unmapped: true }` | `RemapOptions::new().with_drop_unmapped(true)` |
| `finalize_generated_source_map(json, None, prepared, input)` | `finalize_generated_source_map(json, prepared, input)` |
| `GeneratedLineShift` | none: shift the mappings before the call |

## Architecture

`PositionRemapper` wraps a parsed source map and answers the one question the
eager instrument-time path needs: whether a whole `Location` resolves to the
original source, so a keep-or-drop decision made before remapping matches the one
the deferred path would make. Istanbul's `Position` is a
1-based line plus a 0-based UTF-16 column, while `srcmap-sourcemap`'s
`original_position_for` is 0-based on both axes, so conversion happens at the
lookup boundary rather than in the shared types. The remap functions are thin
layers over that: they walk each `Location` in a `FileCoverage`, resolve start and
end independently, and rebuild the entry maps and hit-count maps under the
resolved source path.

`oxc_coverage_instrument` re-exports this crate's surface, so depend on it
directly only when you remap coverage without instrumenting it.
