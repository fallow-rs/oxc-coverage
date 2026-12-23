//! Standalone position-remap predicate for the eager instrument-time drop gate.

use std::{cell::RefCell, collections::BTreeMap};

use oxc_coverage_types::{FileCoverage, Location, Position};
use srcmap_sourcemap::SourceMap;

use crate::{
    apply::{apply_source_map_single_result_with_caches, apply_source_map_to_map_with_caches},
    context::{RemapCaches, RemapContext},
    get_mapping::{get_mapped_location_cached, get_mapped_start, get_mapping_location_cached},
    options::{RangeEnds, RemapOptions},
    sources::{has_resolved_source, parse_source_map, resolve_source_path},
};

/// A prepared, parsed `inputSourceMap` with reusable lookup caches.
///
/// Lets the instrument crate decide, at AST-transform time, whether a coverage
/// point's positions remap through the input source map, then reuse the same
/// parsed map for full coverage remapping and generated-map composition without
/// depending on `srcmap-sourcemap` internals.
pub struct PositionRemapper {
    sm: SourceMap,
    /// Lookup caches shared across every `location_maps` call for this map. The
    /// eager gate queries one node at a time on a hot traversal path, so
    /// without a persistent context the per-`(source, line)` column index would
    /// be rebuilt and discarded on every node. `RefCell` because
    /// `location_maps` takes `&self`: the transform visits with `&self`.
    caches: RefCell<RemapCaches>,
}

impl PositionRemapper {
    /// Parse a source map from JSON.
    ///
    /// Returns `None` when the JSON fails to parse, or when none of its
    /// `sources` entries resolves to a path.
    #[must_use]
    pub fn from_json(input_sm_json: &str) -> Option<Self> {
        let sm = parse_source_map(input_sm_json)?;
        if !has_resolved_source(&sm) {
            return None;
        }
        Some(Self { sm, caches: RefCell::new(RemapCaches::default()) })
    }

    /// Resolve range ends with `range_ends` in every lookup of this remapper.
    #[must_use]
    pub fn with_range_ends(mut self, range_ends: RangeEnds) -> Self {
        let unresolved_ends = self.caches.get_mut().unresolved_ends;
        self.caches = RefCell::new(RemapCaches::new(range_ends, unresolved_ends));
        self
    }

    /// Whether a range end that Istanbul cannot resolve stays unresolved. The
    /// default is `false`: the end gets the nearest valid position.
    ///
    /// - Istanbul has the column `Infinity` for a range that goes to the end of
    ///   its line. The end column gets the [`LINE_END_MARK`].
    /// - Istanbul has the line `null` for an empty range without a next token.
    ///   The end gets the unknown line `0`.
    ///
    /// Use it when the coverage of two source maps is merged with
    /// [`merge_file_coverage`] after the remap, because the merge compares these
    /// ends. Call [`FileCoverage::resolve_ends`] after the merge.
    ///
    /// [`merge_file_coverage`]: oxc_coverage_types::merge_file_coverage
    /// [`LINE_END_MARK`]: oxc_coverage_types::LINE_END_MARK
    #[must_use]
    pub fn with_unresolved_ends(mut self, unresolved_ends: bool) -> Self {
        let range_ends = self.caches.get_mut().range_ends;
        self.caches = RefCell::new(RemapCaches::new(range_ends, unresolved_ends));
        self
    }

    /// Whether an istanbul `Location` survives `getMapping` resolution, that is
    /// whether [`crate::remap_coverage`] with
    /// [`RemapOptions::drop_unmapped`] would keep the entry.
    ///
    /// The eager AST-level drop gate consults this so it agrees with the
    /// deferred prune by construction: both ask `get_mapping_location`, so a
    /// span that resolves for one resolves for the other. The location is not
    /// mutated; the gate needs only the keep/drop decision, and the position
    /// rewrite happens later in the no-drop `remap_coverage` pass.
    ///
    /// The `line == 0` "unknown" sentinel is a keep no-op, matching the direct
    /// lookup the remap path routes it to.
    #[must_use]
    pub fn location_maps(&self, loc: &Location) -> bool {
        if loc.start.line == 0 || loc.end.line == 0 {
            return self.direct_position_maps(&loc.start) && self.direct_position_maps(&loc.end);
        }
        let mut caches = self.caches.borrow_mut();
        let mut ctx = RemapContext::new(&self.sm, &mut caches);
        get_mapping_location_cached(&mut ctx, loc).is_some()
    }

