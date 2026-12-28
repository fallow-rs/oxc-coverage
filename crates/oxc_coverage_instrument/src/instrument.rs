//! Top-level instrumentation API.

use std::collections::BTreeMap;
use std::path::PathBuf;

use oxc_allocator::Allocator;
use oxc_ast::{AstKind, ast::Program};
use oxc_ast_visit::Visit;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_coverage_source_maps::RangeEnds;
use oxc_coverage_transform::{
    self as kernel, CoverageBindings, CoverageJson, CoverageMetadata, PragmaMap, PreExpandedArrows,
    SetupInputs, TransformInput, TransformOutput, djb31_hex, insert_coverage_setup,
    instrument_counters, pre_expand_concise_arrow_bodies,
};
use oxc_coverage_types::{BranchEntry, FileCoverage, FnEntry, Location, UnhandledPragma};
use oxc_coverage_v8::ClassMemberSpans;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::{GetSpan, SourceType, Span};

use crate::adapter::{EagerGate, SatelliteHooks, file_coverage};
use crate::coverage_builder::build_file_coverage;
use crate::coverage_json::{coverage_json, external_counters_json};
use crate::extension::{InstrumentExtension, SetupSite, TransformSite};
use crate::input_source_map::{InputMapCoverage, InputSourceMap};
use crate::source_text::LineIndex;
#[cfg(feature = "typescript")]
use crate::typescript::{TypeScriptOptions, strip_typescript};
use crate::v8_to_istanbul::V8ToIstanbulOptions;
use crate::vite_code::ViteCode;

/// Parser source type supplied explicitly by an embedding host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InstrumentSourceType {
    /// ECMAScript module JavaScript.
    Module,
    /// Classic script JavaScript.
    Script,
    /// CommonJS JavaScript.
    CommonJs,
    /// JavaScript with JSX syntax.
    Jsx,
    /// TypeScript without JSX.
    Ts,
    /// TypeScript with JSX syntax.
    Tsx,
}

impl InstrumentSourceType {
    const fn into_oxc(self) -> SourceType {
        match self {
            Self::Module => SourceType::mjs(),
            Self::Script => SourceType::script(),
            Self::CommonJs => SourceType::cjs(),
            Self::Jsx => SourceType::jsx(),
            Self::Ts => SourceType::ts(),
            Self::Tsx => SourceType::tsx(),
        }
    }
}

/// Preset for matching another instrumenter's observable coverage shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CompatProfile {
    /// Match `istanbul-lib-instrument` wherever the typed coverage model can
    /// represent its output safely.
    Istanbul,
}

/// The counters that the instrumenter adds to the code.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CounterSet {
    /// Statement, function and branch counters.
    #[default]
    All,
    /// Function counters only. `statementMap`, `branchMap`, `s` and `b` of the
    /// coverage map are empty.
    Functions,
}

/// Where the instrumented code gets `statementMap`, `fnMap` and `branchMap`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverageMapStorage {
    /// The code has the full coverage map.
    #[default]
    Inline,
    /// The code has the counters only. The caller keeps the coverage map of the
    /// result.
    External,
}

/// Options for the `instrument` function.
///
/// Start from [`InstrumentOptions::default`] and chain the `with_*` methods,
/// one for each field. The fields are public, so `options.report_logic = true`
/// also works. The struct is `#[non_exhaustive]`: a crate feature can add a
/// field, and the caller still compiles.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct InstrumentOptions {
    /// Optional compatibility preset. Defaults to the native Oxc behavior.
    pub compat: Option<CompatProfile>,
    /// Explicit parser source type. When unset, infer it from `filename` after
    /// removing any query or fragment suffix.
    pub source_type: Option<InstrumentSourceType>,
    /// Safe standalone identifier for the global coverage variable (default:
    /// `"__coverage__"`). Names inherited from `Object.prototype` are rejected.
    pub coverage_variable: String,
    /// Whether to generate a source map for the instrumented output.
    pub source_map: bool,
    /// The source map of an earlier transform of the input, and what to do with
    /// it: embed it in the coverage map or compose the two, and chain the
    /// output source map through it or not.
    ///
    /// Defaults to `None`, for an input that no earlier transform produced.
    pub input_source_map: Option<InputSourceMap>,
    /// When true, adds truthy-value tracking (`bT`) for logical expression operands.
    /// This enables nyc-style logic coverage that tracks not just which branch was
    /// taken, but whether each operand evaluated to a truthy value.
    pub report_logic: bool,
    /// When true (the default), receiver-safe optional-chaining (`?.`) links are
    /// tracked as `optional-chain` branches: their operands are wrapped in a
    /// `cov_fn_oc` helper that records whether the value was nullish.
    /// Receiver-bound optional calls such as `object.method?.()` stay native so
    /// instrumentation cannot detach the method from its `this` value.
    ///
    /// Set to false to leave optional chains native: no `cov_fn_oc` helper is
    /// emitted and no `optional-chain` branch is registered.
    /// `istanbul-lib-instrument` also records no branch for `?.`. This avoids
    /// the per-operand helper-call overhead in optional-chain-dense hot paths.
    /// Statement, function, and other branch coverage are unaffected.
    ///
    /// Defaults to `true`.
    pub track_optional_chain: bool,
    /// Class method names to exclude from coverage instrumentation.
    /// Matches Istanbul's `ignoreClassMethods` behavior for class methods and
    /// named function expressions with a matching id.
    pub ignore_class_methods: Vec<String>,
    /// Remove TypeScript syntax before coverage instrumentation, with
    /// `oxc_transformer`'s TypeScript-strip pass. `None` leaves the program as
    /// the parser gives it. Set this when passing raw TypeScript source that
    /// has not been pre-transformed by Babel / tsc / esbuild.
    ///
    /// See [TypeScript and decorators](crate#typescript-and-decorators) for the
    /// positions the stripped output reports and what happens to raw TypeScript
    /// when this is left off.
    ///
    /// Defaults to `None`, for callers that supply JavaScript already
    /// transformed by Babel / tsc / esbuild.
    ///
    /// Available with the `typescript` crate feature, a default feature.
    #[cfg(feature = "typescript")]
    pub typescript: Option<TypeScriptOptions>,
    /// When true, give a name to a function/arrow expression that is a direct
    /// argument of a call or `new` expression and has no other inferable name,
    /// derived from the callee: `arr.map(x => x)` gives `"map"`.
    ///
    /// See [Naming callback arguments](crate#naming-callback-arguments) for how
    /// this interacts with binding-inferred names and why it is opt-in.
    ///
    /// Defaults to `false`.
    pub name_callback_arguments: bool,
    /// When true, arm 0 of an `if` branch in `branchMap` records the span of
    /// the consequent (the block or the single statement after the
    /// condition) instead of the whole `IfStatement`.
    ///
    /// See [The `if` consequent location](crate#the-if-consequent-location)
    /// for the arm locations with and without this option.
    ///
    /// The strict Istanbul profile ignores this option. Defaults to `false`,
    /// which keeps the `istanbul-lib-instrument` shape.
    pub if_consequent_location: bool,
    /// The counters to add. [`CounterSet::Functions`] adds function counters
    /// only.
    ///
    /// See [Function counters only](crate#function-counters-only) for the
    /// coverage map and for the options that have no effect.
    ///
    /// Defaults to [`CounterSet::All`].
    pub counters: CounterSet,
    /// Where the code gets the coverage map. With
    /// [`CoverageMapStorage::External`], the code has the counters only, and the
    /// caller keeps [`InstrumentResult::coverage_map_json`].
    ///
    /// See [External coverage maps](crate#external-coverage-maps) for the
    /// runtime object.
    ///
    /// Defaults to [`CoverageMapStorage::Inline`].
    pub coverage_map_storage: CoverageMapStorage,
}

