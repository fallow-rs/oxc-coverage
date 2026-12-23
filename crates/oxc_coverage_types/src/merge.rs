//! Hit-count merging with `istanbul-lib-coverage` semantics.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::ser::SerializeStruct as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

use crate::{
    BranchEntry, CoverageMap, FileCoverage, FnEntry, FunctionIdentity, Location, Position,
};

/// The bit in the end column of a range that goes to the end of its line.
///
/// Istanbul has the column `Infinity` for such an end. The other bits are the
/// column where the line ends.
///
/// [`merge_file_coverage`] reads an end with this mark as `Infinity`, so it is
/// after each column of the line. The mark is only for coverage in memory: call
/// [`FileCoverage::resolve_ends`] before the coverage goes to a report.
pub const LINE_END_MARK: u32 = 1 << 31;

/// The column of a position whose line is known and whose column is not,
/// inside a [`MergeableCoverageMap`]. JSON carries it as `null`.
const UNKNOWN_COLUMN: u32 = u32::MAX;

/// A [`CoverageMap`] that keeps merge metadata that [`Position`] and
/// [`FileCoverage`] do not store: unknown (`null` or missing) columns on a
/// known line, and the `all: true` placeholder flag.
///
/// Build it by deserializing JSON (or with [`Default`] for an empty map);
/// write it with [`serde::Serialize`] (for example `serde_json::to_string`);
/// read the result as a plain map with
/// [`into_coverage_map`](Self::into_coverage_map). It has no other accessors.
///
/// Serializing writes the bytes that [`CoverageMap`] writes for the same
/// data, key order included. Two details differ: a position with a known line
/// and an unknown column is written as `"column":null` (whether the input had
/// `null` or no `column` key is not kept), and a file marked as a placeholder
/// carries `"all":true`. The writer walks the typed map through borrowed views
/// that copy the field order, renames and skipped fields of the crate's types,
/// so no text in the output (an id named `column`, an `inputSourceMap`) is
/// ever rewritten. Internally the unknown column is `u32::MAX`, so a real
/// column of `u32::MAX` or more reads as `u32::MAX - 1`.
#[derive(Debug, Clone, Default)]
pub struct MergeableCoverageMap {
    files: CoverageMap,
    all_files: FxHashSet<String>,
}

impl Serialize for MergeableCoverageMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(
            self.files
                .iter()
                .map(|(path, file)| (path, JsonFile::new(file, self.all_files.contains(path)))),
        )
    }
}

/// Serialization view of [`FileCoverage`]: same fields, order, renames and
/// skipped fields, with positions written by [`JsonPosition`].
#[derive(Serialize)]
struct JsonFile<'a> {
    path: &'a str,
    #[serde(rename = "statementMap")]
    statement_map: BTreeMap<&'a str, JsonLocation<'a>>,
    #[serde(rename = "fnMap")]
    fn_map: BTreeMap<&'a str, JsonFnEntry<'a>>,
    #[serde(rename = "branchMap")]
    branch_map: BTreeMap<&'a str, JsonBranchEntry<'a>>,
    s: &'a BTreeMap<String, u32>,
    f: &'a BTreeMap<String, u32>,
    b: &'a BTreeMap<String, Vec<u32>>,
    #[serde(rename = "bT", skip_serializing_if = "Option::is_none")]
    b_t: &'a Option<BTreeMap<String, Vec<u32>>>,
    #[serde(rename = "inputSourceMap", skip_serializing_if = "Option::is_none")]
    input_source_map: &'a Option<Value>,
    #[serde(rename = "x_fallow_functionMap", skip_serializing_if = "Option::is_none")]
    x_fallow_function_map: &'a Option<BTreeMap<String, FunctionIdentity>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all: Option<bool>,
}

