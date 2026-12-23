//! Crate-internal builder of the Istanbul-shaped `FileCoverage`.
//!
//! Lives on the instrument side (not in `oxc_coverage_types`) because the
//! sequential counter ids are an implementation detail of the transform pass,
//! not part of the public data model.

use std::collections::BTreeMap;

use oxc_coverage_types::{BranchEntry, FileCoverage, FnEntry, Location};

/// Build the Istanbul-shaped `FileCoverage` from its three location maps, with
/// every hit count zero.
///
/// `logical_branch_ids` are the branches that also count truthy values (`bT`).
/// It is empty unless `report_logic` is on.
pub fn build_file_coverage(
    path: String,
    statement_map: BTreeMap<String, Location>,
    fn_map: BTreeMap<String, FnEntry>,
    branch_map: BTreeMap<String, BranchEntry>,
    logical_branch_ids: &[usize],
) -> FileCoverage {
    let s = statement_map.keys().map(|k| (k.clone(), 0)).collect();
    let f = fn_map.keys().map(|k| (k.clone(), 0)).collect();
    let b =
        branch_map.iter().map(|(k, entry)| (k.clone(), vec![0; entry.locations.len()])).collect();
    let b_t = build_truthy_hit_map(&branch_map, logical_branch_ids);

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

/// Collect `entry(id)` for each id below `count`, with the id as a decimal
/// string for the key. An id without an entry gets no key, and the other ids
/// stay as they are, so they still match the counters in the program.
///
/// A `BTreeMap` sorts the entries that it collects. The id order is not the
/// string order (`10` sorts before `9`), so entries in id order cost a merge
/// sort with string comparisons. Entries in string order cost one comparison
/// each.
pub fn keyed_by_id<T>(
    count: usize,
    mut entry: impl FnMut(usize) -> Option<T>,
) -> BTreeMap<String, T> {
    ids_in_key_order(count)
        .filter_map(|id| {
            let entry = entry(id)?;
            Some((id.to_string(), entry))
        })
        .collect()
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