impl Default for InstrumentOptions {
    fn default() -> Self {
        Self {
            compat: None,
            source_type: None,
            coverage_variable: "__coverage__".to_string(),
            source_map: false,
            input_source_map: None,
            report_logic: false,
            track_optional_chain: true,
            ignore_class_methods: Vec::new(),
            #[cfg(feature = "typescript")]
            typescript: None,
            name_callback_arguments: false,
            if_consequent_location: false,
            counters: CounterSet::All,
            coverage_map_storage: CoverageMapStorage::Inline,
        }
    }
}

/// Consuming builder over [`InstrumentOptions::default`], one method per field.
///
/// ```
/// use oxc_coverage_instrument::{InputSourceMap, InstrumentOptions};
///
/// let options = InstrumentOptions::default()
///     .with_coverage_variable("__my_coverage__".to_string())
///     .with_source_map(true)
///     .with_input_source_map(Some(InputSourceMap::new(r#"{"version":3}"#)))
///     .with_report_logic(true);
///
/// assert_eq!(options.coverage_variable, "__my_coverage__");
/// assert!(options.report_logic);
/// ```
impl InstrumentOptions {
    /// Set [`InstrumentOptions::compat`].
    #[must_use]
    pub fn with_compat(mut self, compat: Option<CompatProfile>) -> Self {
        self.compat = compat;
        self
    }

    /// Set [`InstrumentOptions::source_type`].
    #[must_use]
    pub fn with_source_type(mut self, source_type: Option<InstrumentSourceType>) -> Self {
        self.source_type = source_type;
        self
    }

    /// Set [`InstrumentOptions::coverage_variable`].
    #[must_use]
    pub fn with_coverage_variable(mut self, name: String) -> Self {
        self.coverage_variable = name;
        self
    }

    /// Set [`InstrumentOptions::source_map`].
    #[must_use]
    pub fn with_source_map(mut self, source_map: bool) -> Self {
        self.source_map = source_map;
        self
    }

    /// Set [`InstrumentOptions::input_source_map`].
    #[must_use]
    pub fn with_input_source_map(mut self, input_source_map: Option<InputSourceMap>) -> Self {
        self.input_source_map = input_source_map;
        self
    }

    /// Set [`InstrumentOptions::report_logic`].
    #[must_use]
    pub fn with_report_logic(mut self, report_logic: bool) -> Self {
        self.report_logic = report_logic;
        self
    }

    /// Set [`InstrumentOptions::track_optional_chain`].
    #[must_use]
    pub fn with_track_optional_chain(mut self, track: bool) -> Self {
        self.track_optional_chain = track;
        self
    }

    /// Set [`InstrumentOptions::ignore_class_methods`].
    #[must_use]
    pub fn with_ignore_class_methods(mut self, names: Vec<String>) -> Self {
        self.ignore_class_methods = names;
        self
    }

    /// Set [`InstrumentOptions::typescript`].
    #[cfg(feature = "typescript")]
    #[must_use]
    pub const fn with_typescript(mut self, typescript: Option<TypeScriptOptions>) -> Self {
        self.typescript = typescript;
        self
    }

    /// Set [`InstrumentOptions::name_callback_arguments`].
    #[must_use]
    pub fn with_name_callback_arguments(mut self, name_callback_arguments: bool) -> Self {
        self.name_callback_arguments = name_callback_arguments;
        self
    }

    /// Set [`InstrumentOptions::if_consequent_location`].
    #[must_use]
    pub fn with_if_consequent_location(mut self, if_consequent_location: bool) -> Self {
        self.if_consequent_location = if_consequent_location;
        self
    }

    /// Set [`InstrumentOptions::counters`].
    #[must_use]
    pub const fn with_counters(mut self, counters: CounterSet) -> Self {
        self.counters = counters;
        self
    }

    /// Set [`InstrumentOptions::coverage_map_storage`].
    #[must_use]
    pub const fn with_coverage_map_storage(mut self, storage: CoverageMapStorage) -> Self {
        self.coverage_map_storage = storage;
        self
    }
}

/// Result of instrumenting a source file.
///
/// Marked `#[non_exhaustive]` so a future output can be added without a
/// breaking change; construct it only through [`instrument`].
#[derive(Debug)]
#[non_exhaustive]
pub struct InstrumentResult {
    /// The instrumented source code with coverage counters injected.
    pub code: String,
    /// Istanbul-compatible coverage map for this file.
    pub coverage_map: FileCoverage,
    /// The text of [`InstrumentResult::coverage_map_json`].
    coverage_map_json: String,
    /// The hash that the instrumented code stores as `hash` on the runtime
    /// coverage object. It is the hash of
    /// [`InstrumentResult::coverage_map_json`], and it also depends on
    /// [`InstrumentOptions::coverage_map_storage`]. The pair of path and hash
    /// identifies the coverage map that a set of runtime counters belongs to.
    pub coverage_hash: String,
    /// Output source map JSON string (only present if `InstrumentOptions::source_map` is true).
    pub source_map: Option<String>,
    /// Unhandled pragma comments found during instrumentation.
    /// Contains `istanbul ignore`, `v8 ignore`, and `c8 ignore` comments that
    /// the instrumenter did not process. Callers should decide whether to warn or error.
    pub unhandled_pragmas: Vec<UnhandledPragma>,
}