impl<'a> JsonFile<'a> {
    fn new(file: &'a FileCoverage, is_all: bool) -> Self {
        let FileCoverage {
            path,
            statement_map,
            fn_map,
            branch_map,
            s,
            f,
            b,
            b_t,
            input_source_map,
            x_fallow_function_map,
        } = file;
        Self {
            path,
            statement_map: statement_map
                .iter()
                .map(|(id, loc)| (id.as_str(), JsonLocation::new(loc)))
                .collect(),
            fn_map: fn_map
                .iter()
                .map(|(id, entry)| {
                    let entry = JsonFnEntry {
                        name: &entry.name,
                        line: entry.line,
                        decl: JsonLocation::new(&entry.decl),
                        loc: JsonLocation::new(&entry.loc),
                    };
                    (id.as_str(), entry)
                })
                .collect(),
            branch_map: branch_map
                .iter()
                .map(|(id, entry)| {
                    let entry = JsonBranchEntry {
                        loc: JsonLocation::new(&entry.loc),
                        line: entry.line,
                        branch_type: &entry.branch_type,
                        locations: entry.locations.iter().map(JsonLocation::new).collect(),
                    };
                    (id.as_str(), entry)
                })
                .collect(),
            s,
            f,
            b,
            b_t,
            input_source_map,
            x_fallow_function_map,
            all: is_all.then_some(true),
        }
    }
}

/// Serialization view of [`FnEntry`].
#[derive(Serialize)]
struct JsonFnEntry<'a> {
    name: &'a str,
    line: u32,
    decl: JsonLocation<'a>,
    loc: JsonLocation<'a>,
}

/// Serialization view of [`BranchEntry`].
#[derive(Serialize)]
struct JsonBranchEntry<'a> {
    loc: JsonLocation<'a>,
    line: u32,
    #[serde(rename = "type")]
    branch_type: &'a str,
    locations: Vec<JsonLocation<'a>>,
}

/// Serialization view of [`Location`].
#[derive(Serialize)]
struct JsonLocation<'a> {
    start: JsonPosition<'a>,
    end: JsonPosition<'a>,
}

impl<'a> JsonLocation<'a> {
    fn new(location: &'a Location) -> Self {
        Self { start: JsonPosition(&location.start), end: JsonPosition(&location.end) }
    }
}

/// Serialization view of [`Position`]: what `Position` writes, except that
/// the unknown-column sentinel of a known line is written as `null`.
struct JsonPosition<'a>(&'a Position);

impl Serialize for JsonPosition<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let position = self.0;
        if position.line != 0 && position.column == UNKNOWN_COLUMN {
            let mut state = serializer.serialize_struct("Position", 2)?;
            state.serialize_field("line", &position.line)?;
            state.serialize_field("column", &None::<u32>)?;
            return state.end();
        }
        position.serialize(serializer)
    }
}

impl FileCoverage {
    /// Give the [`LINE_END_MARK`] to each end that is at the end of its line in
    /// `source`.
    pub fn mark_line_ends(&mut self, source: &str) {
        let line_ends: Vec<usize> =
            source.split('\n').map(|line| line.encode_utf16().count()).collect();
        self.for_each_location(&mut |location| {
            let Position { line, column } = &mut location.end;
            let line_end = (*line as usize).checked_sub(1).and_then(|line| line_ends.get(line));
            if line_end == Some(&(*column as usize)) {
                *column |= LINE_END_MARK;
            }
        });
    }

    /// Give a position to each end that has none. An end with the
    /// [`LINE_END_MARK`] gets the column where its line ends. When only the end
    /// has the unknown line `0`, the range becomes an empty range at its start.
    pub fn resolve_ends(&mut self) {
        self.for_each_location(&mut |location| {
            if location.end.line == 0 && location.start.line != 0 {
                location.end = location.start.clone();
            }
            location.end.column &= !LINE_END_MARK;
        });
    }

    fn for_each_location(&mut self, visit: &mut impl FnMut(&mut Location)) {
        self.statement_map.values_mut().for_each(&mut *visit);
        for entry in self.fn_map.values_mut() {
            visit(&mut entry.decl);
            visit(&mut entry.loc);
        }
        for entry in self.branch_map.values_mut() {
            visit(&mut entry.loc);
            entry.locations.iter_mut().for_each(&mut *visit);
        }
    }
}

impl MergeableCoverageMap {
    /// The plain [`CoverageMap`], with an unknown column read as `0` the way
    /// [`parse_coverage_map`](crate::parse_coverage_map) reads it. Any `all`
    /// placeholder flags are dropped because [`FileCoverage`] has no `all`
    /// field.
    #[must_use]
    pub fn into_coverage_map(mut self) -> CoverageMap {
        for file in self.files.values_mut() {
            file.for_each_location(&mut |location| {
                for position in [&mut location.start, &mut location.end] {
                    if position.column == UNKNOWN_COLUMN {
                        position.column = 0;
                    }
                }
            });
        }
        self.files
    }
}

