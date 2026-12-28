//! Hit counts that a host keeps apart from the coverage map, by counter id.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{ClampedU32, FileCoverage, count_or_zero};

/// A hit count as a JavaScript runtime writes it.
///
/// It reads a JSON number with the rules of the counts of [`FileCoverage`].
/// `null` is `0`, and a number outside the range of `u32` becomes the nearest
/// limit.
///
/// ```
/// use oxc_coverage_types::HitCount;
///
/// let counts: Vec<HitCount> = serde_json::from_str("[3, null, 5000000000]").unwrap();
/// assert_eq!(counts, [HitCount(3), HitCount(0), HitCount(u32::MAX)]);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HitCount(pub u32);

impl<'de> Deserialize<'de> for HitCount {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Option::<ClampedU32>::deserialize(deserializer).map(|count| Self(count_or_zero(count)))
    }
}

/// Hit counts by counter id: the index in each slice is the id.
///
/// The ids of a coverage map can have gaps. An id without an entry in the map
/// has the count `0`, or no arm in `branches`.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct HitCounts<'a> {
    /// The counts of `s`.
    pub statements: &'a [u32],
    /// The counts of `f`.
    pub functions: &'a [u32],
    /// The counts of `b`, with one count for each arm.
    pub branches: &'a [Vec<u32>],
}

impl<'a> HitCounts<'a> {
    /// The counts of one file, in the order of the fields.
    #[must_use]
    pub const fn new(
        statements: &'a [u32],
        functions: &'a [u32],
        branches: &'a [Vec<u32>],
    ) -> Self {
        Self { statements, functions, branches }
    }
}

/// Hit counts that do not belong to a coverage map.
///
/// `counter` is the name of the counts in Istanbul JSON: `s`, `f`, `b` or `bT`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HitCountError {
    /// An id of the coverage map is not a decimal number without a sign or a
    /// leading zero, so no index can give its count.
    InvalidId {
        /// The name of the counts.
        counter: &'static str,
        /// The id in the coverage map.
        id: String,
    },
    /// The number of counts is not the number of ids.
    Length {
        /// The name of the counts.
        counter: &'static str,
        /// The highest id of the coverage map plus one, or `0` without an id.
        expected: usize,
        /// The number of counts.
        actual: usize,
    },
    /// An id without an entry in the coverage map has a count.
    UnknownId {
        /// The name of the counts.
        counter: &'static str,
        /// The id of the count.
        id: String,
    },
    /// The number of counts of a branch is not the number of its arms.
    Arms {
        /// The name of the counts.
        counter: &'static str,
        /// The id of the branch.
        id: String,
        /// The number of arms in the coverage map.
        expected: usize,
        /// The number of counts.
        actual: usize,
    },
}

impl std::fmt::Display for HitCountError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidId { counter, id } => {
                write!(f, "the coverage map has the id {id:?} for {counter}, which is not an index")
            }
            Self::Length { counter, expected, actual } => {
                write!(f, "{counter} has {actual} counts, and the coverage map needs {expected}")
            }
            Self::UnknownId { counter, id } => {
                write!(f, "{counter}[{id}] has a count, and the coverage map has no such id")
            }
            Self::Arms { counter, id, expected, actual } => {
                write!(f, "{counter}[{id}] has {actual} counts, and the branch has {expected} arms")
            }
        }
    }
}

impl std::error::Error for HitCountError {}

impl FileCoverage {
    /// Set `s`, `f` and `b` of this map to `hits`.
    ///
    /// The function checks each id and each arm count before it changes a value,
    /// so an error leaves the map as it is. It does not change `b_t`.
    ///
    /// # Errors
    ///
    /// Returns a [`HitCountError`] when `hits` does not have exactly the ids and
    /// the branch arms of this map.
    ///
    /// # Example
    ///
    /// ```
    /// use oxc_coverage_types::{FileCoverage, HitCounts};
    ///
    /// let mut coverage = FileCoverage::from_json(
    ///     r#"{"path":"a.js","statementMap":{},"branchMap":{},"s":{},"f":{"0":0},"b":{},
    ///         "fnMap":{"0":{"name":"f","line":1,"decl":{"start":{"line":1,"column":9},
    ///         "end":{"line":1,"column":10}},"loc":{"start":{"line":1,"column":13},
    ///         "end":{"line":1,"column":15}}}}}"#,
    /// )?;
    ///
    /// coverage.set_hit_counts(&HitCounts::new(&[], &[7], &[]))?;
    /// assert_eq!(coverage.f["0"], 7);
    /// assert!(coverage.set_hit_counts(&HitCounts::new(&[], &[7, 1], &[])).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_hit_counts(&mut self, hits: &HitCounts<'_>) -> Result<(), HitCountError> {
        let s = counts_by_key("s", &self.statement_map, hits.statements, |count| *count == 0)?;
        let f = counts_by_key("f", &self.fn_map, hits.functions, |count| *count == 0)?;
        let b = counts_by_key("b", &self.branch_map, hits.branches, Vec::is_empty)?;
        for (id, arms) in &b {
            let expected = self.branch_map[id].locations.len();
            if arms.len() != expected {
                return Err(HitCountError::Arms {
                    counter: "b",
                    id: id.clone(),
                    expected,
                    actual: arms.len(),
                });
            }
        }
        self.s = s;
        self.f = f;
        self.b = b;
        Ok(())
    }
}

/// The count of each key of `entries`, from the index that the key names.
/// `is_gap` tells whether a count can stand for an id without an entry.
fn counts_by_key<V, T: Clone>(
    counter: &'static str,
    entries: &BTreeMap<String, V>,
    counts: &[T],
    is_gap: impl Fn(&T) -> bool,
) -> Result<BTreeMap<String, T>, HitCountError> {
    let mut ids = Vec::with_capacity(entries.len());
    for key in entries.keys() {
        // `01` and `+1` parse too, and would take the count of the id `1`.
        let id = key
            .parse::<usize>()
            .ok()
            .filter(|id| id.to_string() == *key)
            .ok_or_else(|| HitCountError::InvalidId { counter, id: key.clone() })?;
        ids.push(id);
    }
    let expected = ids.iter().max().map_or(0, |id| id.saturating_add(1));
    if counts.len() != expected {
        return Err(HitCountError::Length { counter, expected, actual: counts.len() });
    }
    let mut is_known = vec![false; counts.len()];
    for id in &ids {
        is_known[*id] = true;
    }
    if let Some(id) = (0..counts.len()).find(|id| !is_known[*id] && !is_gap(&counts[*id])) {
        return Err(HitCountError::UnknownId { counter, id: id.to_string() });
    }
    Ok(entries.keys().zip(ids).map(|(key, id)| (key.clone(), counts[id].clone())).collect())
}
