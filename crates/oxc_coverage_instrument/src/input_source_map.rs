//! The input source map option of [`InstrumentOptions`].
//!
//! [`InstrumentOptions`]: crate::InstrumentOptions

use oxc_coverage_source_maps::RangeEnds;

/// The source map of an earlier transform of the input, for example the map
/// that a compiler writes from TypeScript to JavaScript.
///
/// ```
/// use oxc_coverage_instrument::{InputMapCoverage, InputSourceMap, RangeEnds};
///
/// let input = InputSourceMap::new(r#"{"version":3,"sources":[],"mappings":""}"#)
///     .with_coverage(InputMapCoverage::Compose { range_ends: RangeEnds::NextToken })
///     .with_chain_output(false);
///
/// assert!(!input.chain_output);
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct InputSourceMap {
    /// Source map JSON. The instrumenter ignores text that is not JSON: the
    /// coverage map then has no `inputSourceMap`, and no error is returned.
    pub json: String,
    /// What the coverage map does with the input map. Defaults to
    /// [`InputMapCoverage::Embed`].
    pub coverage: InputMapCoverage,
    /// Whether the output source map chains through the input map, so that it
    /// maps the instrumented code to the original source. Read only when
    /// [`InstrumentOptions::source_map`] is set.
    ///
    /// Set to false when the host chains source maps itself, as Vite and
    /// Rollup do. The output map then maps the instrumented code to `source`.
    /// A host that chains an already composed map applies the input map twice.
    ///
    /// Defaults to `true`.
    ///
    /// [`InstrumentOptions::source_map`]: crate::InstrumentOptions::source_map
    pub chain_output: bool,
    /// Whether [`InputMapCoverage::Compose`] leaves some range ends unresolved in
    /// the coverage map that it returns. The instrumented code and the JSON text
    /// of the map have resolved ends. See
    /// [`PositionRemapper::with_unresolved_ends`](crate::PositionRemapper::with_unresolved_ends).
    ///
    /// Defaults to `false`.
    pub unresolved_ends: bool,
}

/// What the coverage map does with an [`InputSourceMap`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputMapCoverage {
    /// Store the input map on the `FileCoverage` as `inputSourceMap`, for a
    /// later remap. Downstream tools (nyc, istanbul-reports) can then chain
    /// back to the original source.
    #[default]
    Embed,
    /// Remap the coverage map through the input map during instrumentation.
    ///
    /// See [Composing an input source map](crate#composing-an-input-source-map)
    /// for what this changes about the emitted map and counters, and for the
    /// input maps that cannot compose.
    Compose {
        /// How range ends resolve to original positions.
        /// [`RangeEnds::NextToken`] is the rule of `istanbul-lib-source-maps`.
        range_ends: RangeEnds,
    },
}

impl InputSourceMap {
    /// The input map `json`, embedded in the coverage map and chained into the
    /// output source map.
    pub fn new(json: impl Into<String>) -> Self {
        Self {
            json: json.into(),
            coverage: InputMapCoverage::Embed,
            chain_output: true,
            unresolved_ends: false,
        }
    }

    /// Set [`InputSourceMap::coverage`].
    #[must_use]
    pub const fn with_coverage(mut self, coverage: InputMapCoverage) -> Self {
        self.coverage = coverage;
        self
    }

    /// Set [`InputSourceMap::chain_output`].
    #[must_use]
    pub const fn with_chain_output(mut self, chain_output: bool) -> Self {
        self.chain_output = chain_output;
        self
    }

    /// Set [`InputSourceMap::unresolved_ends`].
    #[must_use]
    pub const fn with_unresolved_ends(mut self, unresolved_ends: bool) -> Self {
        self.unresolved_ends = unresolved_ends;
        self
    }
}
