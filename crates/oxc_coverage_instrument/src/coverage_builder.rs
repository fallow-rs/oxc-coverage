//! Crate-internal builder that converts the AST-traversal counter Vecs into
//! the Istanbul-shaped `FileCoverage`.
//!
//! Lives on the instrument side (not in `oxc_coverage_types`) because the
//! input shape (sequential `Vec<Location>` etc. keyed by counter id) is an
//! implementation detail of the transform pass, not part of the public data
//! model.

use std::collections::BTreeMap;

use oxc_coverage_types::{BranchEntry, FileCoverage, FnEntry, Location};

/// Inputs to [`build_file_coverage`], grouped so callers thread one value
/// instead of five.
pub struct CoverageMaps {
    /// File path stored on the resulting `FileCoverage`.
    pub path: String,
    /// Statement spans collected during traversal, indexed by counter id.
    pub statement_locs: Vec<Location>,
    /// Function metadata (name, decl span, body span) indexed by counter id.
    pub fn_entries: Vec<FnEntry>,
    /// Branch metadata indexed by counter id; entries with empty `locations`
    /// are dropped during map construction.
    pub branch_entries: Vec<BranchEntry>,
    /// Counter ids of branches that should also be tracked in the truthy
    /// (`bT`) map; only populated when `report_logic` is on.
    pub logical_branch_ids: Vec<usize>,
}

/// Convert sequential id-indexed Vecs collected during AST traversal into the
/// Istanbul-shaped `FileCoverage`. The Vecs are converted once into the
/// `BTreeMap<String, _>` here so the hot traversal path avoids per-add String
/// allocations and tree rebalancing.
pub fn build_file_coverage(maps: CoverageMaps) -> FileCoverage {
    let CoverageMaps { path, statement_locs, fn_entries, branch_entries, logical_branch_ids } =
        maps;
    let statement_map: BTreeMap<String, Location> = keyed_by_id(statement_locs).collect();
    let fn_map: BTreeMap<String, FnEntry> = keyed_by_id(fn_entries).collect();
    // Drop branches that never got any path locations (e.g. both `if` arms
    // suppressed by pragmas). Original ids are preserved so generated
    // counter ids still line up with the public maps.
    let branch_map: BTreeMap<String, BranchEntry> =
        keyed_by_id(branch_entries).filter(|(_, entry)| !entry.locations.is_empty()).collect();

    let s = statement_map.keys().map(|k| (k.clone(), 0)).collect();
    let f = fn_map.keys().map(|k| (k.clone(), 0)).collect();
    let b =
        branch_map.iter().map(|(k, entry)| (k.clone(), vec![0; entry.locations.len()])).collect();
    let b_t = build_truthy_hit_map(&branch_map, &logical_branch_ids);

    FileCoverage {
        path,
        statement_map,
        fn_map,
        branch_map,
        s,
        f,
        b,
        b_t,
        input_source_map: None,
        x_fallow_function_map: None,
    }
}

/// The ids below `count` in the order of their decimal strings:
/// `0, 1, 10, 100, 11, ..., 2, 20, ...`.
fn ids_in_key_order(count: usize) -> impl Iterator<Item = usize> {
    let last = count.saturating_sub(1);
    let mut next = 1_usize;
    (0..count).map(move |position| {
        if position == 0 {
            return 0;
        }
        let id = next;
        if next.saturating_mul(10) <= last {
            next = next.saturating_mul(10);
        } else {
            if next >= last {
                next /= 10;
            }
            next = next.saturating_add(1);
            while next.is_multiple_of(10) {
                next /= 10;
            }
        }
        id
    })
}

/// Pair each entry with its index as a decimal string, in the order of the
/// strings.
///
/// A `BTreeMap` sorts the entries that it collects. The index order is not the
/// string order (`10` sorts before `9`), so entries in index order cost a
/// merge sort with string comparisons. Entries in string order cost one
/// comparison each.
fn keyed_by_id<T>(entries: Vec<T>) -> impl Iterator<Item = (String, T)> {
    let mut slots: Vec<Option<T>> = entries.into_iter().map(Some).collect();
    ids_in_key_order(slots.len()).filter_map(move |id| Some((id.to_string(), slots[id].take()?)))
}

/// Build the optional truthy (`bT`) hit map: one zeroed hit Vec per logical
/// branch id, sized to that branch's surviving arm count. Returns `None` when
/// no logical branches were tracked (the common case, `report_logic` off) so
/// the field is omitted from the serialized map.
fn build_truthy_hit_map(
    branch_map: &BTreeMap<String, BranchEntry>,
    logical_branch_ids: &[usize],
) -> Option<BTreeMap<String, Vec<u32>>> {
    if logical_branch_ids.is_empty() {
        return None;
    }
    Some(
        logical_branch_ids
            .iter()
            .filter_map(|&id| {
                let key = id.to_string();
                let len = branch_map.get(&key)?.locations.len();
                Some((key, vec![0; len]))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::ids_in_key_order;

    #[test]
    fn ids_in_key_order_match_the_order_of_the_decimal_strings() {
        for count in (0..=1234).chain([9_999, 10_000, 10_001]) {
            let mut expected: Vec<String> = (0..count).map(|id: usize| id.to_string()).collect();
            expected.sort();
            let actual: Vec<String> = ids_in_key_order(count).map(|id| id.to_string()).collect();
            assert_eq!(actual, expected, "count {count}");
        }
    }
}