impl<'de> Deserialize<'de> for MergeableCoverageMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(deserializer)?;
        let mut all_files = FxHashSet::default();
        if let Some(files) = value.as_object() {
            for (path, file) in files {
                if file.get("all").and_then(Value::as_bool) == Some(true) {
                    all_files.insert(path.clone());
                }
            }
        }
        for_each_position(&mut value, &mut |position| {
            let known_line = position.get("line").and_then(Value::as_u64).is_some_and(|n| n != 0);
            let column = position.get("column");
            if known_line && column.is_none_or(Value::is_null) {
                position.insert("column".to_owned(), UNKNOWN_COLUMN.into());
            } else if column.and_then(Value::as_f64).is_some_and(|n| n >= UNKNOWN_COLUMN.into()) {
                position.insert("column".to_owned(), (UNKNOWN_COLUMN - 1).into());
            }
        });
        let files = serde_json::from_value(value).map_err(D::Error::custom)?;
        Ok(Self { files, all_files })
    }
}

fn visit_location(value: &mut Value, visit: &mut impl FnMut(&mut serde_json::Map<String, Value>)) {
    let Some(loc) = value.as_object_mut() else { return };
    for key in ["start", "end"] {
        if let Some(position) = loc.get_mut(key).and_then(Value::as_object_mut) {
            visit(position);
        }
    }
}

/// Visit every `start` and `end` position of a coverage map's location maps.
fn for_each_position(map: &mut Value, visit: &mut impl FnMut(&mut serde_json::Map<String, Value>)) {
    let Some(files) = map.as_object_mut() else { return };
    for file in files.values_mut().filter_map(Value::as_object_mut) {
        if let Some(statements) = file.get_mut("statementMap").and_then(Value::as_object_mut) {
            for loc in statements.values_mut() {
                visit_location(loc, visit);
            }
        }
        if let Some(fns) = file.get_mut("fnMap").and_then(Value::as_object_mut) {
            for entry in fns.values_mut().filter_map(Value::as_object_mut) {
                for key in ["decl", "loc"] {
                    if let Some(loc) = entry.get_mut(key) {
                        visit_location(loc, visit);
                    }
                }
            }
        }
        if let Some(branches) = file.get_mut("branchMap").and_then(Value::as_object_mut) {
            for entry in branches.values_mut().filter_map(Value::as_object_mut) {
                if let Some(loc) = entry.get_mut("loc") {
                    visit_location(loc, visit);
                }
                if let Some(locations) = entry.get_mut("locations").and_then(Value::as_array_mut) {
                    for loc in locations {
                        visit_location(loc, visit);
                    }
                }
            }
        }
    }
}

/// How the merge inputs carry an unknown end column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownColumns {
    /// `Infinity`: coverage in the memory of one process, as
    /// `istanbul-lib-coverage` writes it. Choose it for ends with the
    /// [`LINE_END_MARK`]: each column of that value or more is `Infinity`.
    Infinity,
    /// `null`: coverage read back from JSON, such as a shard report.
    Null,
}

