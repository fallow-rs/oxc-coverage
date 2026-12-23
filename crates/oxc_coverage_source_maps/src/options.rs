//! Caller-facing arguments shared by the remap functions.

use std::fmt;

use crate::store::SourceMapStore;

/// Behavior switches of a remap.
///
/// By default a position whose source-map lookup returns `None` keeps its
/// generated coordinates. In a multi-source map an unmapped entry has no safe
/// original owner and is omitted by the map-returning helpers regardless of
/// this setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemapOptions {
    /// When `true`, statement / function / branch entries whose positions
    /// cannot be looked up in the source map are pruned, along with their
    /// matching `s` / `f` / `b` / `bT` hit-count slots.
    ///
    /// Drop semantics mirror `istanbul-lib-source-maps`'s
    /// `transformer.js`:
    /// - **statement**: dropped when either `start` or `end` fails to remap.
    /// - **function**: dropped when any of `decl.start`, `decl.end`,
    ///   `loc.start`, `loc.end` fails to remap. A matching
    ///   `x_fallow_functionMap` overlay entry, if present, drops with it so the
    ///   overlay stays 1:1 with `fnMap`.
    /// - **branch**: per-arm prune when either arm endpoint fails to remap;
    ///   the whole branch is dropped when no arms survive or retained arms
    ///   resolve to different sources. An unmapped umbrella `loc` falls back
    ///   to the first retained arm.
    ///
    /// Defaults to `false`.
    pub drop_unmapped: bool,
}

impl RemapOptions {
    /// The default options: unmapped entries stay.
    #[must_use]
    pub const fn new() -> Self {
        Self { drop_unmapped: false }
    }

    /// Set [`RemapOptions::drop_unmapped`].
    #[must_use]
    pub const fn with_drop_unmapped(mut self, drop_unmapped: bool) -> Self {
        self.drop_unmapped = drop_unmapped;
        self
    }
}

/// Where a remap finds the source map of a file.
///
/// The variants differ in which map wins for a file that has more than one.
///
/// The type is not `Send` and not `Sync`, whichever variant it holds, because
/// [`SourceMaps::Loader`] holds a `dyn Fn` without these bounds. A caller with
/// worker threads builds the value inside each worker.
#[derive(Clone, Copy, Default)]
#[non_exhaustive]
pub enum SourceMaps<'a> {
    /// Only the `inputSourceMap` that the file coverage carries.
    #[default]
    Embedded,
    /// The embedded map first. For a file without one, the loader gets
    /// `FileCoverage.path` and returns source map JSON.
    ///
    /// This is the `sourceStore` flow of `istanbul-lib-source-maps`, which nyc
    /// uses when the map is a file next to the instrumented file. The remap
    /// does not call the loader for a file with an embedded map, also when
    /// that map does not parse.
    Loader(&'a dyn Fn(&str) -> Option<String>),
    /// The store entry for `FileCoverage.path` first, then the embedded map.
    ///
    /// A store entry that did not parse gives no source map. The remap does
    /// not use the embedded map in that case.
    Store(&'a SourceMapStore),
}

impl fmt::Debug for SourceMaps<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Embedded => f.write_str("Embedded"),
            Self::Loader(_) => f.debug_tuple("Loader").finish_non_exhaustive(),
            Self::Store(store) => f.debug_tuple("Store").field(store).finish(),
        }
    }
}

/// How the end of a generated range resolves to an original position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangeEnds {
    /// The rule of `istanbul-lib-source-maps` 5: the range ends where the next
    /// mapped token starts, or at the end of the line. The end can include the
    /// space after the range.
    #[default]
    NextToken,
    /// The rule of `@vitest/istanbul-lib-source-maps` 2. When the generated
    /// and the original text have the same length around the end, the exact
    /// column is used. When the generated line of the end has no usable mapping,
    /// the end resolves to the last mapping of an earlier line, so the entry
    /// stays.
    Exact,
    /// The rule of `ast-v8-to-istanbul` 1. It is [`RangeEnds::Exact`] with these
    /// differences:
    ///
    /// - An end without a mapping resolves only to a mapping on a generated line
    ///   of the range. Without one, the range has no original position.
    /// - A branch whose own range has no original position is dropped. It does
    ///   not get the range of its first arm.
    /// - A range that maps to one original position stays an empty range.
    ExactInRange,
}
