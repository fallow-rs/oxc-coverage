//! Coverage accumulator for a test runner that instruments files in one
//! process and runs them in many workers.
//!
//! The runner's main process keeps one [`Collector`]. The location maps of an
//! instrumented file stay here, so a worker only writes its hit counters. The
//! path and the hash of the coverage object connect the two.
//!
//! Coverage is added in groups. Files of one group that share an original
//! source merge by location. [`Collector::finish_group`] then adds the group to
//! the total with `istanbul-lib-coverage` merge semantics.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use oxc_coverage_instrument::{
    FileCoverage, InputMapCoverage, InstrumentOptions, InstrumentResult, PositionRemapper,
    RangeEnds, RemapOptions, V8FunctionCoverage, V8ToIstanbulError, V8ToIstanbulOptions,
    instrument, v8_to_istanbul_with_options,
};
use oxc_coverage_source_maps::insert_or_merge_coverage;
use oxc_coverage_types::{
    CoverageMap, Location, Position, UnknownColumns, merge_file_coverage,
    rename_conflicting_functions,
};
use oxc_coverage_v8::merge_script_functions;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::ignored_lines::{IgnoredLines, LineHints};

/// Entries without a mapping are left out, as `istanbul-lib-source-maps` does.
const REMAP_OPTIONS: RemapOptions = RemapOptions::new().with_drop_unmapped(true);

/// The rule that the Istanbul provider of Vitest uses.
const ISTANBUL_RANGE_ENDS: RangeEnds = RangeEnds::Exact;

/// The rule that the V8 provider of Vitest uses.
const V8_RANGE_ENDS: RangeEnds = RangeEnds::ExactInRange;

/// Coverage that the collector cannot read.
#[derive(Debug)]
pub enum CollectorError {
    /// The input is not the expected JSON.
    Json(serde_json::Error),
    /// The counters of a file do not fit the location maps of that file.
    CounterMismatch(String),
}

impl fmt::Display for CollectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "invalid coverage data: {error}"),
            Self::CounterMismatch(path) => {
                write!(f, "the counters for {path} do not match its location maps")
            }
        }
    }
}

impl From<serde_json::Error> for CollectorError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// The hit counters of one file, in ascending id order.
#[derive(Debug, Default, Deserialize)]
struct Counters {
    s: Vec<u64>,
    f: Vec<u64>,
    b: Vec<Vec<u64>>,
}

impl Counters {
    /// Whether both have the same number of counters in each position.
    fn has_size_of(&self, other: &Self) -> bool {
        self.s.len() == other.s.len()
            && self.f.len() == other.f.len()
            && self.b.len() == other.b.len()
            && self.b.iter().zip(&other.b).all(|(arms, other_arms)| arms.len() == other_arms.len())
    }

    fn add(&mut self, other: &Self) {
        add_counts(&mut self.s, &other.s);
        add_counts(&mut self.f, &other.f);
        for (arms, other_arms) in self.b.iter_mut().zip(&other.b) {
            add_counts(arms, other_arms);
        }
    }
}

fn add_counts(target: &mut [u64], other: &[u64]) {
    for (count, other_count) in target.iter_mut().zip(other) {
        *count = count.saturating_add(*other_count);
    }
}

/// What a worker writes for one file.
#[derive(Deserialize)]
struct WorkerFile<'a> {
    #[serde(borrow)]
    hash: Cow<'a, str>,
    #[serde(flatten)]
    counters: Counters,
}

/// The counters of one shape in the current group.
struct GroupCounters {
    counters: Counters,
    /// More than one worker wrote counters. `istanbul-lib-coverage` gives the
    /// functions of a merged file unique names.
    merged: bool,
}

impl From<Counters> for GroupCounters {
    fn from(counters: Counters) -> Self {
        Self { counters, merged: false }
    }
}

/// The location maps of one instrumented file.
#[derive(Debug, Serialize, Deserialize)]
struct Shape {
    hash: String,
    /// Whether the file had an input source map. Such a file is left out when
    /// nothing in it maps to the original source.
    mapped: bool,
    ignored: IgnoredLines,
    coverage: FileCoverage,
}

impl Shape {
    fn zero_counters(&self) -> Counters {
        Counters {
            s: vec![0; self.coverage.s.len()],
            f: vec![0; self.coverage.f.len()],
            b: sorted_ids(&self.coverage.b)
                .into_iter()
                .map(|id| vec![0; self.coverage.b[id].len()])
                .collect(),
        }
    }

    fn with_counters(&self, counters: Counters) -> FileCoverage {
        let mut coverage = self.coverage.clone();
        coverage.s = with_ids(&self.coverage.s, counters.s.into_iter().map(saturate));
        coverage.f = with_ids(&self.coverage.f, counters.f.into_iter().map(saturate));
        coverage.b = with_ids(
            &self.coverage.b,
            counters.b.into_iter().map(|arms| arms.into_iter().map(saturate).collect()),
        );
        coverage
    }
}