/// Merge `incoming` into `target`, file by file, with `@vitest/istanbul-lib-coverage` 2.1
/// semantics (`CoverageMap.merge` and `FileCoverage.merge`).
///
/// A file that `target` does not contain yet is copied unchanged. When both
/// maps contain a file:
///
/// - Placeholder files with `"all": true` follow JavaScript semantics: an
///   incoming placeholder is ignored, and an existing placeholder is replaced
///   by incoming real coverage.
/// - Statements, functions, and branches match by location key
///   (`start.line|start.column|end.line|end.column`; functions by `loc`,
///   branches by their first arm location). Matching hit counts add up with
///   `u32::saturating_add`, and merged maps are renumbered `"0"`, `"1"`, ...
///   in first-seen order.
/// - An entry with no exact match on the other side adds the hits of its
///   nearest containing entry on that side.
/// - An entry whose end column is unknown matches a unique entry on the other
///   side that differs only in that end column.
/// - Function names that collide after a merge get `_2`, `_3`, ... (or the
///   next free `(anonymous_N)`).
/// - When both sides have `bT`, it is merged against the merged `branchMap`
///   and the incoming `branchMap`, matching JavaScript. When only one side has
///   `bT`, `target.b_t` is left as is.
/// - `inputSourceMap` is kept from `target`.
/// - `x_fallow_functionMap` is dropped on merged files because `fnMap` ids are
///   renumbered.
///
/// An unknown end column is `Infinity` while a coverage map lives in one
/// JavaScript process and `null` once it goes through JSON (a shard report).
/// JavaScript arithmetic treats the two differently when searching for a
/// containing entry, so pass the [`UnknownColumns`] flavor of the inputs.
///
/// # Intentional differences from JavaScript
///
/// - Files are keyed by their outer map key, not by `coverage.path`.
/// - `null` hit counts in `s`, `f`, `b`, and `bT` are coerced to `0` on
///   deserialization (matching [`parse_coverage_map`](crate::parse_coverage_map)),
///   whereas JavaScript propagates `null` through scalar hit addition.
/// - A missing `column` key on a known line is treated the same as
///   `"column": null`.
/// - A missing `locations[0]` or missing metadata entry is handled instead of
///   throwing.
/// - An entry whose nearest containing entry on the other side has no hit row
///   keeps its own hits, whereas JavaScript writes `null`.
/// - Non-numeric ids are visited in `BTreeMap` order.
///
/// # Example
///
/// ```
/// use oxc_coverage_types::{MergeableCoverageMap, UnknownColumns, merge_coverage_map};
///
/// let a: MergeableCoverageMap = serde_json::from_str(
///     r#"{"/a.js":{"path":"/a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":5}}},"fnMap":{},"branchMap":{},"s":{"0":1},"f":{},"b":{}}}"#,
/// ).unwrap();
/// let b: MergeableCoverageMap = serde_json::from_str(
///     r#"{"/a.js":{"path":"/a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":5}}},"fnMap":{},"branchMap":{},"s":{"0":2},"f":{},"b":{}}}"#,
/// ).unwrap();
///
/// let mut merged = MergeableCoverageMap::default();
/// merge_coverage_map(&mut merged, &a, UnknownColumns::Null);
/// merge_coverage_map(&mut merged, &b, UnknownColumns::Null);
///
/// let plain = merged.into_coverage_map();
/// assert_eq!(plain["/a.js"].s["0"], 3);
/// ```
pub fn merge_coverage_map(
    target: &mut MergeableCoverageMap,
    incoming: &MergeableCoverageMap,
    flavor: UnknownColumns,
) {
    for (path, coverage) in &incoming.files {
        let incoming_is_all = incoming.all_files.contains(path);
        if let Some(existing) = target.files.get_mut(path) {
            if incoming_is_all {
                continue;
            }
            if target.all_files.remove(path) {
                *existing = coverage.clone();
                continue;
            }
            merge_file_coverage(existing, coverage, flavor);
        } else {
            target.files.insert(path.clone(), coverage.clone());
            if incoming_is_all {
                target.all_files.insert(path.clone());
            }
        }
    }
}

/// Merge the hits of `incoming` into `target`, as [`merge_coverage_map`] does
/// for a file that both maps contain (`FileCoverage.merge`).
///
/// Use [`UnknownColumns::Infinity`] for ends with the [`LINE_END_MARK`]. An entry
/// with the unknown line `0` contains no other entry.
pub fn merge_file_coverage(
    target: &mut FileCoverage,
    incoming: &FileCoverage,
    flavor: UnknownColumns,
) {
    let (s, statement_map) = merge_prop(
        &target.s,
        &target.statement_map,
        &incoming.s,
        &incoming.statement_map,
        flavor,
        |loc| Some(loc),
        |loc| loc,
        |a: &u32, b: &u32| a.saturating_add(*b),
    );
    let (f, mut fn_map) = merge_prop(
        &target.f,
        &target.fn_map,
        &incoming.f,
        &incoming.fn_map,
        flavor,
        |entry: &FnEntry| Some(&entry.loc),
        |entry: &FnEntry| &entry.loc,
        |a: &u32, b: &u32| a.saturating_add(*b),
    );
    rename_conflicting_functions(&mut fn_map);
    let (b, branch_map) = merge_prop(
        &target.b,
        &target.branch_map,
        &incoming.b,
        &incoming.branch_map,
        flavor,
        |entry: &BranchEntry| entry.locations.first(),
        |entry: &BranchEntry| &entry.loc,
        add_arms,
    );
    if let (Some(target_bt), Some(incoming_bt)) = (&target.b_t, &incoming.b_t) {
        // JavaScript reads `this.branchMap` here after it was merged, so `bT`
        // is keyed against the merged branch map and the incoming original.
        let (b_t, _) = merge_prop(
            target_bt,
            &branch_map,
            incoming_bt,
            &incoming.branch_map,
            flavor,
            |entry: &BranchEntry| entry.locations.first(),
            |entry: &BranchEntry| &entry.loc,
            add_arms,
        );
        target.b_t = Some(b_t);
    }
    target.x_fallow_function_map = None;
    target.s = s;
    target.statement_map = statement_map;
    target.f = f;
    target.fn_map = fn_map;
    target.b = b;
    target.branch_map = branch_map;
}

