//! Remap coverage data through embedded `inputSourceMap` to original sources.
//!
//! Istanbul's coverage data carries an `inputSourceMap` on each `FileCoverage`
//! when the instrumented input was already a transform output (e.g. TypeScript
//! emitted via `tsc` and then instrumented). Downstream coverage reporters
//! (nyc, `@vitest/coverage-istanbul`, monocart) call into
//! `istanbul-lib-source-maps` to walk that source map and rewrite every
//! coverage position back to the original source. This crate covers both
//! upstream usage modes:
//!
//! - **Mode A (remap at report time)**: walk the finished coverage once,
//!   through the embedded `inputSourceMap` or a loader that reads the map JSON
//!   from disk. The loader matches the `sourceStore` behavior of
//!   `istanbul-lib-source-maps` that nyc uses.
//! - **Mode B (continuous remap during collection)**: record each map in a
//!   [`SourceMapStore`] and rewrite `FileCoverage` objects as they arrive. Some
//!   runners (Jest with `transform`) consult the store as files are
//!   instrumented rather than once at report time.
//!
//! Three functions cover both modes. The function selects the shape of the
//! result:
//!
//! | Function | Input | Result |
//! |:---------|:------|:-------|
//! | [`remap_coverage`] | one file | one original file, or `None` |
//! | [`remap_coverage_to_map`] | one file | each original file with surviving coverage, or `None` |
//! | [`remap_coverage_map`] | a `coverage-final.json` shaped map | a map keyed by original path |
//!
//! Each function takes a [`SourceMaps`] value, which selects where the remap
//! finds the source map of a file:
//!
//! | Variant | First | For a file without that map |
//! |:--------|:------|:----------------------------|
//! | [`SourceMaps::Embedded`] | the embedded `inputSourceMap` | no source map |
//! | [`SourceMaps::Loader`] | the embedded `inputSourceMap` | the JSON that the loader returns |
//! | [`SourceMaps::Store`] | the [`SourceMapStore`] entry | the embedded `inputSourceMap` |
//!
//! Each function also takes [`RemapOptions`], which controls entries that the
//! source map cannot resolve.
//!
//! Position semantics: Istanbul's `Position` is 1-based line + 0-based UTF-16
//! column. `srcmap-sourcemap`'s `original_position_for` is 0-based for both.
//! Conversion happens at the lookup boundary.
//!
//! Surviving positions resolve through istanbul's `getMapping` range
//! semantics: starts resolve with greatest-lower-bound, ends resolve to the
//! next original segment or the end of the original line, as in
//! `istanbul-lib-source-maps`'s `createSourceMapStore().transformCoverage`. A
//! test of the npm package compares the spans of both for single-source maps.
//!
//! ## Files
//!
//! * `remap.rs`:             Public entry points and the source map lookup.
//! * `store.rs`:             [`SourceMapStore`], the Mode B container.
//! * `options.rs`:           [`RemapOptions`], [`SourceMaps`] and [`RangeEnds`].
//! * `position_remapper.rs`: [`PositionRemapper`], prepared-map reuse and the instrument-time gate.
//! * `apply.rs`:             Rewriting one `FileCoverage` through a parsed source map.
//! * `merge.rs`:             Merging entries that land on the same original path.
//! * `get_mapping.rs`:       Istanbul `getMapping` position resolution.
//! * `sources.rs`:           `sources` / `sourceRoot` to coverage path resolution.
//! * `context.rs`:           Lookup context and caches.

mod apply;
mod context;
mod get_mapping;
mod merge;
mod options;
mod position_remapper;
mod remap;
mod sources;
mod store;

pub use crate::{
    merge::insert_or_merge_coverage,
    options::{RangeEnds, RemapOptions, SourceMaps},
    position_remapper::{PositionRemapper, finalize_generated_source_map},
    remap::{remap_coverage, remap_coverage_map, remap_coverage_to_map},
    store::SourceMapStore,
};