fn saturate(count: u64) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The ids of `map` in the order that JavaScript enumerates them.
fn sorted_ids<T>(map: &BTreeMap<String, T>) -> Vec<&String> {
    let mut ids: Vec<&String> = map.keys().collect();
    ids.sort_by_key(|id| id.parse::<u32>().unwrap_or(u32::MAX));
    ids
}

fn with_ids<T, U>(
    ids: &BTreeMap<String, T>,
    values: impl Iterator<Item = U>,
) -> BTreeMap<String, U> {
    sorted_ids(ids).into_iter().cloned().zip(values).collect()
}

const fn empty_file(path: String) -> FileCoverage {
    FileCoverage {
        path,
        statement_map: BTreeMap::new(),
        fn_map: BTreeMap::new(),
        branch_map: BTreeMap::new(),
        s: BTreeMap::new(),
        f: BTreeMap::new(),
        b: BTreeMap::new(),
        b_t: None,
        input_source_map: None,
        x_fallow_function_map: None,
    }
}

fn is_empty(coverage: &FileCoverage) -> bool {
    coverage.statement_map.is_empty()
        && coverage.fn_map.is_empty()
        && coverage.branch_map.is_empty()
}

/// Merged coverage of one original file.
struct Merged {
    coverage: FileCoverage,
    /// The one shape that all of `coverage` comes from. Coverage from the same
    /// shape has the same ids, so its counters add up without a lookup.
    shape: Option<usize>,
}

#[derive(Deserialize)]
struct V8Payload<'a> {
    #[serde(borrow)]
    result: Vec<V8PayloadScript<'a>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct V8PayloadScript<'a> {
    #[serde(borrow)]
    url: Cow<'a, str>,
    /// Parsed only for the scripts that the report includes.
    #[serde(borrow)]
    functions: &'a RawValue,
    #[serde(default)]
    start_offset: u32,
    /// The script ran in a child process, without Vite's transform.
    #[serde(default)]
    is_extended_context: bool,
}

/// The merged V8 coverage of one script.
#[derive(Debug)]
pub struct V8Script {
    /// The file that the runner resolved the script URL to.
    pub path: String,
    /// The script ran in a child process, without Vite's transform.
    pub is_extended_context: bool,
    start_offset: u32,
    functions: Vec<V8FunctionCoverage>,
}

/// See the [module documentation](self).
#[derive(Default)]
pub struct Collector {
    shapes: Vec<Shape>,
    shapes_by_path: FxHashMap<String, Vec<usize>>,
    /// Counters of the current group, by shape.
    counters: BTreeMap<usize, GroupCounters>,
    /// Converted V8 coverage of the current group.
    converted: CoverageMap,
    scripts: Vec<V8Script>,
    /// Position in `scripts` by URL and context. `None` is a script that the
    /// report leaves out.
    script_index: FxHashMap<(String, bool), Option<usize>>,
    total: BTreeMap<String, Merged>,
}

impl Collector {
    /// Instrument a file and keep its location maps.
    ///
    /// The input source map in `options` is composed into the coverage when it
    /// maps to `filename` alone. Another result, such as a Vue sub-module that
    /// maps to its `.vue` file, would share a runtime coverage key with another
    /// module. Such a file keeps `filename` as its key and is remapped in
    /// [`Collector::finish_group`].
    ///
    /// # Errors
    ///
    /// Returns the error of the instrumenter.
    pub fn instrument(
        &mut self,
        source: &str,
        filename: &str,
        options: &mut InstrumentOptions,
    ) -> Result<(InstrumentResult, usize), oxc_coverage_instrument::InstrumentError> {
        if let Some(input) = &mut options.input_source_map {
            input.coverage = InputMapCoverage::Compose { range_ends: ISTANBUL_RANGE_ENDS };
            // `take_total` resolves the range ends, because the merge of two
            // versions of a file compares the unresolved ends.
            input.unresolved_ends = true;
        }
        let mut result = instrument(source, filename, options)?;
        if result.coverage_map.path != filename
            && let Some(input) = &mut options.input_source_map
        {
            input.coverage = InputMapCoverage::Embed;
            result = instrument(source, filename, options)?;
        }
        let shape = self.add_shape(Shape {
            hash: result.coverage_hash.clone(),
            mapped: options.input_source_map.is_some(),
            ignored: options
                .input_source_map
                .as_ref()
                .map_or_else(IgnoredLines::default, |input| {
                    IgnoredLines::in_source_map(&input.json, LineHints::Istanbul)
                }),
            // The caller uses only the code.
            coverage: std::mem::replace(&mut result.coverage_map, empty_file(String::new())),
        });
        Ok((result, shape))
    }

    fn add_shape(&mut self, shape: Shape) -> usize {
        let candidates = self.shapes_by_path.entry(shape.coverage.path.clone()).or_default();
        if let Some(&known) = candidates.iter().find(|&&id| self.shapes[id].hash == shape.hash) {
            // The hash does not cover the comments of the original source. A
            // rerun can have other ignore comments around the same code.
            self.shapes[known] = shape;
            return known;
        }
        let id = self.shapes.len();
        candidates.push(id);
        self.shapes.push(shape);
        id
    }