impl InstrumentResult {
    /// The JSON text of the initial coverage map, in which each counter is
    /// zero. With [`CoverageMapStorage::Inline`],
    /// [`InstrumentResult::coverage_hash`] is the hash of this text.
    ///
    /// With [`CoverageMapStorage::Inline`], the setup of the instrumented code
    /// holds the same data. It passes the text to `JSON.parse`. When the program
    /// declares its own `JSON`, the setup normally holds an object literal. With
    /// [`CoverageMapStorage::External`], the setup holds the counters only. A
    /// file with an ignore-file comment has no setup.
    ///
    /// The instrumenter serializes the map one time. A caller that needs JSON
    /// can use this text and does not serialize `coverage_map` again. A later
    /// change of the public `coverage_map` field does not change this text.
    ///
    /// ```
    /// use oxc_coverage_instrument::{InstrumentOptions, instrument, parse_coverage_map};
    ///
    /// let result = instrument("run();", "run.js", &InstrumentOptions::default())?;
    /// let map = parse_coverage_map(&format!(r#"{{"run.js":{}}}"#, result.coverage_map_json()))?;
    ///
    /// assert_eq!(map["run.js"].s.len(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn coverage_map_json(&self) -> &str {
        &self.coverage_map_json
    }

    /// The text of [`InstrumentResult::coverage_map_json`], without a copy.
    #[must_use]
    pub fn into_coverage_map_json(self) -> String {
        self.coverage_map_json
    }
}

/// Result of the experimental AST-level instrumentation entry point.
///
/// After the call, the program contains the coverage counters and, at the
/// start of its body, the coverage setup that declares the bindings the
/// counters call. `scoping` describes that program, so a host can run the
/// next transform, or print the program, without a new semantic pass.
#[derive(Debug)]
#[non_exhaustive]
pub struct InstrumentProgramResult {
    /// Semantic scoping of the instrumented program. Every scope, symbol and
    /// reference that the instrumentation adds is registered.
    ///
    /// With an extension that adds nodes without semantic data, this is the
    /// result of a new semantic pass over the instrumented program. The ids
    /// then differ from the ids of the scoping the host passed in.
    pub scoping: Scoping,
    /// Istanbul-compatible coverage metadata for the mutated program.
    pub coverage_map: FileCoverage,
    /// The text of [`InstrumentProgramResult::coverage_map_json`].
    coverage_map_json: String,
    /// The hash that the setup stores as `hash` on the runtime coverage object.
    /// See [`InstrumentResult::coverage_hash`].
    pub coverage_hash: String,
    /// `false` when an ignore-file pragma suppresses the whole program. The
    /// program is then unchanged and `coverage_map` is empty.
    pub instrumented: bool,
    /// Coverage pragma comments that were found but not handled.
    pub unhandled_pragmas: Vec<UnhandledPragma>,
}

#[cfg(feature = "ast-api")]
impl InstrumentProgramResult {
    /// The JSON text of the initial coverage map, in which each counter is
    /// zero. With [`CoverageMapStorage::Inline`],
    /// [`InstrumentProgramResult::coverage_hash`] is the hash of this text.
    ///
    /// With [`CoverageMapStorage::Inline`], the setup holds the same data. It
    /// passes the text to `JSON.parse`. When the program declares its own `JSON`,
    /// the setup normally holds an object literal. With
    /// [`CoverageMapStorage::External`], the setup holds the counters only. A
    /// program that is not [`InstrumentProgramResult::instrumented`] has no setup.
    ///
    /// A later change of the public `coverage_map` field does not change this
    /// text.
    #[must_use]
    pub fn coverage_map_json(&self) -> &str {
        &self.coverage_map_json
    }
}

/// Check whether a string is a valid JavaScript identifier (ASCII subset).
fn is_valid_js_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// Names inherited by every ordinary JavaScript object. Using one as `gcv`
/// would reuse or mutate prototype state instead of creating an own coverage
/// store on the selected global object.
const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

fn is_safe_coverage_variable(s: &str) -> bool {
    is_valid_js_identifier(s) && !OBJECT_PROTOTYPE_NAMES.contains(&s)
}

/// Serialize a `FileCoverage` to JSON.
///
/// `FileCoverage` is composed of `BTreeMap`, `Vec`, `String` and primitive
/// numbers, all with first-party serde implementations that cannot fail at
/// runtime, so the serialization is infallible.
fn serialize_coverage_map(coverage_map: &FileCoverage) -> String {
    let json = coverage_json(coverage_map);
    debug_assert_eq!(
        Some(&json),
        serde_json::to_string(coverage_map).ok().as_ref(),
        "the coverage JSON writer and serde_json give different text"
    );
    json
}

/// The names of the coverage function and its helpers.
///
/// A classic script declares the coverage function as a global. The two storage
/// modes have different names, so that a script of one mode does not replace the
/// function that the code of the other mode calls.
fn coverage_bindings(
    filename: &str,
    scoping: &Scoping,
    suffixes: &[&str],
    storage: CoverageMapStorage,
) -> CoverageBindings {
    match storage {
        CoverageMapStorage::Inline => CoverageBindings::resolve(filename, scoping, suffixes),
        CoverageMapStorage::External => {
            CoverageBindings::resolve(&format!("external:{filename}"), scoping, suffixes)
        }
    }
}

/// The hash that the setup stores on the runtime coverage object.
///
/// The setup reuses an object only when the path and the hash agree. The two
/// storage modes have different hashes, so the code of one mode never counts in
/// the object of the other.
fn runtime_hash(coverage_map_json: &str, storage: CoverageMapStorage) -> String {
    match storage {
        CoverageMapStorage::Inline => djb31_hex(coverage_map_json),
        CoverageMapStorage::External => djb31_hex(&format!("external:{coverage_map_json}")),
    }
}

/// True when the JSON text of `coverage` can have a character that needs an
/// escape in a template literal: a backslash, a backtick, a `$`, or a carriage
/// return.
///
/// Such a character comes only from a string. The JSON writer adds a backslash
/// for a quote, a backslash, or a control character, and it writes a backtick
/// and a `$` as they are. Locations and counters are numbers, and each map key
/// is a decimal counter id. The coverage setup then needs no pass over the
/// JSON text, which is the largest part of the output for a large file.
///
/// Each pattern names every field, so a new field does not compile until this
/// function classifies it.
fn may_need_template_escape(coverage: &FileCoverage) -> bool {
    fn can_escape(text: &str) -> bool {
        text.bytes().any(|byte| byte < 0x20 || matches!(byte, b'"' | b'\\' | b'`' | b'$'))
    }
    let FileCoverage {
        path,
        statement_map: _,
        fn_map,
        branch_map,
        s: _,
        f: _,
        b: _,
        b_t: _,
        input_source_map,
    } = coverage;
    input_source_map.is_some()
        || can_escape(path)
        || fn_map.values().any(|FnEntry { name, line: _, decl: _, loc: _ }| can_escape(name))
        || branch_map.values().any(|BranchEntry { branch_type, loc: _, line: _, locations: _ }| {
            can_escape(branch_type)
        })
}

