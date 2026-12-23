//! Stateful source map store for the remap-during-collection flow.

use std::collections::BTreeMap;

use srcmap_sourcemap::SourceMap;

use crate::sources::parse_source_map;

/// Stateful map store for the Mode B "continuous remap during collection"
/// flow.
///
/// Some runners (Jest with `transform`) instrument files incrementally and want
/// to record each file's source map as it is produced, then rewrite
/// `FileCoverage` objects on the fly rather than once at report time. Pass the
/// store to a remap function as [`SourceMaps::Store`].
///
/// [`SourceMaps::Store`]: crate::SourceMaps::Store
///
/// # Example
///
/// ```
/// use oxc_coverage_source_maps::{RemapOptions, SourceMapStore, SourceMaps, remap_coverage};
/// use oxc_coverage_types::FileCoverage;
///
/// let mut store = SourceMapStore::new();
/// let input_sm = r#"{"version":3,"sources":["src/app.ts"],"mappings":"AAAA","names":[]}"#;
/// store.add_map("intermediate.js", &serde_json::from_str(input_sm).unwrap());
///
/// let fc = FileCoverage::from_json(
///     r#"{"path":"intermediate.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}"#,
/// ).unwrap();
///
/// let remapped = remap_coverage(&fc, SourceMaps::Store(&store), RemapOptions::new())
///     .expect("store has a map for the file");
/// assert_eq!(remapped.path, "src/app.ts");
/// ```
#[derive(Debug, Default, Clone)]
pub struct SourceMapStore {
    /// Parsed maps by file path. `None` marks a registered map that did not
    /// parse.
    pub(super) maps: BTreeMap<String, Option<SourceMap>>,
}

impl SourceMapStore {
    /// Create an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a source map keyed by the file path.
    ///
    /// A later `add_map` with the same key replaces the earlier entry, matching
    /// `istanbul-lib-source-maps`'s `registerMap` semantics.
    pub fn add_map(&mut self, file: impl Into<String>, source_map: &serde_json::Value) {
        let parsed =
            serde_json::to_string(source_map).ok().and_then(|json| parse_source_map(&json));
        self.maps.insert(file.into(), parsed);
    }

    /// Add a source map from its JSON string form.
    ///
    /// Equivalent to [`SourceMapStore::add_map`], but avoids a `Value` parse
    /// plus serialization round-trip when callers already have source map JSON,
    /// as JavaScript bindings and disk loaders commonly do.
    pub fn add_map_json(&mut self, file: impl Into<String>, source_map_json: &str) {
        let parsed = parse_source_map(source_map_json);
        self.maps.insert(file.into(), parsed);
    }

    /// Whether the store has a map registered for `file`.
    #[must_use]
    pub fn contains(&self, file: &str) -> bool {
        self.maps.contains_key(file)
    }

    /// Number of registered maps. Useful for tests and instrumentation.
    #[must_use]
    pub fn len(&self) -> usize {
        self.maps.len()
    }

    /// True when no maps have been registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }
}