#[expect(clippy::ptr_arg, reason = "merge_prop adds hits of the map's value type, `Vec<u32>`")]
fn add_arms(a: &Vec<u32>, b: &Vec<u32>) -> Vec<u32> {
    a.iter()
        .enumerate()
        .map(|(index, hits)| hits.saturating_add(b.get(index).copied().unwrap_or(0)))
        .collect()
}

/// The ids of an Istanbul map in JavaScript `Object.entries` order: numeric
/// ids ascending, then any other key in map order.
fn ordered_ids<T>(map: &BTreeMap<String, T>) -> Vec<&String> {
    let mut numeric: Vec<(u32, &String)> = Vec::new();
    let mut other: Vec<&String> = Vec::new();
    for id in map.keys() {
        match id.parse::<u32>() {
            Ok(index) if index.to_string() == *id => numeric.push((index, id)),
            _ => other.push(id),
        }
    }
    numeric.sort_unstable_by_key(|(index, _)| *index);
    numeric.into_iter().map(|(_, id)| id).chain(other).collect()
}

/// An insertion-ordered `key -> (hits, meta)` table (a JavaScript object
/// keyed by location strings).
struct Table<H, M> {
    rows: Vec<(String, H, M)>,
    index: FxHashMap<String, usize>,
}

impl<H, M> Table<H, M> {
    fn new() -> Self {
        Self { rows: Vec::new(), index: FxHashMap::default() }
    }

    fn set(&mut self, key: String, hits: H, meta: M) {
        if let Some(&slot) = self.index.get(&key) {
            self.rows[slot] = (key, hits, meta);
        } else {
            self.index.insert(key.clone(), self.rows.len());
            self.rows.push((key, hits, meta));
        }
    }

    fn get(&self, key: &str) -> Option<&(String, H, M)> {
        self.index.get(key).map(|&slot| &self.rows[slot])
    }
}