/// Instrument a JavaScript/TypeScript source file for coverage collection.
///
/// Parses the source with `oxc_parser`, collects statement/function/branch
/// locations via AST traversal, injects coverage counter expressions into
/// the AST, and emits the instrumented code via `oxc_codegen`.
///
/// # Errors
///
/// - [`InstrumentError::InvalidCoverageVariable`] if
///   [`InstrumentOptions::coverage_variable`] is not a safe standalone
///   JavaScript identifier
/// - [`InstrumentError::IncompatibleOptions`] if [`InstrumentOptions::counters`]
///   is [`CounterSet::Functions`] and [`InstrumentOptions::report_logic`] is
///   true
/// - [`InstrumentError::ParseError`] if `source` cannot be parsed
/// - [`InstrumentError::TransformError`] (`typescript` feature) if
///   `InstrumentOptions::typescript` is set and the strip pass reports an
///   error
///
/// # Example
///
/// ```
/// use oxc_coverage_instrument::{instrument, InstrumentOptions};
///
/// let source = "function add(a, b) { return a + b; }";
/// let result = instrument(source, "add.js", &InstrumentOptions::default()).unwrap();
///
/// // coverage_map contains fnMap, statementMap, branchMap
/// assert_eq!(result.coverage_map.fn_map.len(), 1);
/// assert_eq!(result.coverage_map.fn_map["0"].name, "add");
/// ```
pub fn instrument(
    source: &str,
    filename: &str,
    options: &InstrumentOptions,
) -> Result<InstrumentResult, InstrumentError> {
    let allocator = Allocator::default();
    instrument_with(&allocator, source, filename, options, ())
}

/// Instrument a source file as [`instrument`] does, with an extension.
///
/// `allocator` is the arena of the program. The caller owns it, so
/// `extension` can keep arena data for the run. An allocator per call is
/// enough. The host calls `extension` as [`InstrumentExtension`] specifies.
///
/// # Errors
///
/// The errors of [`instrument`]. An extension cannot fail, so check its options
/// before this call.
///
/// # Example
///
/// An extension that records the `fnMap` id of each function:
///
/// ```
/// # #[cfg(feature = "ast-api")]
/// # {
/// use oxc_allocator::Allocator;
/// use oxc_coverage_instrument::{InstrumentExtension, InstrumentOptions, instrument_with};
///
/// struct FunctionIds<'n>(&'n mut Vec<usize>);
///
/// impl InstrumentExtension<'_> for FunctionIds<'_> {
///     fn enter_function_body(&mut self, function_id: Option<usize>) {
///         self.0.extend(function_id);
///     }
/// }
///
/// let mut ids = Vec::new();
/// let allocator = Allocator::default();
/// let options = InstrumentOptions::default();
/// let source = "function add(a, b) { return a + b; }";
/// instrument_with(&allocator, source, "add.js", &options, FunctionIds(&mut ids)).unwrap();
///
/// assert_eq!(ids, [0]);
/// # }
/// ```
pub fn instrument_with<'a, E: InstrumentExtension<'a>>(
    allocator: &'a Allocator,
    source: &'a str,
    filename: &str,
    options: &InstrumentOptions,
    extension: E,
) -> Result<InstrumentResult, InstrumentError> {
    validate_options(options)?;
    let mut parsed = parse_program(allocator, source, filename, options.source_type)?;
    let prepared_input_source_map = prepare_input_source_map(options);

    let (pragmas, unhandled_pragmas) = PragmaMap::from_program(
        &parsed.program,
        source,
        options.compat == Some(CompatProfile::Istanbul),
    );
    // The strip pass rewrites the body of a concise arrow whose expression is a
    // TypeScript wrapper (`(x: number) => x as T`) down to the inner
    // expression, which is all the span that survives. Giving those bodies
    // their block wrapper here, while the spans are still the ones the source
    // wrote, keeps the arrow's `fnMap` `loc` and its statement entry whole.
    // Nothing else between parse and traverse moves a span, so the
    // non-stripping paths leave the wrapping to the traverse itself.
    //
    // Wrapping is only half of the shape change: the `return` that keeps the
    // arrow yielding its value is formed on the way out of the coverage
    // traverse. An ignore-file pragma returns from
    // `instrument_program_with_pragmas` before that traverse, so wrapping there
    // would emit `(x) => { x; }` and silently return `undefined`. The gate below
    // mirrors that early return: pre-expand only when the traverse will follow.
    let strips_typescript = strips_typescript(options);
    let pre_expanded_arrows = if strips_typescript && !pragmas.ignore_file {
        pre_expand_concise_arrow_bodies(allocator, &mut parsed.program)
    } else {
        PreExpandedArrows::default()
    };
    #[cfg(feature = "typescript")]
    let scoping = match options.typescript {
        Some(typescript) => strip_typescript(allocator, filename, &mut parsed.program, typescript)?,
        None => build_scoping(&parsed.program),
    };
    #[cfg(not(feature = "typescript"))]
    let scoping = build_scoping(&parsed.program);
    let program_result = instrument_program_with_pragmas(InstrumentProgramInput {
        allocator,
        program: &mut parsed.program,
        scoping,
        pragmas,
        unhandled_pragmas,
        pre_expanded_arrows,
        source,
        filename,
        options,
        prepared_input_source_map: prepared_input_source_map.as_ref(),
        extension,
        host_owns_scoping: false,
    })?;
    let InstrumentProgramResult {
        scoping,
        coverage_map,
        coverage_map_json,
        coverage_hash,
        instrumented,
        unhandled_pragmas,
    } = program_result;

    if !instrumented && !strips_typescript {
        return Ok(InstrumentResult {
            code: source.to_string(),
            coverage_map,
            coverage_map_json,
            coverage_hash,
            source_map: None,
            unhandled_pragmas,
        });
    }
    let emitted = emit_code(
        &parsed.program,
        scoping,
        source,
        (instrumented && options.source_map).then_some(filename),
    );
    let source_map = emitted.source_map.as_deref().map(|sm| {
        let chained = options.input_source_map.as_ref().filter(|input| input.chain_output);
        oxc_coverage_source_maps::finalize_generated_source_map(
            sm,
            prepared_input_source_map.as_ref().filter(|_| chained.is_some()),
            chained.map(|input| input.json.as_str()),
        )
    });

    Ok(InstrumentResult {
        code: emitted.code,
        coverage_map,
        coverage_map_json,
        coverage_hash,
        source_map,
        unhandled_pragmas,
    })
}

/// Give each unhandled pragma the line and column of its comment.
fn locate_unhandled_pragmas(
    lines: &LineIndex,
    pragmas: Vec<kernel::UnhandledPragma>,
) -> Vec<UnhandledPragma> {
    pragmas
        .into_iter()
        .map(|pragma| {
            let position = lines.position(pragma.span.start);
            UnhandledPragma {
                comment: pragma.comment,
                line: position.line,
                column: position.column,
            }
        })
        .collect()
}

