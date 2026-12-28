//! The runtime coverage object of `CoverageMapStorage::External`, and its way
//! back to an Istanbul coverage map.

use std::collections::BTreeMap;

use oxc_coverage_types::{FileCoverage, HitCount, HitCountError, HitCounts};
use serde::Deserialize;

/// The runtime coverage object of [`CoverageMapStorage::External`], from the
/// JSON text of `__coverage__[path]`.
///
/// `null` is the count `0`, and a count above `u32::MAX` becomes `u32::MAX`, as in
/// [`FileCoverage`].
///
/// [`CoverageMapStorage::External`]: crate::CoverageMapStorage::External
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "RuntimeObject")]
#[non_exhaustive]
pub struct ExternalCounters {
    /// The hash of the instrumentation run that added the counters.
    pub hash: String,
    /// The path of the file. A host that knows the file can leave it out.
    pub path: Option<String>,
    /// The statement counts, by statement id.
    pub s: Vec<u32>,
    /// The function counts, by function id.
    pub f: Vec<u32>,
    /// The counts of each branch arm, by branch id.
    pub b: Vec<Vec<u32>>,
    /// The truthy-value counts of each logical branch, with the branch id as
    /// the key.
    pub b_t: BTreeMap<String, Vec<u32>>,
}

#[derive(Deserialize)]
struct RuntimeObject {
    hash: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    s: Vec<HitCount>,
    // The instrumented code always has this field.
    f: Vec<HitCount>,
    #[serde(default)]
    b: Vec<Vec<HitCount>>,
    #[serde(default, rename = "bT")]
    b_t: BTreeMap<String, Vec<HitCount>>,
}

impl From<RuntimeObject> for ExternalCounters {
    fn from(object: RuntimeObject) -> Self {
        let counts =
            |counts: Vec<HitCount>| counts.into_iter().map(|HitCount(count)| count).collect();
        Self {
            hash: object.hash,
            path: object.path,
            s: counts(object.s),
            f: counts(object.f),
            b: object.b.into_iter().map(counts).collect(),
            b_t: object.b_t.into_iter().map(|(id, arms)| (id, counts(arms))).collect(),
        }
    }
}

/// Counters that do not belong to a coverage map.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExternalCountersError {
    /// The counters have the hash of another instrumentation run.
    Hash {
        /// The hash of the coverage map.
        expected: String,
        /// The hash of the counters.
        actual: String,
    },
    /// The counters have the path of another file.
    Path {
        /// The path of the coverage map.
        expected: String,
        /// The path of the counters.
        actual: String,
    },
    /// The counters do not have the ids and the branch arms of the map.
    Counts(HitCountError),
}

impl std::fmt::Display for ExternalCountersError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hash { expected, actual } => write!(
                f,
                "the counters have the hash {actual:?}, and the coverage map has {expected:?}"
            ),
            Self::Path { expected, actual } => write!(
                f,
                "the counters have the path {actual:?}, and the coverage map has {expected:?}"
            ),
            Self::Counts(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ExternalCountersError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Counts(error) => Some(error),
            Self::Hash { .. } | Self::Path { .. } => None,
        }
    }
}

/// Set the counts of `map` to those of `counters`.
///
/// `map` is the coverage map of the instrumentation run that added the counters,
/// and `expected_hash` is its
/// [`coverage_hash`](crate::InstrumentResult::coverage_hash). The function
/// checks everything before it changes a value, so an error leaves `map` as it is.
///
/// The counts replace those of `map`. For two runtime objects of one file, apply
/// each one to its own copy of the map, then merge the copies.
///
/// # Errors
///
/// - [`ExternalCountersError::Hash`] when the hash of `counters` is not
///   `expected_hash`
/// - [`ExternalCountersError::Path`] when `counters` has a path that is not the
///   path of `map`
/// - [`ExternalCountersError::Counts`] when `counters` does not have exactly the
///   ids and the branch arms of `map`
///
/// # Example
///
/// ```
/// use oxc_coverage_instrument::{
///     CoverageMapStorage, ExternalCounters, InstrumentOptions, apply_external_counters, instrument,
/// };
///
/// let options =
///     InstrumentOptions::default().with_coverage_map_storage(CoverageMapStorage::External);
/// let result = instrument("function f() {}", "f.js", &options)?;
/// // The runtime writes this object.
/// let runtime = format!(r#"{{"path":"f.js","f":[4],"hash":"{}"}}"#, result.coverage_hash);
///
/// let counters: ExternalCounters = serde_json::from_str(&runtime)?;
/// let mut map = result.coverage_map;
/// apply_external_counters(&mut map, &result.coverage_hash, &counters)?;
/// assert_eq!(map.f["0"], 4);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn apply_external_counters(
    map: &mut FileCoverage,
    expected_hash: &str,
    counters: &ExternalCounters,
) -> Result<(), ExternalCountersError> {
    if counters.hash != expected_hash {
        return Err(ExternalCountersError::Hash {
            expected: expected_hash.to_string(),
            actual: counters.hash.clone(),
        });
    }
    if let Some(path) = &counters.path
        && *path != map.path
    {
        return Err(ExternalCountersError::Path {
            expected: map.path.clone(),
            actual: path.clone(),
        });
    }
    check_truthy_counts(map, &counters.b_t).map_err(ExternalCountersError::Counts)?;
    map.set_hit_counts(&HitCounts::new(&counters.s, &counters.f, &counters.b))
        .map_err(ExternalCountersError::Counts)?;
    if map.b_t.is_some() {
        map.b_t = Some(counters.b_t.clone());
    }
    Ok(())
}

/// Check that `counts` has exactly the ids and the arms of `bT` of `map`.
fn check_truthy_counts(
    map: &FileCoverage,
    counts: &BTreeMap<String, Vec<u32>>,
) -> Result<(), HitCountError> {
    let empty = BTreeMap::new();
    let expected = map.b_t.as_ref().unwrap_or(&empty);
    for (id, arms) in counts {
        let Some(branch) = map.branch_map.get(id).filter(|_| expected.contains_key(id)) else {
            return Err(HitCountError::UnknownId { counter: "bT", id: id.clone() });
        };
        let expected = branch.locations.len();
        if arms.len() != expected {
            return Err(HitCountError::Arms {
                counter: "bT",
                id: id.clone(),
                expected,
                actual: arms.len(),
            });
        }
    }
    if counts.len() != expected.len() {
        return Err(HitCountError::Length {
            counter: "bT",
            expected: expected.len(),
            actual: counts.len(),
        });
    }
    Ok(())
}
