//! The wall-time input: the JSON form of `globalThis.__fallow_wall_time__`.

use std::collections::BTreeMap;

use serde::Deserialize;

/// Number of log2 buckets the instrumenter records per function.
pub(super) const BUCKETS: usize = 16;

/// Wall-time samples of one run, keyed by coverage path.
///
/// Instrumented code writes these samples to `globalThis.__fallow_wall_time__`
/// when `InstrumentOptions::wall_time` is set. Pass the store to
/// [`HtmlOptions::with_wall_time`] together with the coverage map of the same
/// run. The two join on path and `fnMap` id, so pass the coverage map as
/// collected: a map that was remapped or merged earlier can have other ids.
///
/// [`HtmlOptions::with_wall_time`]: super::super::HtmlOptions::with_wall_time
#[derive(Debug, Clone, Default)]
pub struct WallTimeStore {
    pub(super) files: BTreeMap<String, FileWallTime>,
}

impl WallTimeStore {
    /// Parse the output of `JSON.stringify(globalThis.__fallow_wall_time__)`.
    ///
    /// A function entry without a `histogram` is valid: older instrumenter
    /// output does not record one.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if `json` is not a wall-time store.
    ///
    /// # Example
    ///
    /// ```
    /// use oxc_coverage_reports::html::{HtmlOptions, WallTimeStore};
    ///
    /// let store = WallTimeStore::from_json(
    ///     r#"{"a.js":{"sampleEvery":100,"f":{"0":{"samples":1,"totalMs":3,"selfMs":2,"maxTotalMs":3}}}}"#,
    /// )
    /// .unwrap();
    /// let options = HtmlOptions::default().with_wall_time(store);
    /// ```
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json).map(|files| Self { files })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FileWallTime {
    pub(super) sample_every: u32,
    pub(super) f: BTreeMap<String, FunctionWallTime>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FunctionWallTime {
    pub(super) samples: u64,
    pub(super) total_ms: f64,
    pub(super) self_ms: f64,
    pub(super) max_total_ms: f64,
    #[serde(default)]
    histogram: Vec<u64>,
}

impl FunctionWallTime {
    /// The bucket counts, or [`None`] when the entry recorded none. A short
    /// array leaves the remaining buckets at zero and extra buckets are
    /// dropped, the same rule as for branch arms.
    pub(super) fn buckets(&self) -> Option<[u64; BUCKETS]> {
        let mut out = [0; BUCKETS];
        for (slot, count) in out.iter_mut().zip(&self.histogram) {
            *slot = *count;
        }
        out.iter().any(|&count| count > 0).then_some(out)
    }
}