struct InstrumentProgramInput<'src, 'arena, 'a, E> {
    allocator: &'arena Allocator,
    program: &'a mut Program<'arena>,
    scoping: Scoping,
    pragmas: PragmaMap,
    unhandled_pragmas: Vec<kernel::UnhandledPragma>,
    /// Arrows whose concise body was already wrapped in a block before a
    /// span-rewriting pass ran. Empty when no such pass ran.
    pre_expanded_arrows: PreExpandedArrows,
    source: &'src str,
    filename: &'a str,
    options: &'a InstrumentOptions,
    prepared_input_source_map: Option<&'src oxc_coverage_source_maps::PositionRemapper>,
    extension: E,
    /// Whether the caller gives the returned scoping to a host. An extension
    /// can add nodes without semantic data. The host then gets the scoping of
    /// a new semantic pass.
    host_owns_scoping: bool,
}

fn instrument_program_with_pragmas<'arena, E: InstrumentExtension<'arena>>(
    input: InstrumentProgramInput<'_, 'arena, '_, E>,
) -> Result<InstrumentProgramResult, InstrumentError> {
    let InstrumentProgramInput {
        allocator,
        program,
        scoping,
        pragmas,
        unhandled_pragmas,
        pre_expanded_arrows,
        source,
        filename,
        options,
        prepared_input_source_map,
        mut extension,
        host_owns_scoping,
    } = input;
    validate_options(options)?;
    if pragmas.ignore_file {
        // This return skips the traverse, and the traverse is what turns a
        // wrapped concise arrow body back into a `return`. Any caller that
        // pre-expands and then lands here would emit `(x) => { x; }`, so the
        // pre-expansion gate in `instrument` has to keep this path out.
        debug_assert!(
            pre_expanded_arrows.is_empty(),
            "concise arrow bodies were pre-expanded before an ignore-file return, \
             which skips the traverse that forms their `return`"
        );
        // An ignored file is often a large generated one, and it has no
        // coverage location. Only an unhandled pragma needs the line index.
        let unhandled_pragmas = if unhandled_pragmas.is_empty() {
            Vec::new()
        } else {
            locate_unhandled_pragmas(&LineIndex::new(source), unhandled_pragmas)
        };
        let coverage_map = empty_coverage(filename);
        let coverage_map_json = serialize_coverage_map(&coverage_map);
        let coverage_hash = runtime_hash(&coverage_map_json, options.coverage_map_storage);
        return Ok(InstrumentProgramResult {
            scoping,
            coverage_map,
            coverage_map_json,
            coverage_hash,
            instrumented: false,
            unhandled_pragmas,
        });
    }

    let lines = LineIndex::new(source);
    let unhandled_pragmas = locate_unhandled_pragmas(&lines, unhandled_pragmas);
    let suffixes = extension.reserved_binding_suffixes();
    assert!(!suffixes.contains(&""), "an extension cannot reserve the empty suffix");
    let bindings = coverage_bindings(filename, &scoping, suffixes, options.coverage_map_storage);
    extension.begin(allocator, &TransformSite { coverage_function: bindings.coverage_function() });
    let eager_remapper =
        prepared_input_source_map.filter(|_| composed_range_ends(options).is_some());
    let hooks = SatelliteHooks {
        counters: options.counters,
        eager: eager_remapper.map(|remapper| EagerGate::new(remapper, &lines)),
        extension,
    };
    let TransformOutput { mut scoping, metadata, setup, hooks, .. } = instrument_counters(
        allocator,
        program,
        scoping,
        TransformInput::new(pragmas, &bindings)
            .with_options(kernel_options(options))
            .with_pre_expanded_arrows(pre_expanded_arrows),
        hooks,
    );
    let SatelliteHooks { mut extension, .. } = hooks;
    let transform_fn_count = metadata.functions.len();
    let coverage_map = file_coverage(filename, metadata, &lines);
    let coverage_map = compose_coverage_map(coverage_map, options, prepared_input_source_map);
    // Serialize once and reuse it for the hash guard and the coverage data of
    // the setup.
    let resolved_map =
        options.input_source_map.as_ref().is_some_and(|input| input.unresolved_ends).then(|| {
            let mut resolved = coverage_map.clone();
            resolved.resolve_ends();
            resolved
        });
    let coverage_map_json = serialize_coverage_map(resolved_map.as_ref().unwrap_or(&coverage_map));
    let coverage_hash = runtime_hash(&coverage_map_json, options.coverage_map_storage);
    let external_counters = match options.coverage_map_storage {
        CoverageMapStorage::Inline => None,
        CoverageMapStorage::External => Some(external_counters_json(&coverage_map)),
    };
    let setup_json = external_counters.as_deref().unwrap_or(&coverage_map_json);
    // The strings of the external counters are a part of those of the map.
    let coverage_json = if may_need_template_escape(&coverage_map) {
        CoverageJson::new(setup_json)
    } else {
        CoverageJson::without_template_escapes(setup_json)
    };
    let index = insert_coverage_setup(
        allocator,
        program,
        &mut scoping,
        &setup,
        &SetupInputs::new(
            &coverage_map.path,
            &coverage_hash,
            &options.coverage_variable,
            coverage_json,
        ),
    );
    let scoping_is_stale = extension.after_setup(
        allocator,
        program,
        &SetupSite {
            index,
            path: &coverage_map.path,
            coverage_hash: &coverage_hash,
            coverage_function: bindings.coverage_function(),
            function_count: transform_fn_count.max(coverage_map.fn_map.len()),
            scoping: &scoping,
        },
    );
    if scoping_is_stale && host_owns_scoping {
        scoping = build_scoping(program);
    }

    Ok(InstrumentProgramResult {
        scoping,
        coverage_map,
        coverage_map_json,
        coverage_hash,
        instrumented: true,
        unhandled_pragmas,
    })
}

/// The transform semantics that `options` select for instrumentation.
fn kernel_options(options: &InstrumentOptions) -> kernel::TransformOptions {
    let istanbul_compat = options.compat == Some(CompatProfile::Istanbul);
    // The kernel adds a branch helper for its option, not for an admitted
    // branch, so a run without branch counters turns these options off.
    let tracks_branches = options.counters == CounterSet::All;
    // `record_private_methods` stays off, because Istanbul gives a private
    // method no fnMap entry. `record_arm_bodies` stays off, because only the
    // V8 path reads the arm bodies.
    kernel::TransformOptions::default()
        .with_report_logic(options.report_logic && tracks_branches)
        .with_track_optional_chain(
            options.track_optional_chain && tracks_branches && !istanbul_compat,
        )
        .with_track_logical_assignment(tracks_branches && !istanbul_compat)
        .with_istanbul_compat(istanbul_compat)
        .with_ignore_class_methods(options.ignore_class_methods.clone())
        .with_name_callback_arguments(options.name_callback_arguments)
        .with_if_consequent_location(options.if_consequent_location && !istanbul_compat)
}