    /// The location maps of `shape` as JSON for [`Collector::import_shape`].
    ///
    /// # Errors
    ///
    /// Returns an error when the shape cannot be written as JSON.
    pub fn export_shape(&self, shape: usize) -> Result<Option<String>, CollectorError> {
        Ok(self.shapes.get(shape).map(serde_json::to_string).transpose()?)
    }

    /// Add location maps that another process exported.
    ///
    /// # Errors
    ///
    /// Returns an error when `json` is not an exported shape.
    pub fn import_shape(&mut self, json: &str) -> Result<usize, CollectorError> {
        Ok(self.add_shape(serde_json::from_str(json)?))
    }

    /// Add the counters that one worker wrote. Returns the paths of the files
    /// whose location maps are not known.
    ///
    /// # Errors
    ///
    /// Returns an error when `data` is not counter JSON, or when the counters
    /// of a file do not fit its location maps.
    pub fn add_counters(&mut self, data: &[u8]) -> Result<Vec<String>, CollectorError> {
        let files: BTreeMap<Cow<'_, str>, WorkerFile<'_>> = serde_json::from_slice(data)?;
        let mut unknown = Vec::new();
        for (path, file) in files {
            let shape = self
                .shapes_by_path
                .get(path.as_ref())
                .and_then(|ids| ids.iter().find(|&&id| self.shapes[id].hash == file.hash));
            let Some(&shape) = shape else {
                unknown.push(path.into_owned());
                continue;
            };
            // The counters of an earlier worker have the size of the shape, and
            // the comparison with them needs no sort of the branch ids.
            let fits = self.counters.get(&shape).map_or_else(
                || file.counters.has_size_of(&self.shapes[shape].zero_counters()),
                |known| file.counters.has_size_of(&known.counters),
            );
            if !fits {
                return Err(CollectorError::CounterMismatch(path.into_owned()));
            }
            self.counters
                .entry(shape)
                .and_modify(|known| {
                    known.counters.add(&file.counters);
                    known.merged = true;
                })
                .or_insert_with(|| file.counters.into());
        }
        Ok(unknown)
    }

    /// Add a file that no test loaded, with every counter at zero.
    pub fn add_untested(&mut self, shape: usize) {
        if let Some(known) = self.shapes.get(shape) {
            self.counters.entry(shape).or_insert_with(|| known.zero_counters().into());
        }
    }

    /// Add the V8 coverage that one worker wrote. `resolve` gives the file of a
    /// script URL, or `None` for a script that the report leaves out. It runs
    /// one time for each URL.
    ///
    /// # Errors
    ///
    /// Returns an error when `data` is not V8 coverage JSON, or the error of
    /// `resolve`.
    pub fn add_v8<E: From<CollectorError>>(
        &mut self,
        data: &[u8],
        mut resolve: impl FnMut(&str) -> Result<Option<String>, E>,
    ) -> Result<(), E> {
        let payload: V8Payload<'_> = serde_json::from_slice(data).map_err(CollectorError::Json)?;
        for script in payload.result {
            let key = (script.url.into_owned(), script.is_extended_context);
            let index = if let Some(index) = self.script_index.get(&key) {
                *index
            } else {
                let index = resolve(&key.0)?.map(|path| {
                    self.scripts.push(V8Script {
                        path,
                        is_extended_context: script.is_extended_context,
                        start_offset: 0,
                        functions: Vec::new(),
                    });
                    self.scripts.len() - 1
                });
                self.script_index.insert(key, index);
                index
            };
            let Some(index) = index else { continue };
            let functions: Vec<V8FunctionCoverage> =
                serde_json::from_str(script.functions.get()).map_err(CollectorError::Json)?;
            let merged = &mut self.scripts[index];
            merged.functions = if merged.functions.is_empty() {
                merge_script_functions(&[&functions])
            } else {
                merge_script_functions(&[&merged.functions, &functions])
            };
            if merged.start_offset == 0 {
                merged.start_offset = script.start_offset;
            }
        }
        Ok(())
    }

    /// The V8 scripts of the current group. The position of a script is its id
    /// for [`Collector::convert_v8_script`].
    pub fn v8_scripts(&self) -> &[V8Script] {
        &self.scripts
    }

    /// Convert the V8 coverage of a script to Istanbul coverage. `source` is
    /// the code that V8 ran and `source_map` maps it to the original source.
    ///
    /// # Errors
    ///
    /// Returns an error when `source` cannot be parsed.
    pub fn convert_v8_script(
        &mut self,
        script: usize,
        source: &str,
        source_map: Option<&str>,
        options: &V8ToIstanbulOptions,
    ) -> Result<(), V8ToIstanbulError> {
        let Some(script) = self.scripts.get(script) else {
            return Ok(());
        };
        let options = options
            .clone()
            .with_wrapper_length_utf16(script.start_offset)
            .with_if_body_location(true);
        let coverage =
            v8_to_istanbul_with_options(source, &script.path, &script.functions, &options)?;
        self.add_converted(coverage, source, source_map);
        Ok(())
    }