fn merge_prop<H: Clone, M: Clone>(
    target_hits: &BTreeMap<String, H>,
    target_meta: &BTreeMap<String, M>,
    incoming_hits: &BTreeMap<String, H>,
    incoming_meta: &BTreeMap<String, M>,
    flavor: UnknownColumns,
    key_loc: impl Fn(&M) -> Option<&Location>,
    container_loc: impl Fn(&M) -> &Location,
    add: impl Fn(&H, &H) -> H,
) -> (BTreeMap<String, H>, BTreeMap<String, M>) {
    let key_of = |meta: &M| key_from_loc(key_loc(meta), flavor);
    let mut unknown = false;
    let mut ours: Table<H, M> = Table::new();
    for id in ordered_ids(target_hits) {
        let Some(meta) = target_meta.get(id) else { continue };
        let key = key_of(meta);
        unknown |= has_unknown_end_column(&key);
        ours.set(key, target_hits[id].clone(), meta.clone());
    }
    let mut theirs: Table<H, M> = Table::new();
    for id in ordered_ids(incoming_hits) {
        let Some(meta) = incoming_meta.get(id) else { continue };
        let key = key_of(meta);
        unknown |= has_unknown_end_column(&key);
        theirs.set(key, incoming_hits[id].clone(), meta.clone());
    }
    if unknown {
        ours = resolve_unknown_end_columns(&ours, &theirs);
        theirs = resolve_unknown_end_columns(&theirs, &ours);
    }
    let mut merged: Table<H, M> = Table::new();
    let mut incoming_candidates: Option<Vec<([f64; 4], &String)>> = None;
    for (key, hits, meta) in &ours.rows {
        let hits = if let Some((_, other, _)) = theirs.get(key) {
            add(hits, other)
        } else {
            let candidates = incoming_candidates.get_or_insert_with(|| {
                ordered_container_candidates(incoming_meta, flavor, &container_loc)
            });
            nearest_container_hits(
                container_loc(meta),
                hits,
                candidates,
                incoming_hits,
                flavor,
                &add,
            )
        };
        merged.set(key.clone(), hits, meta.clone());
    }
    let mut target_candidates: Option<Vec<([f64; 4], &String)>> = None;
    for (key, hits, meta) in &theirs.rows {
        if merged.get(key).is_some() {
            continue;
        }
        let candidates = target_candidates.get_or_insert_with(|| {
            ordered_container_candidates(target_meta, flavor, &container_loc)
        });
        let hits = nearest_container_hits(
            container_loc(meta),
            hits,
            candidates,
            target_hits,
            flavor,
            &add,
        );
        merged.set(key.clone(), hits, meta.clone());
    }
    let mut hits_out = BTreeMap::new();
    let mut meta_out = BTreeMap::new();
    for (index, (_, hits, meta)) in merged.rows.into_iter().enumerate() {
        hits_out.insert(index.to_string(), hits);
        meta_out.insert(index.to_string(), meta);
    }
    (hits_out, meta_out)
}

fn has_unknown_end_column(key: &str) -> bool {
    key.ends_with("|Infinity") || key.ends_with("|null")
}

fn resolve_unknown_end_columns<H: Clone, M: Clone>(
    table: &Table<H, M>,
    other: &Table<H, M>,
) -> Table<H, M> {
    // Prefix (key without its end column) -> the unique other key, or `None`
    // when two other keys share it.
    let mut prefixes: FxHashMap<&str, Option<&str>> = FxHashMap::default();
    for (key, _, _) in &other.rows {
        let prefix = &key[..key.rfind('|').unwrap_or(0)];
        let unique = !prefixes.contains_key(prefix);
        prefixes.insert(prefix, unique.then_some(key.as_str()));
    }
    let mut resolved: Table<H, M> = Table::new();
    for (key, hits, meta) in &table.rows {
        let target = if has_unknown_end_column(key) && other.get(key).is_none() {
            prefixes.get(&key[..key.rfind('|').unwrap_or(0)]).copied().flatten()
        } else {
            None
        };
        match target {
            Some(target) if table.get(target).is_none() => {
                let (_, _, other_meta) = other.get(target).expect("prefix table points at a row");
                resolved.set(target.to_owned(), hits.clone(), other_meta.clone());
            }
            _ => resolved.set(key.clone(), hits.clone(), meta.clone()),
        }
    }
    resolved
}

fn ordered_container_candidates<'a, M>(
    meta: &'a BTreeMap<String, M>,
    flavor: UnknownColumns,
    container_loc: &impl Fn(&M) -> &Location,
) -> Vec<([f64; 4], &'a String)> {
    ordered_ids(meta)
        .into_iter()
        .filter_map(|id| Some((numeric_loc(container_loc(&meta[id]), flavor)?, id)))
        .collect()
}

fn nearest_container_hits<H: Clone>(
    loc: &Location,
    hits: &H,
    candidates: &[([f64; 4], &String)],
    other_hits: &BTreeMap<String, H>,
    flavor: UnknownColumns,
    add: &impl Fn(&H, &H) -> H,
) -> H {
    let Some(needle) = numeric_loc(loc, flavor) else { return hits.clone() };
    let mut best: Option<([f64; 4], &String)> = None;
    for &(candidate, id) in candidates {
        let distance = [
            needle[0] - candidate[0],
            needle[1] - candidate[1],
            candidate[2] - needle[2],
            candidate[3] - needle[3],
        ];
        let outside = distance[0] < 0.0
            || distance[2] < 0.0
            || (distance[0] == 0.0 && distance[1] < 0.0)
            || (distance[2] == 0.0 && distance[3] < 0.0);
        if outside {
            continue;
        }
        match &best {
            None => best = Some((distance, id)),
            Some((current, _)) => {
                let closer_start =
                    distance[0] < current[0] || (distance[0] == 0.0 && distance[1] < current[1]);
                let closer_end =
                    distance[2] < current[2] || (distance[2] == 0.0 && distance[3] < current[3]);
                if closer_start || closer_end {
                    best = Some((distance, id));
                }
            }
        }
    }
    match best.and_then(|(_, id)| other_hits.get(id)) {
        Some(other) => add(hits, other),
        // No entry on the other side contains this one: keep its own hits.
        None => hits.clone(),
    }
}