/// Instrument a host-owned Oxc program in place, without parsing or code
/// generation.
///
/// The supplied `scoping` must describe `program`, and every program span must
/// refer to `source_text`. The host remains responsible for TypeScript or JSX
/// lowering; parser and output options on [`InstrumentOptions`] do not run
/// those phases here. Coverage-shape, source-map composition and naming options
/// still apply.
///
/// The function adds the coverage counters and inserts the coverage setup at
/// the start of the program body, after the hashbang and the directives. The
/// setup nodes have empty spans, so the mappings of the original nodes need no
/// adjustment. The returned scoping describes the instrumented program.
///
/// # Errors
///
/// - [`InstrumentError::InvalidCoverageVariable`] when the configured
///   coverage variable is not a safe standalone JavaScript identifier
/// - [`InstrumentError::IncompatibleOptions`] when
///   [`InstrumentOptions::counters`] is [`CounterSet::Functions`] and
///   [`InstrumentOptions::report_logic`] is true
///
/// # Example
///
/// ```
/// use oxc_allocator::Allocator;
/// use oxc_codegen::Codegen;
/// use oxc_coverage_instrument::{InstrumentOptions, instrument_program};
/// use oxc_parser::Parser;
/// use oxc_semantic::SemanticBuilder;
/// use oxc_span::SourceType;
///
/// let source = "function answer() { return 42; }";
/// let allocator = Allocator::default();
/// let mut parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
/// assert!(!parsed.diagnostics.has_errors());
/// let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
/// let result = instrument_program(
///     &allocator,
///     &mut parsed.program,
///     scoping,
///     source,
///     "answer.js",
///     &InstrumentOptions::default(),
/// )?;
///
/// assert!(result.instrumented);
/// assert_eq!(result.coverage_map.fn_map["0"].name, "answer");
/// let code = Codegen::new().with_scoping(Some(result.scoping)).build(&parsed.program).code;
/// assert!(code.starts_with("function cov_"));
/// # Ok::<(), oxc_coverage_instrument::InstrumentError>(())
/// ```
#[cfg(feature = "ast-api")]
pub fn instrument_program<'arena>(
    allocator: &'arena Allocator,
    program: &mut Program<'arena>,
    scoping: Scoping,
    source_text: &str,
    filename: &str,
    options: &InstrumentOptions,
) -> Result<InstrumentProgramResult, InstrumentError> {
    instrument_program_with(allocator, program, scoping, source_text, filename, options, ())
}

/// Instrument a host-owned Oxc program as [`instrument_program`] does, with an
/// extension.
///
/// The host calls `extension` as [`InstrumentExtension`] specifies. The
/// returned scoping describes the program with the nodes of the extension.
/// When [`InstrumentExtension::after_setup`] returns `true`, the scoping is the
/// result of a new semantic pass, so the ids differ from the ids of `scoping`.
///
/// # Errors
///
/// The errors of [`instrument_program`]. An extension cannot fail, so check its
/// options before this call.
#[cfg(feature = "ast-api")]
pub fn instrument_program_with<'arena, E: InstrumentExtension<'arena>>(
    allocator: &'arena Allocator,
    program: &mut Program<'arena>,
    scoping: Scoping,
    source_text: &str,
    filename: &str,
    options: &InstrumentOptions,
    extension: E,
) -> Result<InstrumentProgramResult, InstrumentError> {
    let (pragmas, unhandled_pragmas) = PragmaMap::from_program(
        program,
        source_text,
        options.compat == Some(CompatProfile::Istanbul),
    );
    let prepared_input_source_map = prepare_input_source_map(options);
    instrument_program_with_pragmas(InstrumentProgramInput {
        allocator,
        program,
        scoping,
        pragmas,
        unhandled_pragmas,
        // The host owns TypeScript lowering on this path, so nothing here
        // rewrites a span before the traverse and every concise body is still
        // one when the arrow is entered.
        pre_expanded_arrows: PreExpandedArrows::default(),
        source: source_text,
        filename,
        options,
        prepared_input_source_map: prepared_input_source_map.as_ref(),
        extension,
        host_owns_scoping: true,
    })
}

fn validate_options(options: &InstrumentOptions) -> Result<(), InstrumentError> {
    if !is_safe_coverage_variable(&options.coverage_variable) {
        return Err(InstrumentError::InvalidCoverageVariable(options.coverage_variable.clone()));
    }
    if options.counters == CounterSet::Functions && options.report_logic {
        return Err(InstrumentError::IncompatibleOptions(
            "logic tracking needs the branch counters, and the counter set has function counters only"
                .to_string(),
        ));
    }
    Ok(())
}

/// The scopes, symbols and references of `program`.
fn build_scoping(program: &Program<'_>) -> Scoping {
    SemanticBuilder::new().build(program).semantic.into_scoping()
}

/// Whether the TypeScript strip pass runs for `options`.
#[cfg(feature = "typescript")]
const fn strips_typescript(options: &InstrumentOptions) -> bool {
    options.typescript.is_some()
}

/// A build without the `typescript` feature has no strip pass.
#[cfg(not(feature = "typescript"))]
const fn strips_typescript(_options: &InstrumentOptions) -> bool {
    false
}

fn parse_program<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    filename: &str,
    source_type: Option<InstrumentSourceType>,
) -> Result<ParserReturn<'a>, InstrumentError> {
    let filename = filename.split(['?', '#']).next().unwrap_or(filename);
    let source_type = source_type.map_or_else(
        || SourceType::from_path(filename).unwrap_or_default(),
        InstrumentSourceType::into_oxc,
    );
    let parsed = Parser::new(allocator, source, source_type).parse();
    // `diagnostics` carries warnings as well as errors, so gate on error
    // severity.
    if parsed.diagnostics.has_errors() {
        Err(InstrumentError::ParseError(
            parsed.diagnostics.errors().map(|e| format!("{e}")).collect::<Vec<_>>().join("; "),
        ))
    } else {
        Ok(parsed)
    }
}

/// A `FileCoverage` with every map empty, for a source suppressed by
/// `/* istanbul ignore file */`.
fn empty_coverage(filename: &str) -> FileCoverage {
    build_file_coverage(
        filename.to_string(),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        &[],
    )
}

/// Parse the input source map when a composition reads it: the composition of
/// the coverage map, or that of the output source map.
fn prepare_input_source_map(
    options: &InstrumentOptions,
) -> Option<oxc_coverage_source_maps::PositionRemapper> {
    let input = options.input_source_map.as_ref()?;
    let range_ends = composed_range_ends(options);
    let composes_output = options.source_map && input.chain_output;
    if range_ends.is_none() && !composes_output {
        return None;
    }
    let remapper = oxc_coverage_source_maps::PositionRemapper::from_json(&input.json)?;
    Some(match range_ends {
        Some(range_ends) => {
            remapper.with_range_ends(range_ends).with_unresolved_ends(input.unresolved_ends)
        }
        None => remapper,
    })
}