    /// Add a file that no test loaded, from the code that V8 would run.
    ///
    /// # Errors
    ///
    /// Returns an error when `source` cannot be parsed.
    pub fn add_untested_v8(
        &mut self,
        source: &str,
        path: &str,
        source_map: Option<&str>,
        options: &V8ToIstanbulOptions,
    ) -> Result<(), V8ToIstanbulError> {
        let options = options.clone().with_if_body_location(true);
        let coverage = v8_to_istanbul_with_options(source, path, &[], &options)?;
        self.add_converted(coverage, source, source_map);
        Ok(())
    }

    fn add_converted(
        &mut self,
        mut coverage: FileCoverage,
        source: &str,
        source_map: Option<&str>,
    ) {
        remove_ignored_ifs(&mut coverage);
        let path = coverage.path.clone();
        let ignored = source_map.map_or_else(
            || IgnoredLines::in_file(&path, source, LineHints::V8),
            |map| IgnoredLines::in_source_map(map, LineHints::V8),
        );
        let remapper = source_map.and_then(|map| remapper(map, V8_RANGE_ENDS));
        keep_paths_with_a_location(&mut coverage, |location| match &remapper {
            None => !ignored.contains(&path, location.start.line),
            Some(remapper) => remapper
                .mapped_start(location, &path)
                .is_some_and(|(path, line)| !ignored.contains(&path, line)),
        });
        if source_map.is_none() {
            // `ast-v8-to-istanbul` has a source map for each file. For a file
            // without one, it makes a map with one segment for each token.
            coverage.mark_line_ends(source);
        }
        let mut files = remap(coverage, remapper.as_ref());
        if files.is_empty() {
            // The file ran, but nothing in it counts, such as a file with only
            // re-exports. The entry keeps it out of the untested files.
            files.push(empty_file(path));
        }
        for mut file in files {
            ignored.remove_from(&mut file);
            // `ast-v8-to-istanbul` gives the functions of a script unique names.
            rename_conflicting_functions(&mut file.fn_map);
            if let Some(known) = self.converted.get_mut(&file.path) {
                merge_file_coverage(known, &file, UnknownColumns::Infinity);
            } else {
                self.converted.insert(file.path.clone(), file);
            }
        }
    }

    /// Resolve the current group to original sources and add it to the total.
    pub fn finish_group(&mut self) {
        self.scripts.clear();
        self.script_index.clear();
        let mut files = std::mem::take(&mut self.converted);
        let mut shape_of: FxHashMap<String, usize> = FxHashMap::default();
        for (id, GroupCounters { counters, merged }) in std::mem::take(&mut self.counters) {
            let shape = &self.shapes[id];
            let mut coverage = shape.with_counters(counters);
            let embedded = coverage.input_source_map.is_some();
            if !embedded {
                if shape.mapped && is_empty(&coverage) {
                    continue;
                }
                // Before the rename: an ignored function takes no name.
                shape.ignored.remove_from(&mut coverage);
            }
            if merged {
                rename_conflicting_functions(&mut coverage.fn_map);
            }
            if embedded {
                let remapper = coverage
                    .input_source_map
                    .take()
                    .and_then(|map| remapper(&map.to_string(), ISTANBUL_RANGE_ENDS));
                for mut file in remap(coverage, remapper.as_ref()) {
                    shape.ignored.remove_from(&mut file);
                    shape_of.remove(&file.path);
                    insert_or_merge_coverage(&mut files, file);
                }
            } else {
                if files.contains_key(&coverage.path) {
                    shape_of.remove(&coverage.path);
                } else {
                    shape_of.insert(coverage.path.clone(), id);
                }
                insert_or_merge_coverage(&mut files, coverage);
            }
        }
        for (path, coverage) in files {
            let shape = shape_of.get(&path).copied();
            self.add_to_total(path, coverage, shape);
        }
    }

    fn add_to_total(&mut self, path: String, coverage: FileCoverage, shape: Option<usize>) {
        let Some(merged) = self.total.get_mut(&path) else {
            self.total.insert(path, Merged { coverage, shape });
            return;
        };
        if shape.is_some() && merged.shape == shape {
            add_same_ids(&mut merged.coverage, &coverage);
            rename_conflicting_functions(&mut merged.coverage.fn_map);
        } else {
            merge_file_coverage(&mut merged.coverage, &coverage, UnknownColumns::Infinity);
            merged.shape = None;
        }
    }

    /// The original files in the total.
    pub fn files(&self) -> Vec<String> {
        self.total.keys().cloned().collect()
    }

    /// Take the total, limited to `files`, and start a new one. The location
    /// maps stay, because a rerun can use modules that were not transformed
    /// again.
    pub fn take_total(&mut self, files: &[String]) -> CoverageMap {
        let mut total = std::mem::take(&mut self.total);
        files
            .iter()
            .filter_map(|path| total.remove_entry(path))
            .map(|(path, Merged { mut coverage, .. })| {
                coverage.resolve_ends();
                (path, coverage)
            })
            .collect()
    }

