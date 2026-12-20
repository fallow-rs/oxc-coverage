//! Hit-count merging with `istanbul-lib-coverage` semantics.
//!
//! This is the merge of `@vitest/istanbul-lib-coverage` 2.1 (`FileCoverage.merge`
//! and `CoverageMap.merge`), which `@vitest/coverage-v8` uses both inside one
//! run and across shard reports:
//!
//! - entries match by location key (`start.line|start.column|end.line|end.column`;
//!   functions by `loc`, branches by their first arm location), hits add up,
//!   and the merged maps are renumbered `0..n` in first-seen order;
//! - an entry with no exact match on the other side adds the hits of its
//!   nearest containing entry there;
//! - an entry whose end column is unknown matches a unique entry on the other
//!   side that differs only in that end column;
//! - function names that collide after a merge get `_2`, `_3`, ... (or the
//!   next free `(anonymous_N)`).
//!
//! An unknown end column is `Infinity` while a coverage map lives in one
//! process and `null` once it went through JSON (a shard report). JavaScript
//! arithmetic treats the two differently when it looks for a containing
//! entry, so the merge takes the [`UnknownColumns`] flavor of its inputs.
//!
//! [`Position`] reads a `null` column as `0`, which loses that information,
//! so the merge takes and gives its maps as [`MergeableCoverageMap`].
//!
//! Intentional differences from the JavaScript merge: there is no `all`
//! field; files are keyed by their map key, not by `coverage.path`; a missing
//! `locations[0]` or a missing meta row is handled, where JavaScript throws;
//! an entry whose nearest containing entry on the other side has no hit row
//! keeps its own hits, where JavaScript writes `null`; and ids that are not
//! numbers are visited in `BTreeMap` order.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::ser::SerializeStruct as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

use crate::{
    BranchEntry, CoverageMap, FileCoverage, FnEntry, FunctionIdentity, Location, Position,
};

/// The column of a position whose line is known and whose column is not,
/// inside a [`MergeableCoverageMap`]. JSON carries it as `null`.
const UNKNOWN_COLUMN: u32 = u32::MAX;

/// A [`CoverageMap`] that keeps a known line with an unknown (`null` or
/// missing) column through JSON, which the merge needs and [`Position`] does
/// not keep.
///
/// Build it by deserializing JSON (or with [`Default`] for an empty map);
/// write it with [`serde::Serialize`] (for example `serde_json::to_string`);
/// read the result as a plain map with
/// [`into_coverage_map`](Self::into_coverage_map). It has no other accessors.
///
/// Serializing writes the bytes that [`CoverageMap`] writes for the same
/// data, key order included. The one difference is a position with a known
/// line and an unknown column, which it writes as `"column":null`; whether
/// the input had `null` or no `column` at all is not kept. The writer walks
/// the typed map through borrowed views that copy the field order, renames
/// and skipped fields of the crate's types, so no text in the output (an id
/// named `column`, an `inputSourceMap`) is ever rewritten. Internally the
/// unknown column is `u32::MAX`, so a real column of `u32::MAX` reads as
/// unknown.
#[derive(Debug, Clone, Default)]
pub struct MergeableCoverageMap(CoverageMap);

impl Serialize for MergeableCoverageMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(path, file)| (path, JsonFile::new(file))))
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
}