/// The range-end rule of [`InputMapCoverage::Compose`], or `None` when the
/// options compose no input map into the coverage map.
const fn composed_range_ends(options: &InstrumentOptions) -> Option<RangeEnds> {
    match &options.input_source_map {
        Some(InputSourceMap { coverage: InputMapCoverage::Compose { range_ends }, .. }) => {
            Some(*range_ends)
        }
        _ => None,
    }
}

/// Compose `coverage_map` with the input source map for
/// [`InputMapCoverage::Compose`], and embed the input map otherwise.
fn compose_coverage_map(
    mut coverage_map: FileCoverage,
    options: &InstrumentOptions,
    prepared_input_source_map: Option<&oxc_coverage_source_maps::PositionRemapper>,
) -> FileCoverage {
    // Fold the embedded `inputSourceMap` in before the map is serialized into
    // the coverage data of the setup, so the runtime `__coverage__`
    // ships original-source positions and a later `remap_coverage` is a no-op.
    // An input map that cannot compose yields `None` here. The code below then
    // embeds it for the lazy remap path when its text is JSON. It does the same
    // when the composed map loses a counter, because the code increments it.
    if composed_range_ends(options).is_some()
        && let Some(composed) =
            prepared_input_source_map.and_then(|prepared| prepared.remap_coverage(&coverage_map))
        && has_each_counter(&composed, &coverage_map)
    {
        return composed;
    }

    if let Some(input) = &options.input_source_map {
        coverage_map.input_source_map = serde_json::from_str(&input.json).ok();
    }

    coverage_map
}

/// Whether `composed` has a slot for each counter of `coverage_map`. The remap
/// drops a function whose declaration and body lead to different sources, and the
/// eager gate admits each position on its own.
fn has_each_counter(composed: &FileCoverage, coverage_map: &FileCoverage) -> bool {
    coverage_map.s.keys().all(|id| composed.s.contains_key(id))
        && coverage_map.f.keys().all(|id| composed.f.contains_key(id))
        && coverage_map
            .b
            .iter()
            .all(|(id, arms)| composed.b.get(id).is_some_and(|kept| kept.len() == arms.len()))
}

/// Output of [`collect_for_v8_to_istanbul`]: the Istanbul `FileCoverage`
/// (statement / function / branch maps) plus a side-table of body byte spans
/// keyed by surviving branch id. Both are needed by `v8_to_istanbul` to
/// resolve V8 hit counts; the body byte spans solve the if-arm 0 case where
/// the istanbul-reported location (the whole `IfStatement`) does not match
/// any V8 block range.
pub struct V8CollectResult {
    /// Location maps with all hit counts still zero.
    pub coverage_map: FileCoverage,
    /// `arm_body_byte_spans["<branch_id>"][<arm_idx>]` is the `(start, end)`
    /// byte range that V8 matches for the arm. An empty span (`start == end`)
    /// marks an arm that has no V8 range of its own, such as the implicit
    /// `else` of an `if` or the right side of a logical assignment.
    pub arm_body_byte_spans: BTreeMap<String, Vec<(u32, u32)>>,
    /// The byte spans of the class member code that V8 runs in the class
    /// initializers.
    pub class_members: ClassMemberSpans,
    /// The line index of the source.
    pub lines: LineIndex,
}

/// Parse, scan pragmas, traverse the AST, and build the `FileCoverage` map
/// without performing codegen, coverage setup insertion, or coverage-map JSON
/// serialization. This is the visit-only path `v8_to_istanbul` uses; the
/// codegen + setup + hash work that `instrument()` performs is dead work
/// when the caller only needs the location maps to intersect against V8
/// UTF-16 ranges.
///
/// # Errors
///
/// Returns [`InstrumentError::ParseError`] if `source` cannot be parsed.
pub fn collect_for_v8_to_istanbul(
    source: &str,
    filename: &str,
    options: &V8ToIstanbulOptions,
) -> Result<V8CollectResult, InstrumentError> {
    let allocator = Allocator::default();
    let mut parsed = parse_program(&allocator, source, filename, options.source_type)?;

    if !options.read_range_hints {
        parsed.program.comments.retain(|comment| !PragmaMap::is_range_hint(comment, source));
    }
    let (mut pragmas, _unhandled_pragmas) = PragmaMap::from_program(&parsed.program, source, false);
    if pragmas.ignore_file {
        return Ok(V8CollectResult {
            coverage_map: empty_coverage(filename),
            arm_body_byte_spans: BTreeMap::new(),
            class_members: ClassMemberSpans::default(),
            lines: LineIndex::new(source),
        });
    }

    let mut vite_code = if options.ignore_vite_code {
        ViteCode::collect(&parsed.program)
    } else {
        ViteCode::default()
    };
    pragmas.ignore_ranges(std::mem::take(&mut vite_code.ignored));
    let scoping = build_scoping(&parsed.program);
    let class_members = ClassMemberCollector::collect(&parsed.program);

    // This path prints no code, so the generated names need no collision
    // check against the bindings of the program.
    let bindings = CoverageBindings::unchecked(filename);
    // The other semantics keep their defaults: Istanbul naming for callback
    // arguments, whose fnMap names reach consumers that match a function entry
    // on its name, and the whole `if` as the location of arm 0.
    let transform_options = kernel::TransformOptions::default()
        // This path emits no runtime helper, only the location maps that V8
        // UTF-16 ranges intersect against.
        .with_track_optional_chain(options.track_optional_chain)
        .with_track_logical_assignment(options.track_logical_assignment)
        .with_ignore_class_methods(options.ignore_class_methods.clone())
        // V8 reports a function range for a private method, so the method
        // needs its own fnMap entry. Without it, a consumer cannot match that
        // range to the method.
        .with_record_private_methods(true)
        // `v8_to_istanbul` resolves arm 0 of an `if` through the arm bodies,
        // so the location shape does not change the counts.
        .with_record_arm_bodies(true);
    let TransformOutput { metadata, .. } = instrument_counters(
        &allocator,
        &mut parsed.program,
        scoping,
        // V8-collect parses and traverses in one step, with no strip pass in
        // between, so no arrow body is wrapped ahead of the traverse.
        TransformInput::new(pragmas, &bindings).with_options(transform_options),
        // V8-collect composes no input source map and emits no code.
        SatelliteHooks { counters: CounterSet::All, eager: None, extension: () },
    );

    // A branch with no arm gets no entry in the coverage map, but keeps its
    // id. The keys here use the same ids, so they match the entries that
    // remain.
    let arm_body_byte_spans = collect_arm_body_byte_spans(&metadata);
    let lines = LineIndex::new(source);
    let mut coverage_map = file_coverage(filename, metadata, &lines);
    remove_vite_locations(&mut coverage_map, &lines, &vite_code);
    Ok(V8CollectResult { coverage_map, arm_body_byte_spans, class_members, lines })
}

/// The start and the end of a span, each as a line and a column.
type LineColumnSpan = ((u32, u32), (u32, u32));

