//! Joins the wall-time store to the functions the report shows.

use std::collections::BTreeMap;

use oxc_coverage_report::{CoverageMap, NodeKind, ReportNode};
use oxc_coverage_source_maps::{RemapOptions, SourceMaps, remap_coverage_to_map};
use oxc_coverage_types::{FileCoverage, FnEntry, Location};

use super::store::{BUCKETS, FileWallTime, FunctionWallTime, WallTimeStore};

/// Sampled functions keyed by the `path` of the report file that shows them.
pub struct WallTimeIndex {
    files: BTreeMap<String, Vec<FunctionTiming>>,
}

/// The samples of one function in the report.
pub(super) struct FunctionTiming {
    pub(super) name: String,
    /// 1-based line, or `0` when the coverage map has no position.
    pub(super) line: u32,
    /// Smallest and largest sampling stride among the merged entries.
    pub(super) sample_every: (u32, u32),
    pub(super) samples: u64,
    pub(super) total_ms: f64,
    pub(super) self_ms: f64,
    pub(super) max_ms: f64,
    /// [`None`] when at least one merged entry recorded no histogram.
    pub(super) buckets: Option<[u64; BUCKETS]>,
}

impl WallTimeIndex {
    /// Join `store` to `report_map`, which is `coverage_map` after the
    /// source-map remap. Returns [`None`] when no sample matches a function,
    /// so the caller renders a standard report.
    pub fn build(
        store: &WallTimeStore,
        coverage_map: &CoverageMap,
        report_map: &CoverageMap,
    ) -> Option<Self> {
        let mut functions = ReportFunctions { report_map, ids_by_decl: BTreeMap::new() };
        let mut joined: BTreeMap<(&str, &str), FunctionTiming> = BTreeMap::new();
        for (path, timed) in &store.files {
            let Some(coverage) = coverage_map.get(path) else { continue };
            let sampled: Vec<(&str, &FunctionWallTime)> = timed
                .f
                .iter()
                .filter(|(id, stats)| stats.samples > 0 && coverage.fn_map.contains_key(*id))
                .map(|(id, stats)| (id.as_str(), stats))
                .collect();
            if sampled.is_empty() {
                continue;
            }
            let placements = Placements::of(path, coverage, &sampled);
            for (id, stats) in sampled {
                let Some((path, decl)) = placements.get(id) else { continue };
                let Some((file, report_id, entry)) = functions.find(path, id, decl) else {
                    continue;
                };
                let timing = FunctionTiming::new(entry, timed, stats);
                joined
                    .entry((file.path.as_str(), report_id))
                    .and_modify(|existing| existing.merge(&timing))
                    .or_insert(timing);
            }
        }

        let mut files: BTreeMap<String, Vec<FunctionTiming>> = BTreeMap::new();
        for ((path, _), timing) in joined {
            files.entry(path.to_owned()).or_default().push(timing);
        }
        (!files.is_empty()).then_some(Self { files })
    }

    /// Sampled functions of the report file at `path`.
    pub(super) fn file(&self, path: &str) -> &[FunctionTiming] {
        self.files.get(path).map(Vec::as_slice).unwrap_or_default()
    }

    /// Lines that the section of the report file at `path` links to.
    pub fn lines(&self, path: &str) -> impl Iterator<Item = u32> {
        self.file(path).iter().map(|timing| timing.line).filter(|&line| line > 0)
    }

    /// Every sampled function below `node`, with the file node that owns it.
    pub(super) fn below<'a>(
        &'a self,
        node: &'a ReportNode,
    ) -> Vec<(&'a ReportNode, &'a FunctionTiming)> {
        match &node.kind {
            NodeKind::Folder { children } => {
                children.iter().flat_map(|child| self.below(child)).collect()
            }
            NodeKind::File { coverage } => {
                self.file(&coverage.path).iter().map(|timing| (node, timing)).collect()
            }
        }
    }
}

impl FunctionTiming {
    fn new(entry: &FnEntry, file: &FileWallTime, stats: &FunctionWallTime) -> Self {
        // `entry.line` is the line of the body after a remap, which a long
        // parameter list puts below the name.
        let line = if entry.decl.start.line > 0 { entry.decl.start.line } else { entry.line };
        let stride = file.sample_every.max(1);
        Self {
            name: entry.name.clone(),
            line,
            sample_every: (stride, stride),
            samples: stats.samples,
            total_ms: stats.total_ms.max(0.0),
            self_ms: stats.self_ms.max(0.0),
            max_ms: stats.max_total_ms.max(0.0),
            buckets: stats.buckets(),
        }
    }