    /// The `getMapping`-resolved source index and original location for `loc`,
    /// or `None` when resolution fails or either endpoint carries the
    /// `line == 0` sentinel, which `getMapping` has no notion of.
    ///
    /// The eager gate keys coverage points on this so that generated spans
    /// collapsing onto one original location share a counter slot, the same
    /// fold the canonicalizing remap applies through `merge_file_coverage`.
    #[must_use]
    pub fn remap_location(&self, loc: &Location) -> Option<(u32, Location)> {
        if loc.start.line == 0 || loc.end.line == 0 {
            return None;
        }
        let mut caches = self.caches.borrow_mut();
        let mut ctx = RemapContext::new(&self.sm, &mut caches);
        get_mapped_location_cached(&mut ctx, loc).map(|mapped| (mapped.source, mapped.location))
    }

    /// The original file and the original line at which `loc` starts, or `None`
    /// when the start or the end of `loc` has no mapping. `generated_path` is
    /// the path of the generated file.
    ///
    /// The start and the end can be in different files. For such a range,
    /// [`Self::remap_location`] gives `None`.
    #[must_use]
    pub fn mapped_start(&self, loc: &Location, generated_path: &str) -> Option<(String, u32)> {
        if loc.start.line == 0 || loc.end.line == 0 {
            return None;
        }
        let mut caches = self.caches.borrow_mut();
        let mut ctx = RemapContext::new(&self.sm, &mut caches);
        let (source, line) = get_mapped_start(&mut ctx, loc)?;
        Some((resolve_source_path(&self.sm, source, generated_path)?, line))
    }

    /// Remap one coverage object through this already parsed source map.
    ///
    /// Lookup caches populated by transform-time keep/drop checks are reused by
    /// the full remap. Multi-source results remain `None`, matching
    /// [`crate::remap_coverage`].
    #[must_use]
    pub fn remap_coverage(&self, coverage: &FileCoverage) -> Option<FileCoverage> {
        let mut caches = self.caches.borrow_mut();
        apply_source_map_single_result_with_caches(
            coverage,
            &self.sm,
            RemapOptions::default(),
            &mut caches,
        )
    }

    /// Remap one coverage object to every original source of this source map,
    /// as [`crate::remap_coverage_to_map`] does.
    #[must_use]
    pub fn remap_coverage_to_map(
        &self,
        coverage: &FileCoverage,
        options: RemapOptions,
    ) -> Option<BTreeMap<String, FileCoverage>> {
        let mut caches = self.caches.borrow_mut();
        apply_source_map_to_map_with_caches(coverage, &self.sm, options, true, &mut caches)
    }

    /// `true` when the istanbul position (1-based `line`, 0-based UTF-16
    /// `column`) has a direct greatest-lower-bound mapping, or is the
    /// `line == 0` sentinel.
    fn direct_position_maps(&self, pos: &Position) -> bool {
        pos.line == 0 || self.sm.original_position_for(pos.line - 1, pos.column).is_some()
    }
}

/// Finalize a generated source map and compose it with an optional prepared
/// input map.
///
/// `prepared_input` takes precedence over `input_source_map_json`. The raw JSON
/// fallback preserves behavior for parseable maps without a resolved source,
/// which [`PositionRemapper::from_json`] intentionally rejects for coverage
/// remapping.
#[must_use]
pub fn finalize_generated_source_map(
    output_json: &str,
    prepared_input: Option<&PositionRemapper>,
    input_source_map_json: Option<&str>,
) -> String {
    let Some(output_sm) = parse_source_map(output_json) else {
        return output_json.to_string();
    };

    let parsed_input = if prepared_input.is_none() {
        input_source_map_json.and_then(parse_source_map)
    } else {
        None
    };
    let input_sm = prepared_input.map(|prepared| &prepared.sm).or(parsed_input.as_ref());
    if let Some(input_sm) = input_sm {
        let composed = srcmap_remapping::remap_ref(&output_sm, |_name: &str| Some(input_sm));
        return composed.to_json();
    }

    output_sm.to_json()
}