/// Remove the statements and branches of `vite_code` from `coverage_map`.
fn remove_vite_locations(coverage_map: &mut FileCoverage, lines: &LineIndex, vite_code: &ViteCode) {
    if vite_code.statements.is_empty() && vite_code.branches.is_empty() {
        return;
    }
    let key = |loc: &Location| -> LineColumnSpan {
        ((loc.start.line, loc.start.column), (loc.end.line, loc.end.column))
    };
    let keys = |spans: &[Span]| -> Vec<LineColumnSpan> {
        spans.iter().map(|span| key(&lines.location(*span))).collect()
    };
    let statements = keys(&vite_code.statements);
    let branches = keys(&vite_code.branches);
    coverage_map.statement_map.retain(|_, loc| !statements.contains(&key(loc)));
    coverage_map.branch_map.retain(|_, branch| !branches.contains(&key(&branch.loc)));
    coverage_map.prune_orphan_counters();
}

/// Collects the byte spans of the class member code that V8 runs in the
/// class initializers.
#[derive(Default)]
struct ClassMemberCollector {
    static_members: Vec<(u32, u32)>,
    instance_members: Vec<(u32, u32)>,
    computed_keys: Vec<(u32, u32)>,
}

impl ClassMemberCollector {
    fn collect(program: &Program<'_>) -> ClassMemberSpans {
        let mut collector = Self::default();
        collector.visit_program(program);
        ClassMemberSpans::new(
            collector.static_members,
            collector.instance_members,
            collector.computed_keys,
        )
    }

    fn push_member(&mut self, is_static: bool, computed_key: Option<Span>, value: Option<Span>) {
        if let Some(key) = computed_key {
            self.computed_keys.push((key.start, key.end));
        }
        if let Some(value) = value {
            let spans =
                if is_static { &mut self.static_members } else { &mut self.instance_members };
            spans.push((value.start, value.end));
        }
    }
}

impl<'a> Visit<'a> for ClassMemberCollector {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        match kind {
            AstKind::PropertyDefinition(prop) => self.push_member(
                prop.r#static,
                prop.key.is_computed().then(|| prop.key.span()),
                prop.value.as_ref().map(GetSpan::span),
            ),
            AstKind::AccessorProperty(prop) => self.push_member(
                prop.r#static,
                prop.key.is_computed().then(|| prop.key.span()),
                prop.value.as_ref().map(GetSpan::span),
            ),
            AstKind::MethodDefinition(method) => {
                let key = method.key.is_computed().then(|| method.key.span());
                self.push_member(method.r#static, key, None);
            }
            AstKind::StaticBlock(block) => self.push_member(true, None, Some(block.span)),
            _ => {}
        }
    }
}

fn collect_arm_body_byte_spans(metadata: &CoverageMetadata) -> BTreeMap<String, Vec<(u32, u32)>> {
    metadata
        .branch_arm_bodies
        .iter()
        .zip(&metadata.branches)
        .enumerate()
        .filter(|(_, (_, branch))| !branch.arms.is_empty())
        .map(|(id, (bodies, _))| {
            (id.to_string(), bodies.iter().map(|body| (body.start, body.end)).collect())
        })
        .collect()
}

struct EmitResult {
    code: String,
    source_map: Option<String>,
}

/// Print `program`. `source_map_path` is the source name of the source map,
/// and `None` when the caller wants no source map.
fn emit_code(
    program: &Program<'_>,
    scoping: Scoping,
    source: &str,
    source_map_path: Option<&str>,
) -> EmitResult {
    let codegen_options = CodegenOptions {
        source_map_path: source_map_path.map(PathBuf::from),
        ..CodegenOptions::default()
    };
    let codegen_ret = Codegen::new()
        .with_options(codegen_options)
        .with_source_text(source)
        .with_scoping(Some(scoping))
        .build(program);
    let source_map = codegen_ret.map.map(|mut map| {
        // Codegen gives a line that has no segment the original position of the
        // segment before it. The coverage setup and the counters are on such
        // lines, but they have no original position. Remove these segments.
        // A segment without a source has no effect at the start of a line.
        let mut parts = map.into_parts();
        let mut tokens = parts.tokens.into_vec();
        let mut previous = None;
        let mut kept = 0_usize;
        for index in 0..tokens.len() {
            let token = tokens[index];
            let line = token.get_dst_line();
            let keep = match previous.replace(token) {
                Some(previous) if previous.get_dst_line() == line => true,
                _ if token.get_source_id().is_none() => false,
                Some(previous) => {
                    let covers_line = token.get_dst_col() == 0
                        && token.get_name_id().is_none()
                        && previous.get_source_id() == token.get_source_id()
                        && previous.get_src_line() == token.get_src_line()
                        && previous.get_src_col() == token.get_src_col()
                        && tokens
                            .get(index.saturating_add(1))
                            .is_none_or(|next| next.get_dst_line() != line);
                    !covers_line
                }
                None => true,
            };
            if keep {
                tokens[kept] = token;
                kept = kept.saturating_add(1);
            }
        }
        tokens.truncate(kept);
        parts.tokens = tokens.into_boxed_slice();
        map = parts.into();
        map.to_json_string()
    });
    EmitResult { code: codegen_ret.code, source_map }
}

/// Error type for instrumentation failures.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum InstrumentError {
    /// The source could not be parsed.
    ParseError(String),
    /// The instrumenter does not return this error: the coverage setup is part
    /// of the AST, so no placement step can fail.
    #[deprecated(note = "the instrumenter no longer returns this error")]
    PreambleError(String),
    /// The coverage variable is not a standalone safe JavaScript identifier.
    InvalidCoverageVariable(String),
    /// Two options cannot apply to one run. The text names the conflict.
    IncompatibleOptions(String),
    /// The TypeScript strip pass produced diagnostics. Only emitted when
    /// `InstrumentOptions::typescript` is set, which needs the `typescript`
    /// feature. The variant is in every build. The vector
    /// contains one entry per transformer diagnostic so callers can
    /// surface them individually instead of string-scraping a joined
    /// message.
    TransformError(Vec<String>),
}

impl std::fmt::Display for InstrumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParseError(msg) => write!(f, "parse error: {msg}"),
            #[expect(deprecated, reason = "the variant stays printable until it is removed")]
            Self::PreambleError(msg) => write!(f, "coverage preamble error: {msg}"),
            Self::TransformError(msgs) => write!(f, "transform error: {}", msgs.join("; ")),
            Self::IncompatibleOptions(msg) => write!(f, "incompatible options: {msg}"),
            Self::InvalidCoverageVariable(name) => {
                write!(
                    f,
                    "invalid coverage variable: {name:?} must be a standalone JavaScript identifier that is not inherited from Object.prototype"
                )
            }
        }
    }
}

impl std::error::Error for InstrumentError {}
