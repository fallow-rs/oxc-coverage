//! The native side of the Vitest coverage provider.

use napi::bindgen_prelude::{Function, Uint8Array};
use napi_derive::napi;
use oxc_coverage_instrument::{
    CompatProfile, InputSourceMap, InstrumentOptions, InstrumentSourceType, V8FunctionCoverage,
    V8ToIstanbulOptions,
};
use oxc_coverage_types::{MergeableCoverageMap, UnknownColumns};

use crate::{
    collector::{Collector, CollectorError},
    generic_failure, invalid_coverage_json_error, parse_v8_functions,
};

/// Options for `CoverageCollector`.
#[napi(object)]
pub struct CoverageCollectorOptions {
    /// Global variable that the instrumented code stores its counters on.
    pub coverage_variable: Option<String>,
    /// Class method names to leave out of the coverage.
    pub ignore_class_methods: Option<Vec<String>>,
}

/// A module that `CoverageCollector.instrument` instrumented.
#[napi(object)]
pub struct CollectedModule {
    /// The instrumented code.
    pub code: String,
    /// The source map from `code` to the source that was passed in. It is not
    /// composed with the input source map, because Vite does that.
    pub source_map: Option<String>,
    /// The id of the module's location maps in the collector.
    pub shape: u32,
}

/// A script that V8 reported coverage for.
#[napi(object)]
pub struct V8ScriptInfo {
    /// The file of the script.
    pub path: String,
    /// Whether the script ran in a child process, without Vite's transform.
    pub is_extended_context: bool,
}

/// Accumulates the coverage of a test run that uses many workers.
///
/// The location maps of the instrumented files stay in native memory. Workers
/// write only their counters, and no coverage map crosses into JavaScript
/// before `finish`.
#[napi]
pub struct CoverageCollector {
    collector: Collector,
    instrument: InstrumentOptions,
    v8: V8ToIstanbulOptions,
}

#[napi]
impl CoverageCollector {
    /// Create an empty collector.
    #[napi(constructor)]
    pub fn new(options: Option<CoverageCollectorOptions>) -> Self {
        let (variable, ignored) =
            options.map_or((None, None), |o| (o.coverage_variable, o.ignore_class_methods));
        let ignored = ignored.unwrap_or_default();
        let mut instrument = InstrumentOptions::default()
            .with_compat(Some(CompatProfile::Istanbul))
            .with_track_optional_chain(false)
            .with_source_type(Some(InstrumentSourceType::Jsx))
            .with_source_map(true)
            .with_ignore_class_methods(ignored.clone());
        if let Some(variable) = variable {
            instrument = instrument.with_coverage_variable(variable);
        }
        let v8 = V8ToIstanbulOptions::default()
            .with_source_type(Some(InstrumentSourceType::Jsx))
            .with_track_optional_chain(false)
            .with_track_logical_assignment(false)
            .with_ignore_vite_code(true)
            // The collector reads these comments in the original source.
            .with_read_range_hints(false)
            .with_ignore_class_methods(ignored);
        Self { collector: Collector::default(), instrument, v8 }
    }

    /// Instrument a module that Vite transformed, and keep its location maps.
    ///
    /// # Errors
    ///
    /// Returns an error when the module has a syntax error.
    #[napi]
    pub fn instrument(
        &mut self,
        source: String,
        filename: String,
        input_source_map: Option<String>,
    ) -> napi::Result<CollectedModule> {
        // Vite chains the source maps itself.
        self.instrument.input_source_map =
            input_source_map.map(|json| InputSourceMap::new(json).with_chain_output(false));
        let (result, shape) = self
            .collector
            .instrument(&source, &filename, &mut self.instrument)
            .map_err(generic_failure)?;
        Ok(CollectedModule {
            code: result.code,
            source_map: result.source_map,
            shape: u32::try_from(shape).map_err(generic_failure)?,
        })
    }

    /// The location maps of a module as a string for `importShape`.
    ///
    /// # Errors
    ///
    /// Returns an error when the location maps cannot be written as JSON.
    #[napi]
    pub fn export_shape(&self, shape: u32) -> napi::Result<Option<String>> {
        self.collector.export_shape(shape as usize).map_err(generic_failure)
    }

    /// Add location maps from `exportShape`. Returns their id.
    ///
    /// # Errors
    ///
    /// Returns an error when `exported` does not come from `exportShape`.
    #[napi]
    pub fn import_shape(&mut self, exported: String) -> napi::Result<u32> {
        let shape = self.collector.import_shape(&exported).map_err(generic_failure)?;
        u32::try_from(shape).map_err(generic_failure)
    }

    /// Add the counters that a worker wrote as UTF-8 JSON:
    /// `{ [path]: { hash, s, f, b } }`, with the counters as arrays in id
    /// order. Returns the paths of files that the collector does not know.
    ///
    /// # Errors
    ///
    /// Returns an error when `data` is not counter JSON, or when the counters of a
    /// file do not fit its location maps.
    #[napi]
    pub fn add_counters(&mut self, data: Uint8Array) -> napi::Result<Vec<String>> {
        self.collector.add_counters(&data).map_err(generic_failure)
    }

    /// Add a module that no test loaded.
    #[napi]
    pub fn add_untested(&mut self, shape: u32) {
        self.collector.add_untested(shape as usize);
    }