    /// Drop all counters and keep the location maps.
    pub fn reset(&mut self) {
        self.counters.clear();
        self.converted.clear();
        self.scripts.clear();
        self.script_index.clear();
        self.total.clear();
    }
}

/// Remove an `if` with an `ignore if` comment, as `@vitest/coverage-v8` does,
/// also when it has an `else`. The comment removes the first path, which has
/// the location of the `if`, so the path that is left has another location.
fn remove_ignored_ifs(coverage: &mut FileCoverage) {
    coverage.branch_map.retain(|_, branch| {
        !(branch.branch_type == "if"
            && matches!(&branch.locations[..], [arm] if start_of(arm) != start_of(&branch.loc)))
    });
    coverage.prune_orphan_counters();
}

const fn start_of(location: &Location) -> (u32, u32) {
    (location.start.line, location.start.column)
}

/// Give each `if` the paths that `ast-v8-to-istanbul` gives it. The body of the
/// `if` is the location of the first path.
///
/// A path without a location is lost, but the implicit `else` always stays. The
/// first path that is left has the location of the `if`, and the first count is
/// always that of the body.
///
/// The implicit `else` gets no location. With one, a merge does not join two
/// versions of an `if`, because the location maps to different positions.
fn keep_paths_with_a_location(
    coverage: &mut FileCoverage,
    has_location: impl Fn(&Location) -> bool,
) {
    let hits = &mut coverage.b;
    coverage.branch_map.retain(|id, branch| {
        if branch.branch_type != "if" {
            return true;
        }
        let [body, other] = &mut branch.locations[..] else {
            return true;
        };
        let mut paths = usize::from(has_location(body));
        body.clone_from(&branch.loc);
        if is_empty_range(other) {
            let unknown = || Position { line: 0, column: 0 };
            *other = Location { start: unknown(), end: unknown() };
            paths += 1;
        } else if has_location(other) {
            paths += 1;
        }
        branch.locations.truncate(paths);
        if let Some(counts) = hits.get_mut(id) {
            counts.truncate(paths);
        }
        paths > 0
    });
    coverage.prune_orphan_counters();
}

fn is_empty_range(location: &Location) -> bool {
    (location.start.line, location.start.column) == (location.end.line, location.end.column)
}

fn remapper(source_map: &str, range_ends: RangeEnds) -> Option<PositionRemapper> {
    let remapper = PositionRemapper::from_json(source_map)?;
    Some(remapper.with_range_ends(range_ends).with_unresolved_ends(true))
}

/// Map `coverage` to its original files. Without a usable map the file stays as
/// it is.
fn remap(coverage: FileCoverage, remapper: Option<&PositionRemapper>) -> Vec<FileCoverage> {
    remapper
        .and_then(|remapper| remapper.remap_coverage_to_map(&coverage, REMAP_OPTIONS))
        .map_or_else(|| vec![coverage], |files| files.into_values().collect())
}

fn add_same_ids(target: &mut FileCoverage, other: &FileCoverage) {
    let add = |target: &mut u32, other: &u32| *target = target.saturating_add(*other);
    target.s.values_mut().zip(other.s.values()).for_each(|(a, b)| add(a, b));
    target.f.values_mut().zip(other.f.values()).for_each(|(a, b)| add(a, b));
    for (arms, other_arms) in target.b.values_mut().zip(other.b.values()) {
        arms.iter_mut().zip(other_arms).for_each(|(a, b)| add(a, b));
    }
}

#[cfg(test)]
mod tests {
    use oxc_coverage_instrument::InputSourceMap;

    use super::*;

    const PATH: &str = "/app/a.js";

    fn collector_with(source: &str) -> (Collector, String) {
        let mut collector = Collector::default();
        let (result, _) = collector
            .instrument(source, PATH, &mut InstrumentOptions::default())
            .expect("the source is valid");
        (collector, result.coverage_hash)
    }