    fn merge(&mut self, other: &Self) {
        self.sample_every = (
            self.sample_every.0.min(other.sample_every.0),
            self.sample_every.1.max(other.sample_every.1),
        );
        self.samples = self.samples.saturating_add(other.samples);
        self.total_ms += other.total_ms;
        self.self_ms += other.self_ms;
        self.max_ms = self.max_ms.max(other.max_ms);
        self.buckets = match (self.buckets, other.buckets) {
            (Some(mut left), Some(right)) => {
                for (slot, count) in left.iter_mut().zip(right) {
                    *slot = slot.saturating_add(count);
                }
                Some(left)
            }
            _ => None,
        };
    }
}

/// Where the source-map remap puts the sampled functions of one collected
/// file: a report path and a declaration span per `fnMap` id.
struct Placements(BTreeMap<String, (String, Location)>);

impl Placements {
    fn of(path: &str, coverage: &FileCoverage, sampled: &[(&str, &FunctionWallTime)]) -> Self {
        if coverage.input_source_map.is_none() {
            return Self::in_place(path, coverage, sampled);
        }
        let mut placed = BTreeMap::new();
        let mut left: Vec<&str> = sampled.iter().map(|(id, _)| *id).collect();
        // The remap folds functions with one declaration span and keeps only
        // the first name, so each pass places one function of every fold. A
        // pass that places none leaves functions without an original position.
        while !left.is_empty() {
            let Some(pass) = Self::remap(coverage, &left) else {
                return Self::in_place(path, coverage, sampled);
            };
            if pass.is_empty() {
                break;
            }
            placed.extend(pass);
            left.retain(|id| !placed.contains_key(*id));
        }
        Self(placed)
    }

    /// Placements of a file that the report shows as collected.
    fn in_place(
        path: &str,
        coverage: &FileCoverage,
        sampled: &[(&str, &FunctionWallTime)],
    ) -> Self {
        Self(
            sampled
                .iter()
                .map(|&(id, _)| {
                    (id.to_owned(), (path.to_owned(), coverage.fn_map[id].decl.clone()))
                })
                .collect(),
        )
    }

    /// Remap only the functions `ids`, with each id in the name field. The
    /// remap renumbers ids but carries names through, so the output names
    /// give the collected id back.
    fn remap(
        coverage: &FileCoverage,
        ids: &[&str],
    ) -> Option<BTreeMap<String, (String, Location)>> {
        let tagged = FileCoverage {
            path: coverage.path.clone(),
            statement_map: BTreeMap::new(),
            fn_map: ids
                .iter()
                .map(|&id| {
                    let entry = coverage.fn_map[id].clone();
                    (id.to_owned(), FnEntry { name: id.to_owned(), ..entry })
                })
                .collect(),
            branch_map: BTreeMap::new(),
            s: BTreeMap::new(),
            f: BTreeMap::new(),
            b: BTreeMap::new(),
            b_t: None,
            input_source_map: coverage.input_source_map.clone(),
            x_fallow_function_map: None,
        };
        let files = remap_coverage_to_map(&tagged, SourceMaps::Embedded, RemapOptions::new())?;
        Some(
            files
                .into_iter()
                .flat_map(|(path, file)| {
                    file.fn_map
                        .into_values()
                        .map(move |entry| (entry.name, (path.clone(), entry.decl)))
                })
                .collect(),
        )
    }

    fn get(&self, id: &str) -> Option<(&str, &Location)> {
        self.0.get(id).map(|(path, decl)| (path.as_str(), decl))
    }
}

/// Line and column of both ends, because [`Location`] has no ordering.
type Span = (u32, u32, u32, u32);

fn span(location: &Location) -> Span {
    let Location { start, end } = location;
    (start.line, start.column, end.line, end.column)
}

/// Looks up report functions by declaration span.
struct ReportFunctions<'a> {
    report_map: &'a CoverageMap,
    ids_by_decl: BTreeMap<&'a str, BTreeMap<Span, &'a str>>,
}

impl<'a> ReportFunctions<'a> {
    /// The function declared at `decl` in the report file `path`. `id` is the
    /// collected id: it wins when it still names that span, which keeps
    /// functions without a known position apart in a file that kept its ids.
    fn find(
        &mut self,
        path: &str,
        id: &str,
        decl: &Location,
    ) -> Option<(&'a FileCoverage, &'a str, &'a FnEntry)> {
        let (path, file) = self.report_map.get_key_value(path)?;
        if let Some((id, entry)) = file.fn_map.get_key_value(id)
            && span(&entry.decl) == span(decl)
        {
            return Some((file, id, entry));
        }
        let ids = self.ids_by_decl.entry(path).or_insert_with(|| {
            file.fn_map.iter().map(|(id, entry)| (span(&entry.decl), id.as_str())).collect()
        });
        let id = *ids.get(&span(decl))?;
        Some((file, id, &file.fn_map[id]))
    }
}