impl<'a> JsonFile<'a> {
    fn new(file: &'a FileCoverage) -> Self {
        Self {
            path: &file.path,
            statement_map: file
                .statement_map
                .iter()
                .map(|(id, loc)| (id.as_str(), JsonLocation::new(loc)))
                .collect(),
            fn_map: file
                .fn_map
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
            branch_map: file
                .branch_map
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
            s: &file.s,
            f: &file.f,
            b: &file.b,
            b_t: &file.b_t,
            input_source_map: &file.input_source_map,
            x_fallow_function_map: &file.x_fallow_function_map,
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

impl MergeableCoverageMap {
    /// The plain [`CoverageMap`], with an unknown column read as `0` the way
    /// [`parse_coverage_map`](crate::parse_coverage_map) reads it.
    #[must_use]
    pub fn into_coverage_map(mut self) -> CoverageMap {
        let mut zero = |location: &mut Location| {
            for position in [&mut location.start, &mut location.end] {
                if position.column == UNKNOWN_COLUMN {
                    position.column = 0;
                }
            }
        };
        for file in self.0.values_mut() {
            file.statement_map.values_mut().for_each(&mut zero);
            for entry in file.fn_map.values_mut() {
                zero(&mut entry.decl);
                zero(&mut entry.loc);
            }
            for entry in file.branch_map.values_mut() {
                zero(&mut entry.loc);
                entry.locations.iter_mut().for_each(&mut zero);
            }
        }
        self.0
    }
}

impl<'de> Deserialize<'de> for MergeableCoverageMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(deserializer)?;
        for_each_position(&mut value, &mut |position| {
            let known_line = position.get("line").and_then(Value::as_u64).is_some_and(|n| n != 0);
            if known_line && position.get("column").is_none_or(Value::is_null) {
                position.insert("column".to_owned(), UNKNOWN_COLUMN.into());
            }
        });
        serde_json::from_value(value).map(Self).map_err(D::Error::custom)
    }
}

/// Visit every `start` and `end` position of a coverage map's location maps.
fn for_each_position(map: &mut Value, visit: &mut impl FnMut(&mut serde_json::Map<String, Value>)) {
    fn walk(value: &mut Value, visit: &mut impl FnMut(&mut serde_json::Map<String, Value>)) {
        match value {
            Value::Object(object) => {
                for (key, child) in object.iter_mut() {
                    match (key.as_str(), child) {
                        ("start" | "end", Value::Object(position)) => visit(position),
                        (_, child) => walk(child, visit),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| walk(item, visit)),
            _ => {}
        }
    }
    let Some(files) = map.as_object_mut() else { return };
    for file in files.values_mut().filter_map(Value::as_object_mut) {
        for key in ["statementMap", "fnMap", "branchMap"] {
            if let Some(locations) = file.get_mut(key) {
                walk(locations, visit);
            }
        }
    }
}

/// How the merge inputs carry an unknown end column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownColumns {
    /// `Infinity`: coverage held in memory by JavaScript, as
    /// `istanbul-lib-coverage` writes it. Nothing in these Rust crates
    /// produces it; choose it only for maps that mirror such a process.
    Infinity,
    /// `null`: coverage read back from JSON, such as a shard report.
    Null,
}

/// Merge `incoming` into `target`, file by file. A file that `target` does
/// not have yet is copied unchanged.
pub fn merge_coverage_map(
    target: &mut MergeableCoverageMap,
    incoming: &MergeableCoverageMap,
    flavor: UnknownColumns,
) {
    for (path, coverage) in &incoming.0 {
        match target.0.get_mut(path) {
            Some(existing) => merge_file_coverage(existing, coverage, flavor),
            None => {
                target.0.insert(path.clone(), coverage.clone());
            }
        }
    }
}

/// Merge the hits of `incoming` into `target` (`FileCoverage.merge`).
///
/// The `x_fallow_functionMap` overlay is dropped: it is keyed by `fnMap` ids,
/// which the merge renumbers.
fn merge_file_coverage(target: &mut FileCoverage, incoming: &FileCoverage, flavor: UnknownColumns) {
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
    for (key, hits, meta) in &ours.rows {
        let hits = match theirs.get(key) {
            Some((_, other, _)) => add(hits, other),
            None => nearest_container_hits(
                container_loc(meta),
                hits,
                incoming_meta,
                incoming_hits,
                flavor,
                &container_loc,
                &add,
            ),
        };
        merged.set(key.clone(), hits, meta.clone());
    }
    for (key, hits, meta) in &theirs.rows {
        if merged.get(key).is_some() {
            continue;
        }
        let hits = nearest_container_hits(
            container_loc(meta),
            hits,
            target_meta,
            target_hits,
            flavor,
            &container_loc,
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

fn nearest_container_hits<H: Clone, M>(
    loc: &Location,
    hits: &H,
    other_meta: &BTreeMap<String, M>,
    other_hits: &BTreeMap<String, H>,
    flavor: UnknownColumns,
    container_loc: &impl Fn(&M) -> &Location,
    add: &impl Fn(&H, &H) -> H,
) -> H {
    let Some(needle) = numeric_loc(loc, flavor) else { return hits.clone() };
    let mut best: Option<([f64; 4], &String)> = None;
    for id in ordered_ids(other_meta) {
        let Some(candidate) = numeric_loc(container_loc(&other_meta[id]), flavor) else {
            continue;
        };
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
    if position.column == UNKNOWN_COLUMN {
        return match flavor {
            UnknownColumns::Infinity => Some(f64::INFINITY),
            UnknownColumns::Null => None,
        };
    }
    Some(f64::from(position.column))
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
    if position.column == UNKNOWN_COLUMN {
        key.push_str(match flavor {
            UnknownColumns::Infinity => "Infinity",
            UnknownColumns::Null => "null",
        });
    } else {
        let _ = write!(key, "{}", position.column);
    }
}

fn rename_conflicting_functions(fn_map: &mut BTreeMap<String, FnEntry>) {
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let ids: Vec<String> = ordered_ids(fn_map).into_iter().cloned().collect();
    for id in ids {
        let entry = fn_map.get_mut(&id).expect("id comes from the map");
        if seen.insert(entry.name.clone()) {
            continue;
        }
        let renamed = if let Some(index) = anonymous_index(&entry.name) {
            let mut next = index + 1;
            while seen.contains(&format!("(anonymous_{next})")) {
                next += 1;
            }
            format!("(anonymous_{next})")
        } else {
            let mut next = 2u64;
            while seen.contains(&format!("{}_{next}", entry.name)) {
                next += 1;
            }
            format!("{}_{next}", entry.name)
        };
        entry.name.clone_from(&renamed);
        seen.insert(renamed);
    }
}

fn anonymous_index(name: &str) -> Option<u64> {
    let digits = name.strip_prefix("(anonymous_")?.strip_suffix(')')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}