    /// Add the V8 coverage that a worker wrote as UTF-8 JSON. `resolvePath`
    /// gives the file of a script URL, or `null` to leave the script out.
    ///
    /// # Errors
    ///
    /// Returns an error when `data` is not V8 coverage JSON, or the error of
    /// `resolvePath`.
    #[napi]
    pub fn add_v8_coverage(
        &mut self,
        data: Uint8Array,
        #[napi(ts_arg_type = "(url: string) => string | null")] resolve_path: Function<
            '_,
            String,
            Option<String>,
        >,
    ) -> napi::Result<()> {
        self.collector
            .add_v8::<V8InputError>(&data, |url| {
                resolve_path.call(url.to_string()).map_err(V8InputError)
            })
            .map_err(|error| error.0)
    }

    /// The V8 scripts of the current group. The index of a script is its id.
    #[napi]
    pub fn v8_scripts(&self) -> Vec<V8ScriptInfo> {
        self.collector
            .v8_scripts()
            .iter()
            .map(|script| V8ScriptInfo {
                path: script.path.clone(),
                is_extended_context: script.is_extended_context,
            })
            .collect()
    }

    /// Convert the V8 coverage of a script, given the code that V8 ran.
    ///
    /// The `sourcesContent` of `source_map` must have the original text. The
    /// `ignore start` and `ignore stop` comments are read from it.
    ///
    /// # Errors
    ///
    /// Returns an error when `source` has a syntax error.
    #[napi]
    pub fn convert_v8_script(
        &mut self,
        script: u32,
        source: String,
        source_map: Option<String>,
    ) -> napi::Result<()> {
        self.collector
            .convert_v8_script(script as usize, &source, source_map.as_deref(), &self.v8)
            .map_err(generic_failure)
    }

    /// Add a file that no test loaded, given the code that V8 would run. See
    /// `convertV8Script` for the source map.
    ///
    /// # Errors
    ///
    /// Returns an error when `source` has a syntax error.
    #[napi]
    pub fn add_untested_v8(
        &mut self,
        source: String,
        path: String,
        source_map: Option<String>,
    ) -> napi::Result<()> {
        self.collector
            .add_untested_v8(&source, &path, source_map.as_deref(), &self.v8)
            .map_err(generic_failure)
    }

    /// End a group of coverage. Call it for each project and environment,
    /// because these can transform one file in different ways.
    ///
    /// # Errors
    ///
    /// Returns an error when a file cannot be merged.
    #[napi]
    pub fn finish_group(&mut self) -> napi::Result<()> {
        self.collector.finish_group().map_err(generic_failure)
    }

    /// The original files that have coverage.
    #[napi]
    pub fn files(&self) -> Vec<String> {
        self.collector.files()
    }

    /// Return the coverage map of `files` as JSON and start a new run. The
    /// location maps stay for a rerun.
    ///
    /// # Errors
    ///
    /// Returns an error when the coverage map cannot be written as JSON.
    #[napi]
    pub fn finish(&mut self, files: Vec<String>) -> napi::Result<String> {
        let total = self.collector.take_total(&files);
        self.collector.reset();
        serde_json::to_string(&total).map_err(generic_failure)
    }

    /// Drop all counters and keep the location maps.
    #[napi]
    pub fn reset(&mut self) {
        self.collector.reset();
    }
}

struct V8InputError(napi::Error);

impl From<CollectorError> for V8InputError {
    fn from(error: CollectorError) -> Self {
        Self(generic_failure(error))
    }
}

/// Merge Istanbul coverage maps, given as JSON strings, into one.
///
/// Hits add up with the semantics of `istanbul-lib-coverage`'s
/// `CoverageMap.merge`. The result has the files of every input.
///
/// # Errors
///
/// Returns an error if an input is not an Istanbul `CoverageMap`.
#[napi]
pub fn merge_coverage_maps(coverage_jsons: Vec<String>) -> napi::Result<String> {
    let mut merged = MergeableCoverageMap::default();
    for json in &coverage_jsons {
        let incoming: MergeableCoverageMap =
            serde_json::from_str(json).map_err(|e| invalid_coverage_json_error(json, e))?;
        oxc_coverage_types::merge_coverage_map(&mut merged, &incoming, UnknownColumns::Null);
    }
    serde_json::to_string(&merged).map_err(generic_failure)
}

/// Merge the V8 function coverage of several runs of one script.
///
/// Each input is the JSON of a `functions` array from
/// `Profiler.takePreciseCoverage`. The result has the same shape and matches
/// `mergeScriptCovs` of `@bcoe/v8-coverage`.
///
/// # Errors
///
/// Returns an error if an input is not a V8 function-coverage array.
#[napi]
pub fn merge_v8_functions(functions_jsons: Vec<String>) -> napi::Result<String> {
    let runs = functions_jsons
        .iter()
        .map(|json| parse_v8_functions(json))
        .collect::<napi::Result<Vec<Vec<V8FunctionCoverage>>>>()?;
    let runs: Vec<&[V8FunctionCoverage]> = runs.iter().map(Vec::as_slice).collect();
    serde_json::to_string(&oxc_coverage_v8::merge_script_functions(&runs)).map_err(generic_failure)
}