    fn payload(hash: &str, statements: &str) -> Vec<u8> {
        format!(r#"{{"{PATH}":{{"hash":"{hash}","s":{statements},"f":[],"b":[]}}}}"#).into_bytes()
    }

    #[test]
    fn counters_of_workers_add_up_in_id_order() {
        let source = "a();".repeat(11);
        let (mut collector, hash) = collector_with(&source);
        let counters = payload(&hash, "[0,1,2,3,4,5,6,7,8,9,10]");
        for _ in 0..2 {
            assert_eq!(collector.add_counters(&counters).expect("valid"), Vec::<String>::new());
        }
        collector.finish_group();

        let total = collector.take_total(&collector.files());
        for id in 0..11_u32 {
            assert_eq!(total[PATH].s[&id.to_string()], id * 2);
        }
    }

    #[test]
    fn counters_need_the_location_maps_they_came_from() {
        let (mut collector, hash) = collector_with("a();");
        assert_eq!(collector.add_counters(&payload("other", "[1]")).expect("valid"), [PATH]);
        assert!(matches!(
            collector.add_counters(&payload(&hash, "[1,1]")),
            Err(CollectorError::CounterMismatch(_))
        ));
    }

    /// The merge pairs the arms by position, so a missing arm loses the counts
    /// of every other worker for that arm.
    #[test]
    fn counters_need_a_count_for_each_branch_arm() {
        for arms in ["[[1]]", "[[1,2,3]]", "[[]]"] {
            let (mut collector, hash) = collector_with("a ? b : c;");
            let data = format!(r#"{{"{PATH}":{{"hash":"{hash}","s":[1],"f":[],"b":{arms}}}}}"#);
            assert!(
                matches!(
                    collector.add_counters(data.as_bytes()),
                    Err(CollectorError::CounterMismatch(_))
                ),
                "{arms}"
            );
        }
    }

    #[test]
    fn exported_location_maps_accept_counters_in_another_collector() {
        let (collector, hash) = collector_with("a();");
        let exported = collector.export_shape(0).expect("valid").expect("the shape exists");

        let mut other = Collector::default();
        other.import_shape(&exported).expect("the export is valid");
        let unknown = other.add_counters(&payload(&hash, "[3]")).expect("valid");
        assert_eq!(unknown, Vec::<String>::new());
        other.finish_group();
        assert_eq!(other.take_total(&[PATH.to_string()])[PATH].s["0"], 3);
    }

    #[test]
    fn a_rerun_uses_the_new_ignore_comments_of_the_original_source() {
        let mut collector = Collector::default();
        let mut statements = |comment: &str| {
            let map = serde_json::json!({
                "version": 3,
                "names": [],
                "sources": [PATH],
                "sourcesContent": [format!("a();\n{comment}\nb();")],
                "mappings": "AAAA;AAEA",
            });
            let mut options = InstrumentOptions::default()
                .with_input_source_map(Some(InputSourceMap::new(map.to_string())));
            let (_, shape) = collector
                .instrument("a();\nb();", PATH, &mut options)
                .expect("the source is valid");
            collector.add_untested(shape);
            collector.finish_group();
            collector.take_total(&[PATH.to_string()])[PATH].s.len()
        };
        assert_eq!(statements("// a comment"), 2);
        assert_eq!(statements("/* istanbul ignore start */"), 1);
        assert_eq!(statements("// a comment"), 2);
    }

    #[test]
    fn v8_scripts_merge_over_workers_and_resolve_once() {
        let source = "function f() { return 1 }\nf();";
        let data = format!(
            r#"{{"result":[{{"url":"file://{PATH}","startOffset":0,"functions":[
                {{"functionName":"","isBlockCoverage":true,
                  "ranges":[{{"startOffset":0,"endOffset":{},"count":1}}]}},
                {{"functionName":"f","isBlockCoverage":true,
                  "ranges":[{{"startOffset":0,"endOffset":25,"count":2}}]}}
            ]}}]}}"#,
            source.len()
        );
        let mut collector = Collector::default();
        let mut calls = 0;
        for _ in 0..2 {
            collector
                .add_v8::<CollectorError>(data.as_bytes(), |_| {
                    calls += 1;
                    Ok(Some(PATH.to_string()))
                })
                .expect("the data is valid");
        }
        assert_eq!(calls, 1);

        collector
            .convert_v8_script(0, source, None, &V8ToIstanbulOptions::default())
            .expect("the source is valid");
        collector.finish_group();
        assert_eq!(collector.take_total(&[PATH.to_string()])[PATH].f["0"], 4);
    }

    /// Vite does not map each token of an SSR module. The end of the second
    /// statement has no mapping, and the mapping on the line before it belongs
    /// to a different statement.
    #[test]
    fn an_untested_v8_statement_without_a_mapped_end_is_left_out() {
        let map = serde_json::json!({
            "version": 3,
            "names": [],
            "sources": [PATH],
            "sourcesContent": ["a();\nb();"],
            "mappings": "AAAA;EACA,C",
        });
        let mut collector = Collector::default();
        collector
            .add_untested_v8(
                "a();\nb(c);",
                PATH,
                Some(&map.to_string()),
                &V8ToIstanbulOptions::default(),
            )
            .expect("the source is valid");
        collector.finish_group();
        let file = &collector.take_total(&[PATH.to_string()])[PATH];
        let lines: Vec<_> =
            file.statement_map.values().map(|loc| (loc.start.line, loc.end.line)).collect();
        assert_eq!(lines, [(1, 1)]);
    }
    /// A file can run in a test, as code that Vite compiled, and in a child
    /// process, as it is. An empty range maps to another position in each, so
    /// a location of the implicit `else` gives two branches for one `if`.
    #[test]
    fn an_if_without_an_else_is_one_branch_with_and_without_a_source_map() {
        let source = "if (a) b();";
        let map = serde_json::json!({
            "version": 3,
            "names": [],
            "sources": [PATH],
            "sourcesContent": [source],
            "mappings": "AAAA,OAAO",
        })
        .to_string();
        let mut collector = Collector::default();
        for source_map in [Some(map.as_str()), None] {
            collector
                .add_untested_v8(source, PATH, source_map, &V8ToIstanbulOptions::default())
                .expect("the source is valid");
        }
        collector.finish_group();
        let file = &collector.take_total(&[PATH.to_string()])[PATH];
        assert_eq!(file.b, BTreeMap::from([("0".to_string(), vec![0, 0])]));
    }

    /// The counts of each `if` of a file that no test loaded.
    fn paths_of_ifs(source: &str, source_map: Option<&str>) -> Vec<Vec<u32>> {
        let mut collector = Collector::default();
        collector
            .add_untested_v8(source, PATH, source_map, &V8ToIstanbulOptions::default())
            .expect("the source is valid");
        collector.finish_group();
        let mut total = collector.take_total(&[PATH.to_string()]);
        total.remove(PATH).map_or_else(Vec::new, |file| file.b.into_values().collect())
    }

    /// `ast-v8-to-istanbul` removes a path of an `if` when the body of the `if`
    /// has no position in the original source.
    #[test]
    fn the_paths_of_an_if_depend_on_a_mapped_body() {
        for (source, mappings, paths) in [
            ("if (a) { b();\n}", "AAAA,OAAO,EAAE;A", vec![vec![0, 0]]),
            ("if (a)\n{ b(); }", "AAAA;AACA,C", vec![vec![0]]),
            ("if (a) b(); else c();", "AAAA,O,IAAW,MAAM", vec![vec![0]]),
        ] {
            let map = map_to(source, mappings);
            assert_eq!(paths_of_ifs(source, Some(&map)), paths, "{source}");
        }
    }

    /// A body in a different original file does not remove the `if`.
    #[test]
    fn an_if_with_a_body_from_another_file_keeps_its_paths() {
        let map = serde_json::json!({
            "version": 3,
            "names": [],
            "sources": [PATH, "/app/other.ts"],
            "sourcesContent": ["if (a) { b(); }", "{}"],
            "mappings": "AAAA,OCAA,EDAS,KAAK",
        });
        assert_eq!(paths_of_ifs("if (a) { b(); }", Some(&map.to_string())), [[0, 0]]);
    }

    /// The remap joins the two `if` statements, because they have the same
    /// position and one path. The `else` of the first one is on an ignored line.
    #[test]
    fn an_ignored_else_is_removed_before_the_remap_joins_branches() {
        let map = map_to("if (a) b();\n/* v8 ignore start */", "AAAA,iBACA,KADA,OACA");
        assert_eq!(paths_of_ifs("if (a) b(); else c(); if (d) b();", Some(&map)), [[0]]);
    }

    /// Only the line on which the body starts can remove a path.
    #[test]
    fn an_ignored_end_of_a_body_keeps_the_implicit_else() {
        let source = "if (a) {\n/* v8 ignore start */\nb();\n}\n/* v8 ignore stop */";
        assert_eq!(paths_of_ifs(source, None), [[0, 0]]);
    }

    /// `ast-v8-to-istanbul` drops the path of an ignored body.
    #[test]
    fn an_if_with_an_ignored_body_has_one_path_in_v8_coverage() {
        let source = "if (a)\n/* v8 ignore start */\nb();\n/* v8 ignore stop */";
        let mut collector = Collector::default();
        collector
            .add_untested_v8(source, PATH, None, &V8ToIstanbulOptions::default())
            .expect("the source is valid");
        collector.finish_group();
        let file = &collector.take_total(&[PATH.to_string()])[PATH];
        assert_eq!(file.b["0"], [0]);
        assert_eq!(file.branch_map["0"].branch_type, "if");
    }

    /// Two functions with one name, and the names of `total` in source order.
    const SAME_NAMES: &str = "function a() { function f() {} }\nfunction b() { function f() {} }";

    fn function_names(collector: &mut Collector) -> Vec<String> {
        collector.finish_group();
        let total = collector.take_total(&[PATH.to_string()]);
        let functions = &total[PATH].fn_map;
        sorted_ids(functions).into_iter().map(|id| functions[id].name.clone()).collect()
    }

    /// An LCOV report finds the count of a function by its name.
    #[test]
    fn merged_counters_keep_function_names_apart() {
        let (mut collector, hash) = collector_with(SAME_NAMES);
        let data = format!(r#"{{"{PATH}":{{"hash":"{hash}","s":[],"f":[1,1,0,0],"b":[]}}}}"#);
        let add = |collector: &mut Collector| {
            collector.add_counters(data.as_bytes()).expect("the counters fit");
        };

        add(&mut collector);
        assert_eq!(function_names(&mut collector), ["a", "f", "b", "f"], "one worker, no merge");

        add(&mut collector);
        add(&mut collector);
        assert_eq!(function_names(&mut collector), ["a", "f", "b", "f_2"], "two workers");

        add(&mut collector);
        collector.finish_group();
        add(&mut collector);
        assert_eq!(function_names(&mut collector), ["a", "f", "b", "f_2"], "two groups");
    }

    #[test]
    fn converted_v8_coverage_keeps_function_names_apart() {
        let mut collector = Collector::default();
        let add = |collector: &mut Collector, source: &str| {
            collector
                .add_untested_v8(source, PATH, None, &V8ToIstanbulOptions::default())
                .expect("the source is valid");
        };
        add(&mut collector, SAME_NAMES);
        assert_eq!(function_names(&mut collector), ["a", "f", "b", "f_2"], "one script");

        // The names of a script are unique before the scripts are merged.
        add(&mut collector, "function f() {}\nfunction f() {}");
        add(&mut collector, "\n\nfunction f() {}\nfunction f() {}");
        assert_eq!(function_names(&mut collector), ["f", "f_2", "f_3", "f_2_2"], "two scripts");
    }

    #[test]
    fn an_ignored_if_has_no_branch_in_v8_coverage() {
        let source = "/* v8 ignore if */\nif (a) b(); else c();\n\
                      /* v8 ignore if */\nif (a) b();\n\
                      /* v8 ignore else */\nif (a) b(); else c();";
        let mut collector = Collector::default();
        collector
            .add_untested_v8(source, PATH, None, &V8ToIstanbulOptions::default())
            .expect("the source is valid");
        collector.finish_group();
        let file = &collector.take_total(&[PATH.to_string()])[PATH];
        let lines: Vec<_> = file.branch_map.values().map(|branch| branch.line).collect();
        assert_eq!(lines, [6]);
    }

    /// The code and the mappings of a transform of a file.
    type Transform = (&'static str, &'static str);

    /// Two transforms of the line `one(); two();`. The range of `one()` ends at a
    /// token at column 13. The range of `two()` ends without a next token, so at
    /// the end of the line, which is also column 13.
    const ONE_AND_TWO: [Transform; 2] = [("one();", "AAAA,MAAa"), ("two();", "AAAO")];

    fn map_to(original: &str, mappings: &str) -> String {
        serde_json::json!({
            "version": 3,
            "names": [],
            "sources": [PATH],
            "sourcesContent": [original],
            "mappings": mappings,
        })
        .to_string()
    }

    fn statement_hits(collector: &mut Collector) -> Vec<([u32; 4], u32)> {
        let file = &collector.take_total(&[PATH.to_string()])[PATH];
        file.statement_map
            .iter()
            .map(|(id, Location { start, end })| {
                ([start.line, start.column, end.line, end.column], file.s[id])
            })
            .collect()
    }

    /// The first transform runs five times, and the second one does not run.
    fn merged_transforms(original: &str, transforms: [Transform; 2]) -> Vec<([u32; 4], u32)> {
        let mut collector = Collector::default();
        for ((source, mappings), hits) in transforms.into_iter().zip([5, 0]) {
            let mut options = InstrumentOptions::default()
                .with_input_source_map(Some(InputSourceMap::new(map_to(original, mappings))));
            let (result, _) =
                collector.instrument(source, PATH, &mut options).expect("the source is valid");
            collector
                .add_counters(&payload(&result.coverage_hash, &format!("[{hits}]")))
                .expect("the counters fit");
            collector.finish_group();
        }
        statement_hits(&mut collector)
    }

    /// The merge gives an entry the hits of the entry around it. In Vitest, the
    /// end of the line is `Infinity`, so `one()` is not around `two()`.
    #[test]
    fn a_range_to_the_end_of_the_line_is_not_inside_another_range() {
        assert_eq!(
            merged_transforms("one(); two();", ONE_AND_TWO),
            [([1, 0, 1, 13], 5), ([1, 7, 1, 13], 0)]
        );
    }

    /// The map of a Vue template can give a range that ends before its start, and
    /// an empty range without a next token. In Vitest, that empty range has an end
    /// of `null`, so it is not around another range.
    #[test]
    fn an_empty_range_without_a_next_token_is_not_around_another_range() {
        let transforms = [("empty();", "AACM,IAAN"), ("back();", "AAEA,EAFA")];
        assert_eq!(
            merged_transforms("a();\nbcdef();\ng();", transforms),
            [([2, 6, 2, 6], 5), ([3, 0, 1, 4], 0)]
        );
    }

    #[test]
    fn a_v8_range_to_the_end_of_the_line_is_not_inside_another_range() {
        let mut collector = Collector::default();
        for ((source, mappings), count) in ONE_AND_TWO.into_iter().zip([5, 0]) {
            let data = serde_json::json!({ "result": [{
                "url": PATH,
                "functions": [{
                    "functionName": "",
                    "isBlockCoverage": true,
                    "ranges": [{ "startOffset": 0, "endOffset": source.len(), "count": count }],
                }],
            }] });
            collector
                .add_v8::<CollectorError>(data.to_string().as_bytes(), |url| Ok(Some(url.into())))
                .expect("the payload is valid");
            collector
                .convert_v8_script(
                    0,
                    source,
                    Some(&map_to("one(); two();", mappings)),
                    &V8ToIstanbulOptions::default(),
                )
                .expect("the source is valid");
            collector.finish_group();
        }
        assert_eq!(statement_hits(&mut collector), [([1, 0, 1, 13], 5), ([1, 7, 1, 13], 0)]);
    }
}