/// `[start.line, start.column, end.line, end.column]` when JavaScript's
/// `isLoc` accepts the location.
fn numeric_loc(loc: &Location, flavor: UnknownColumns) -> Option<[f64; 4]> {
    Some([
        numeric_line(&loc.start)?,
        numeric_column(&loc.start, flavor)?,
        numeric_line(&loc.end)?,
        numeric_column(&loc.end, flavor)?,
    ])
}

fn numeric_line(position: &Position) -> Option<f64> {
    (position.line != 0).then_some(f64::from(position.line))
}

fn numeric_column(position: &Position, flavor: UnknownColumns) -> Option<f64> {
    if position.line == 0 {
        return None;
    }
    match flavor {
        UnknownColumns::Infinity if position.column >= LINE_END_MARK => Some(f64::INFINITY),
        UnknownColumns::Null if position.column == UNKNOWN_COLUMN => None,
        _ => Some(f64::from(position.column)),
    }
}

fn key_from_loc(loc: Option<&Location>, flavor: UnknownColumns) -> String {
    let mut key = String::new();
    let Some(loc) = loc else { return "undefined".to_owned() };
    for (index, position) in [&loc.start, &loc.end].into_iter().enumerate() {
        if index > 0 {
            key.push('|');
        }
        push_line_column(&mut key, position, flavor);
    }
    key
}

fn push_line_column(key: &mut String, position: &Position, flavor: UnknownColumns) {
    if position.line == 0 {
        key.push_str("undefined|undefined");
        return;
    }
    let _ = write!(key, "{}|", position.line);
    match flavor {
        UnknownColumns::Infinity if position.column >= LINE_END_MARK => key.push_str("Infinity"),
        UnknownColumns::Null if position.column == UNKNOWN_COLUMN => key.push_str("null"),
        _ => {
            let _ = write!(key, "{}", position.column);
        }
    }
}

/// Give each function in `fn_map` its own name, in id order.
///
/// The second function with a name gets the first free suffix from `_2` on. A
/// second `(anonymous_N)` gets the next free number. [`merge_coverage_map`]
/// does this for each file that it merges. Call this function for a file whose
/// counters were added up without that merge.
///
/// An LCOV report finds the count of a function by its name, so two functions
/// with one name are not distinct there.
pub fn rename_conflicting_functions(fn_map: &mut BTreeMap<String, FnEntry>) {
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let ids: Vec<String> = ordered_ids(fn_map).into_iter().cloned().collect();
    for id in ids {
        let Some(entry) = fn_map.get_mut(&id) else {
            continue;
        };
        if seen.insert(entry.name.clone()) {
            continue;
        }
        let renamed = if let Some(mut next) =
            anonymous_index(&entry.name).and_then(|index| index.checked_add(1))
        {
            let mut candidate = format!("(anonymous_{next})");
            while seen.contains(&candidate) {
                let Some(incremented) = next.checked_add(1) else {
                    break;
                };
                next = incremented;
                candidate = format!("(anonymous_{next})");
            }
            if seen.contains(&candidate) {
                next_suffixed_name(&entry.name, &seen)
            } else {
                candidate
            }
        } else {
            next_suffixed_name(&entry.name, &seen)
        };
        entry.name.clone_from(&renamed);
        seen.insert(renamed);
    }
}

fn next_suffixed_name(name: &str, seen: &FxHashSet<String>) -> String {
    let mut next = 2u64;
    let mut candidate = format!("{name}_{next}");
    while seen.contains(&candidate) {
        next += 1;
        candidate = format!("{name}_{next}");
    }
    candidate
}

fn anonymous_index(name: &str) -> Option<u64> {
    let digits = name.strip_prefix("(anonymous_")?.strip_suffix(')')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}
