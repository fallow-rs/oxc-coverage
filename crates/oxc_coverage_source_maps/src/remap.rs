//! Entry points that remap a `FileCoverage`, or a whole coverage map, through
//! an input source map.

use std::{borrow::Cow, collections::BTreeMap};

use oxc_coverage_types::FileCoverage;
use srcmap_sourcemap::SourceMap;

use crate::{
    apply::{apply_source_map_single_result, apply_source_map_to_map},
    merge::fold_remap_result,
    options::{RemapOptions, SourceMaps},
    sources::parse_source_map,
};

/// Remap a single `FileCoverage` to its original source.
///
/// Returns `None` when `source_maps` has no map for the file, when that map
/// fails to parse, when it declares no usable source, or when mappings resolve
/// to several original files. Callers that need a complete multi-source result
/// must use [`remap_coverage_to_map`].
///
/// When the input map declares a `sourceRoot`, the sole resolved output path
/// joins that root using `istanbul-lib-source-maps` semantics. A source that
/// starts with `./` or `../` resolves against the directory of
/// `FileCoverage.path`, or against an absolute `sourceRoot`. Any other source stays
/// as the map gives it.
///
/// The returned coverage always satisfies the Istanbul merge invariant
/// `keys(s) ⊆ keys(statementMap)` (and `f`/`fnMap`, `b`/`bT`/`branchMap`):
/// orphan counter slots that would crash `istanbul-lib-coverage`'s merge are
/// dropped via [`FileCoverage::prune_orphan_counters`]. On `None` the caller
/// keeps the original `FileCoverage`, and this function does not prune it.
///
/// # Example
///
/// ```
/// use oxc_coverage_source_maps::{RemapOptions, SourceMaps, remap_coverage};
/// use oxc_coverage_types::FileCoverage;
///
/// let coverage = FileCoverage::from_json(
///     r#"{"path":"dist/app.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}"#,
/// ).unwrap();
/// let load = |path: &str| {
///     (path == "dist/app.js").then(|| {
///         r#"{"version":3,"sources":["src/app.ts"],"mappings":"AAAA","names":[]}"#.to_string()
///     })
/// };
///
/// let remapped = remap_coverage(&coverage, SourceMaps::Loader(&load), RemapOptions::new())
///     .expect("the loader has a map for the file");
/// assert_eq!(remapped.path, "src/app.ts");
/// ```
#[must_use]
pub fn remap_coverage(
    coverage: &FileCoverage,
    source_maps: SourceMaps<'_>,
    options: RemapOptions,
) -> Option<FileCoverage> {
    let sm = find_source_map(coverage, source_maps)?;
    apply_source_map_single_result(coverage, &sm, options)
}

/// Remap one `FileCoverage` into the original sources of its source map.
///
/// The result holds only the sources with surviving coverage. When no coverage
/// survives, the result is `Some` of an empty map. The result is `None` only
/// when no usable source map is available.
///
/// Unlike [`remap_coverage`], this API can represent a true multi-source
/// result. Each returned file has contiguous metadata ids, aligned counters,
/// and no `inputSourceMap`.
#[must_use]
pub fn remap_coverage_to_map(
    coverage: &FileCoverage,
    source_maps: SourceMaps<'_>,
    options: RemapOptions,
) -> Option<BTreeMap<String, FileCoverage>> {
    let sm = find_source_map(coverage, source_maps)?;
    apply_source_map_to_map(coverage, &sm, options)
}

/// Remap every `FileCoverage` in a coverage map.
///
/// An entry without a usable source map stays under its original key. Its
/// `FileCoverage.path` becomes that key, and its orphan counters and its function
/// identities without a function are removed. Every other entry is rewritten and
/// re-keyed by its resolved original source paths. Such an entry has no output
/// when none of its coverage survives. The lookup in `source_maps` uses
/// `FileCoverage.path`, not the key of the coverage map.
///
/// Entries that fan into the same original path merge by remapped location.
/// Equivalent hit counts use saturating `u32` addition, matching the counter
/// representation without allowing debug and release overflow to diverge.
#[must_use]
pub fn remap_coverage_map(
    coverage_map: &BTreeMap<String, FileCoverage>,
    source_maps: SourceMaps<'_>,
    options: RemapOptions,
) -> BTreeMap<String, FileCoverage> {
    let mut out = BTreeMap::new();
    for (path, fc) in coverage_map {
        let remapped = remap_coverage_to_map(fc, source_maps, options);
        fold_remap_result(&mut out, path, fc, remapped);
    }
    out
}

/// The source map of `coverage`, in the precedence order that
/// [`SourceMaps`] documents.
fn find_source_map<'a>(
    coverage: &FileCoverage,
    source_maps: SourceMaps<'a>,
) -> Option<Cow<'a, SourceMap>> {
    if let SourceMaps::Store(store) = source_maps
        && let Some(entry) = store.maps.get(&coverage.path)
    {
        return entry.as_ref().map(Cow::Borrowed);
    }
    let json = match (&coverage.input_source_map, source_maps) {
        (Some(embedded), _) => serde_json::to_string(embedded).ok()?,
        (None, SourceMaps::Loader(loader)) => loader(&coverage.path)?,
        (None, SourceMaps::Embedded | SourceMaps::Store(_)) => return None,
    };
    parse_source_map(&json).map(Cow::Owned)
}
