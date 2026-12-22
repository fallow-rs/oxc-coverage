//! Top-level instrumentation API.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
use oxc_transformer::{
    DecoratorOptions, JsxOptions, TransformOptions, Transformer, TypeScriptOptions,
};

use crate::adapter::{EagerGate, SatelliteHooks, file_coverage};
use crate::coverage_builder::build_file_coverage;
use crate::coverage_json::coverage_json;
#[cfg(feature = "function-identity")]
use crate::function_identity::build_function_identity_map;
use crate::source_text::LineIndex;
use crate::v8_to_istanbul::V8ToIstanbulOptions;
use crate::vite_code::ViteCode;
use crate::wall_time::{HelperSite, WallTimePass, hooks as wall_time_hooks};
#[cfg(feature = "wall-time")]
pub use crate::wall_time::{WALL_TIME_VARIABLE, WallTimeOptions};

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

/// Options for the `instrument` function.
#[derive(Debug, Clone)]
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
    /// Input source map JSON string from a prior transformation (e.g., TypeScript -> JS).
    /// When provided, this is stored on the `FileCoverage` as `inputSourceMap` so
    /// downstream tools (nyc, istanbul-reports) can chain back to the original source.
    pub input_source_map: Option<String>,
    /// When true AND [`InstrumentOptions::input_source_map`] is set, compose the
    /// input source map into the coverage map during instrumentation instead of
    /// embedding it for downstream composition. Has no effect when
    /// `input_source_map` is `None`.
    ///
    /// See [Composing an input source map](crate#composing-an-input-source-map)
    /// for what this changes about the emitted map and counters.
    ///
    /// Defaults to `false`.
    pub compose_input_source_map: bool,
    /// When true (the default), the output source map is composed with
    /// [`InstrumentOptions::input_source_map`], so it maps the instrumented
    /// code to the original source.
    ///
    /// Set to false when the host chains source maps itself, as Vite and
    /// Rollup do. The output map then maps the instrumented code to `source`.
    /// A host that chains an already composed map applies the input map twice.
    pub compose_output_source_map: bool,
    /// How range ends resolve when
    /// [`InstrumentOptions::compose_input_source_map`] is set.
    ///
    /// Defaults to [`RangeEnds::NextToken`], the rule of
    /// `istanbul-lib-source-maps`.
    pub range_ends: RangeEnds,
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
    /// emitted and no `optional-chain` branch is registered. This matches
    /// `istanbul-lib-instrument` byte-for-byte on `?.` and avoids the
    /// per-operand helper-call overhead in optional-chain-dense hot paths.
    /// Statement, function, and other branch coverage are unaffected.
    ///
    /// Defaults to `true`.
    pub track_optional_chain: bool,
    /// Class method names to exclude from coverage instrumentation.
    /// Matches Istanbul's `ignoreClassMethods` behavior for class methods and
    /// named function expressions with a matching id.
    pub ignore_class_methods: Vec<String>,
    /// When true, run `oxc_transformer`'s TypeScript-strip pass on the parsed
    /// AST before coverage instrumentation. Set this when passing raw
    /// TypeScript source that has not been pre-transformed by Babel / tsc /
    /// esbuild.
    ///
    /// See [TypeScript and decorators](crate#typescript-and-decorators) for the
    /// positions the stripped output reports and what happens to raw TypeScript
    /// when this is left off.
    ///
    /// Defaults to `false`, for callers that supply JavaScript already
    /// transformed by Babel / tsc / esbuild.
    pub strip_typescript: bool,
    /// How decorator syntax is handled by the strip pass. See
    /// [`DecoratorMode`] for the variants and their semantics. Has no effect
    /// unless `strip_typescript` is also true.
    ///
    /// Defaults to [`DecoratorMode::PassThrough`]: decorator syntax flows
    /// through verbatim and a downstream tool is responsible for lowering it.
    pub decorator_mode: DecoratorMode,
    /// Whether the source is compiled under [`strictNullChecks`]. Only
    /// consulted when `decorator_mode` is
    /// [`DecoratorMode::ExperimentalWithMetadata`], where it decides how a
    /// nullable union is written into the emitted `design:type` metadata.
    ///
    /// See [TypeScript and decorators](crate#typescript-and-decorators) for the
    /// consumers that read that metadata and why a mismatch is silent.
    ///
    /// Defaults to `true`, matching both the oxc default and `tsc` under
    /// `strict`.
    ///
    /// [`strictNullChecks`]: https://www.typescriptlang.org/tsconfig#strictNullChecks
    pub strict_null_checks: bool,
    /// When true, attach an optional `x_fallow_functionMap` overlay to the
    /// resulting `FileCoverage`. The overlay carries a stable
    /// `fallow:fn:<hex>` identity per function, keyed by the same ids as
    /// `fnMap`, derived from `(path, name, decl span, loc span)`. Standard
    /// Istanbul consumers ignore the `x_`-prefixed field; downstream
    /// code-quality tools (Fallow et al.) use it to join AST inventories,
    /// runtime coverage, and source-mapped positions across runs without
    /// reconstructing identity from `(path, name, line, column)` after the
    /// fact.
    ///
    /// Defaults to `false`, which keeps the serialized map to the fields
    /// Istanbul consumers expect.
    ///
    /// Available with the `function-identity` crate feature.
    #[cfg(feature = "function-identity")]
    pub function_identity_overlay: bool,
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
    /// Opt-in per-function wall-time instrumentation. When set, eligible
    /// function bodies are wrapped to sample total wall time and self time
    /// into `globalThis.__fallow_wall_time__[path]`.
    ///
    /// Defaults to `None`, which emits no timing wrapper or helper.
    ///
    /// Available with the `wall-time` crate feature.
    #[cfg(feature = "wall-time")]
    pub wall_time: Option<WallTimeOptions>,
}

/// How `strip_typescript` handles decorator syntax.
///
/// The Rust API uses a single enum so invalid combinations (e.g. "emit
/// metadata without lowering decorators") are unrepresentable; the
/// upstream `oxc_transformer` decorator pass is gated on legacy-mode being
/// on, and metadata emission is only meaningful when lowering is active.
///
/// The napi surface keeps the two-optional-boolean shape
/// (`experimentalDecorators` + `emitDecoratorMetadata`) familiar from
/// `tsconfig.json` and reconstructs this enum on the adapter side,
/// returning a JS `Error` for the invalid combination instead of silently
/// promoting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecoratorMode {
    /// Decorator syntax flows through verbatim. A downstream tool (Babel,
    /// tsc, esbuild) is expected to lower it.
    #[default]
    PassThrough,
    /// Lower TypeScript `experimentalDecorators` syntax (the
    /// `@Injectable()` / `@Controller()` style used by NestJS, Angular,
    /// class-validator, TypeORM) into runtime `_decorate(...)` calls. No
    /// `design:type` / `design:paramtypes` / `design:returntype` metadata
    /// is emitted. Mirrors `experimentalDecorators: true` +
    /// `emitDecoratorMetadata: false` in `tsconfig.json`.
    ///
    /// The transformer emits ES module imports from
    /// `@oxc-project/runtime/helpers/*` at the top of the file; consumers
    /// must install `@oxc-project/runtime` (or provide an equivalent
    /// shim). See the README for details and troubleshooting.
    Experimental,
    /// Lower experimental decorators AND emit TypeScript-style decorator
    /// metadata (`design:type`, `design:paramtypes`, `design:returntype`)
    /// as `_decorateMetadata(...)` calls alongside each decorated class /
    /// method / property / accessor. Required for NestJS dependency
    /// injection, TypeORM column type inference, and class-validator's
    /// metadata-driven validation. Mirrors `experimentalDecorators: true`
    /// + `emitDecoratorMetadata: true` in `tsconfig.json`.
    ///
    /// Same `@oxc-project/runtime` requirement as [`Self::Experimental`].
    ExperimentalWithMetadata,
}

impl DecoratorMode {
    /// Whether legacy decorator lowering should be enabled on the upstream
    /// transformer (i.e. `DecoratorOptions::legacy`).
    #[must_use]
    pub const fn legacy(self) -> bool {
        matches!(self, Self::Experimental | Self::ExperimentalWithMetadata)
    }

    /// Whether `design:type` / `design:paramtypes` / `design:returntype`
    /// metadata should be emitted alongside lowered decorators.
    #[must_use]
    pub const fn emit_metadata(self) -> bool {
        matches!(self, Self::ExperimentalWithMetadata)
    }
}

impl Default for InstrumentOptions {
    fn default() -> Self {
        Self {
            compat: None,
            source_type: None,
            coverage_variable: "__coverage__".to_string(),
            source_map: false,
            input_source_map: None,
            compose_input_source_map: false,
            compose_output_source_map: true,
            range_ends: RangeEnds::default(),
            report_logic: false,
            track_optional_chain: true,
            ignore_class_methods: Vec::new(),
            strip_typescript: false,
            decorator_mode: DecoratorMode::PassThrough,
            strict_null_checks: true,
            #[cfg(feature = "function-identity")]
            function_identity_overlay: false,
            name_callback_arguments: false,
            if_consequent_location: false,
            #[cfg(feature = "wall-time")]
            wall_time: None,
        }
    }
}

/// Consuming builder over [`InstrumentOptions::default`], one method per field.
///
/// Struct-literal construction stays available, but it breaks whenever a new
/// option is added; chaining off `default()` does not.
///
/// ```
/// use oxc_coverage_instrument::InstrumentOptions;
///
/// let options = InstrumentOptions::default()
///     .with_coverage_variable("__my_coverage__".to_string())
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
    pub fn with_input_source_map(mut self, input_source_map: Option<String>) -> Self {
        self.input_source_map = input_source_map;
        self
    }

    /// Set [`InstrumentOptions::compose_input_source_map`].
    #[must_use]
    pub fn with_compose_input_source_map(mut self, compose: bool) -> Self {
        self.compose_input_source_map = compose;
        self
    }

    /// Set [`InstrumentOptions::compose_output_source_map`].
    #[must_use]
    pub fn with_compose_output_source_map(mut self, compose: bool) -> Self {
        self.compose_output_source_map = compose;
        self
    }

    /// Set [`InstrumentOptions::range_ends`].
    #[must_use]
    pub const fn with_range_ends(mut self, range_ends: RangeEnds) -> Self {
        self.range_ends = range_ends;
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

    /// Set [`InstrumentOptions::strip_typescript`].
    #[must_use]
    pub fn with_strip_typescript(mut self, strip: bool) -> Self {
        self.strip_typescript = strip;
        self
    }

    /// Set [`InstrumentOptions::decorator_mode`].
    #[must_use]
    pub fn with_decorator_mode(mut self, mode: DecoratorMode) -> Self {
        self.decorator_mode = mode;
        self
    }

    /// Set [`InstrumentOptions::strict_null_checks`].
    #[must_use]
    pub fn with_strict_null_checks(mut self, strict_null_checks: bool) -> Self {
        self.strict_null_checks = strict_null_checks;
        self
    }

    /// Set [`InstrumentOptions::function_identity_overlay`].
    #[cfg(feature = "function-identity")]
    #[must_use]
    pub fn with_function_identity_overlay(mut self, overlay: bool) -> Self {
        self.function_identity_overlay = overlay;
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

    /// Set [`InstrumentOptions::wall_time`].
    #[cfg(feature = "wall-time")]
    #[must_use]
    pub const fn with_wall_time(mut self, wall_time: Option<WallTimeOptions>) -> Self {
        self.wall_time = wall_time;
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
    /// Pre-serialized JSON of `coverage_map`. Produced once internally for the
    /// coverage data of the setup and the hash guard, then exposed here
    /// so language bindings (napi-rs, etc.) and downstream JSON sinks can avoid
    /// a second serialization of the same `BTreeMap` tree.
    pub coverage_map_json: String,
    /// The hash of `coverage_map_json` that the instrumented code stores as
    /// `hash` on the runtime coverage object. The pair of path and hash
    /// identifies the coverage map that a set of runtime counters belongs to.
    pub coverage_hash: String,
    /// Output source map JSON string (only present if `InstrumentOptions::source_map` is true).
    pub source_map: Option<String>,
    /// Unhandled pragma comments found during instrumentation.
    /// Contains `/* istanbul ignore ... */` and `/* v8 ignore ... */` comments
    /// that were not processed. Callers should decide whether to warn or error.
    pub unhandled_pragmas: Vec<UnhandledPragma>,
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
    /// With `InstrumentOptions::wall_time`, this is the result of a new
    /// semantic pass over the instrumented program, so the ids differ from
    /// the ids of the scoping the host passed in.
    pub scoping: Scoping,
    /// Istanbul-compatible coverage metadata for the mutated program.
    pub coverage_map: FileCoverage,
    /// Pre-serialized form of `coverage_map`, as embedded in the setup.
    pub coverage_map_json: String,
    /// The hash of `coverage_map_json` that the setup stores as `hash` on the
    /// runtime coverage object.
    pub coverage_hash: String,
    /// `false` when an ignore-file pragma suppresses the whole program. The
    /// program is then unchanged and `coverage_map` is empty.
    pub instrumented: bool,
    /// Coverage pragma comments that were found but not handled.
    pub unhandled_pragmas: Vec<UnhandledPragma>,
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
        x_fallow_function_map,
    } = coverage;
    input_source_map.is_some()
        || x_fallow_function_map.is_some()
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
/// - `InstrumentError::InvalidWallTimeSampleRate` (`wall-time` feature) if
///   `InstrumentOptions::wall_time` has a non-finite rate, a rate outside
///   `(0.0, 1.0]`, or a rounded stride larger than `i32::MAX`
/// - [`InstrumentError::ParseError`] if `source` cannot be parsed
/// - [`InstrumentError::TransformError`] if
///   [`InstrumentOptions::strip_typescript`] is set and the strip pass reports
///   an error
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
    validate_coverage_variable(options)?;
    wall_time_hooks::validate_options(options)?;
    let allocator = Allocator::default();
    let mut parsed = parse_program(&allocator, source, filename, options.source_type)?;
    let prepared_input_source_map = prepare_input_source_map(options);

    let (pragmas, unhandled_pragmas) = PragmaMap::from_program(
        &parsed.program,
        source,
        options.compat == Some(CompatProfile::Istanbul),
    );
    // The strip pass inside `prepare_scoping` rewrites the body of a concise
    // arrow whose expression is a TypeScript wrapper (`(x: number) => x as T`)
    // down to the inner expression, which is all the span that survives. Giving
    // those bodies their block wrapper here, while the spans are still the ones
    // the source wrote, keeps the arrow's `fnMap` `loc` and its statement entry
    // whole. Nothing else between parse and traverse moves a span, so the
    // non-stripping paths leave the wrapping to the traverse itself.
    //
    // Wrapping is only half of the shape change: the `return` that keeps the
    // arrow yielding its value is formed on the way out of the coverage
    // traverse. An ignore-file pragma returns from
    // `instrument_program_with_pragmas` before that traverse, so wrapping there
    // would emit `(x) => { x; }` and silently return `undefined`. The gate below
    // mirrors that early return: pre-expand only when the traverse will follow.
    let pre_expanded_arrows = if options.strip_typescript && !pragmas.ignore_file {
        pre_expand_concise_arrow_bodies(&allocator, &mut parsed.program)
    } else {
        PreExpandedArrows::default()
    };
    let scoping = prepare_scoping(&allocator, filename, &mut parsed.program, options)?;
    let program_result = instrument_program_with_pragmas(InstrumentProgramInput {
        allocator: &allocator,
        program: &mut parsed.program,
        scoping,
        pragmas,
        unhandled_pragmas,
        pre_expanded_arrows,
        source,
        filename,
        options,
        prepared_input_source_map: prepared_input_source_map.as_ref(),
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

    if !instrumented && !options.strip_typescript {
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
        oxc_coverage_source_maps::finalize_generated_source_map(
            sm,
            prepared_input_source_map.as_ref().filter(|_| options.compose_output_source_map),
            options.input_source_map.as_deref().filter(|_| options.compose_output_source_map),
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

struct InstrumentProgramInput<'src, 'arena, 'a> {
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
    /// Whether the caller gives the returned scoping to a host. The wall-time
    /// helpers register no semantic data, so a host gets the scoping of a new
    /// semantic pass when they are present.
    host_owns_scoping: bool,
}

fn instrument_program_with_pragmas(
    input: InstrumentProgramInput<'_, '_, '_>,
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
        host_owns_scoping,
    } = input;
    validate_coverage_variable(options)?;
    wall_time_hooks::validate_options(options)?;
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
        let coverage_hash = djb31_hex(&coverage_map_json);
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
    // Empty in a build without the extension.
    let extension_suffixes = wall_time_hooks::reserved_binding_suffixes(options);
    let bindings = CoverageBindings::resolve(filename, &scoping, extension_suffixes);
    let eager_remapper =
        options.compose_input_source_map.then_some(prepared_input_source_map).flatten();
    let hooks = SatelliteHooks {
        eager: eager_remapper.map(|remapper| EagerGate::new(remapper, &lines)),
        wall_time: WallTimePass::new(
            allocator,
            bindings.coverage_function(),
            wall_time_hooks::is_enabled(options),
        ),
    };
    let TransformOutput { mut scoping, metadata, setup, hooks } = instrument_counters(
        allocator,
        program,
        scoping,
        TransformInput {
            pragmas,
            pre_expanded_arrows,
            bindings: &bindings,
            options: kernel_options(options),
        },
        hooks,
    );
    let transform_fn_count = metadata.functions.len();
    let mut coverage_map = file_coverage(filename, metadata, &lines);
    // Before the composition, so the ids of the overlay come from the
    // positions in `source`, as they do when a caller instruments and then
    // remaps. The remap does not rewrite the overlay.
    add_function_identity_overlay(&mut coverage_map, options, &hooks);
    let coverage_map = compose_coverage_map(coverage_map, options, prepared_input_source_map);
    // Serialize once and reuse it for the hash guard and the coverage data of
    // the setup.
    let coverage_map_json = serialize_coverage_map(&coverage_map);
    let coverage_hash = djb31_hex(&coverage_map_json);
    let coverage_json = if may_need_template_escape(&coverage_map) {
        CoverageJson::new(&coverage_map_json)
    } else {
        CoverageJson::without_template_escapes(&coverage_map_json)
    };
    let inserted = insert_coverage_setup(
        allocator,
        program,
        &mut scoping,
        &setup,
        &SetupInputs {
            path: &coverage_map.path,
            hash: &coverage_hash,
            coverage_variable: &options.coverage_variable,
            coverage_json,
        },
    );
    let has_helpers = wall_time_hooks::insert_helpers(
        allocator,
        program,
        inserted,
        options,
        &HelperSite {
            path: &coverage_map.path,
            coverage_hash: &coverage_hash,
            cov_fn_name: bindings.coverage_function(),
            function_count: transform_fn_count.max(coverage_map.fn_map.len()),
        },
    )?;
    // The helpers register no scope, symbol or reference.
    if has_helpers && host_owns_scoping {
        scoping = SemanticBuilder::new().build(program).semantic.into_scoping();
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
    kernel::TransformOptions {
        report_logic: options.report_logic,
        track_optional_chain: options.track_optional_chain && !istanbul_compat,
        track_logical_assignment: !istanbul_compat,
        istanbul_compat,
        ignore_class_methods: options.ignore_class_methods.clone(),
        name_callback_arguments: options.name_callback_arguments,
        if_consequent_location: options.if_consequent_location && !istanbul_compat,
        // Istanbul gives a private method no fnMap entry.
        record_private_methods: false,
        // Only the V8 path reads the arm bodies.
        record_arm_bodies: false,
    }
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
/// setup nodes have empty spans, so a printer emits no source-map segment for
/// them and the mappings of the original nodes need no adjustment. The
/// returned scoping describes the instrumented program.
///
/// # Errors
///
/// - [`InstrumentError::InvalidCoverageVariable`] when the configured
///   coverage variable is not a safe standalone JavaScript identifier
/// - `InstrumentError::InvalidWallTimeSampleRate` (`wall-time` feature) when
///   `InstrumentOptions::wall_time` has an invalid sample rate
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
        host_owns_scoping: true,
    })
}

fn validate_coverage_variable(options: &InstrumentOptions) -> Result<(), InstrumentError> {
    if is_safe_coverage_variable(&options.coverage_variable) {
        return Ok(());
    }
    Err(InstrumentError::InvalidCoverageVariable(options.coverage_variable.clone()))
}

fn prepare_scoping<'arena>(
    allocator: &'arena Allocator,
    filename: &str,
    program: &mut Program<'arena>,
    options: &InstrumentOptions,
) -> Result<Scoping, InstrumentError> {
    // `with_enum_eval` pre-computes TypeScript enum member values into `Scoping`.
    // Since oxc 0.140 the transformer asserts on it when lowering an `enum`, so
    // this is required on the scoping handed to `strip_typescript_pass` below.
    // The V8-collect path builds its own scoping for the traverse pass only, and
    // never reaches the transformer, so it does not pay for enum evaluation.
    let scoping =
        SemanticBuilder::new().with_enum_eval(true).build(program).semantic.into_scoping();
    if !options.strip_typescript {
        return Ok(scoping);
    }
    strip_typescript_pass(allocator, filename, program, scoping, options)
}

/// Run `oxc_transformer`'s TypeScript-strip pass on the parsed program in
/// place. Returns the updated `Scoping` produced by the transformer (the
/// semantic state changes as type-only nodes are removed). Surviving nodes
/// retain their original `Span` values, so positions still refer to the
/// original TypeScript source offsets.
///
/// # Errors
///
/// Returns [`InstrumentError::TransformError`] if the transformer reports a
/// diagnostic at error severity.
fn strip_typescript_pass<'arena>(
    allocator: &'arena Allocator,
    filename: &str,
    program: &mut Program<'arena>,
    scoping: Scoping,
    options: &InstrumentOptions,
) -> Result<Scoping, InstrumentError> {
    // `JsxOptions::default()` calls `JsxOptions::enable()`, which would
    // rewrite `<div>` to `React.createElement` / `_jsx` on `.tsx` input.
    // Strip-pass only removes type syntax; JSX must round-trip unchanged
    // so codegen can emit it verbatim. Pin the JSX pass off explicitly.
    // `typescript` is also listed explicitly so a future change to
    // `TransformOptions::default()` cannot silently alter the strip pass.
    //
    // `decorator` defaults to `legacy: false, emit_decorator_metadata: false`,
    // which makes the decorator pass a no-op (syntax flows through verbatim).
    // Callers can opt into legacy lowering and metadata emission via
    // `InstrumentOptions::decorator_mode`, and control how nullable unions are
    // written into that metadata via `InstrumentOptions::strict_null_checks`.
    let transform_options = TransformOptions {
        typescript: TypeScriptOptions::default(),
        jsx: JsxOptions::disable(),
        decorator: DecoratorOptions {
            legacy: options.decorator_mode.legacy(),
            emit_decorator_metadata: options.decorator_mode.emit_metadata(),
            strict_null_checks: options.strict_null_checks,
        },
        ..TransformOptions::default()
    };
    let transformer = Transformer::new(allocator, Path::new(filename), &transform_options);
    let ret = transformer.build_with_scoping(scoping, program);
    // `diagnostics` carries warnings as well as errors, so gate on error
    // severity: a warning-only transform is not a failure.
    if ret.diagnostics.has_errors() {
        return Err(InstrumentError::TransformError(
            ret.diagnostics.errors().map(|e| format!("{e}")).collect::<Vec<_>>(),
        ));
    }
    Ok(ret.scoping)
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
    // As in `strip_typescript_pass`: gate on error severity, not on any diagnostic.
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
    let composes_output = options.source_map && options.compose_output_source_map;
    if !options.compose_input_source_map && !composes_output {
        return None;
    }
    options
        .input_source_map
        .as_deref()
        .and_then(oxc_coverage_source_maps::PositionRemapper::from_json)
        .map(|remapper| remapper.with_range_ends(options.range_ends))
}

/// Add the `x_fallow_functionMap` overlay when
/// [`InstrumentOptions::function_identity_overlay`] is set.
///
/// The eager gate folds two functions with different identities onto one
/// declaration. The deferred `merge_functions` rule drops the whole overlay
/// for that conflict, and so does this function.
#[cfg(feature = "function-identity")]
fn add_function_identity_overlay(
    coverage_map: &mut FileCoverage,
    options: &InstrumentOptions,
    hooks: &SatelliteHooks<'_, '_>,
) {
    if options.function_identity_overlay {
        let conflict = hooks.eager.as_ref().is_some_and(|eager| eager.function_overlay_conflict);
        coverage_map.x_fallow_function_map = (!conflict)
            .then(|| build_function_identity_map(&coverage_map.path, &coverage_map.fn_map));
    }
}

/// A build without the `function-identity` feature writes no overlay.
#[cfg(not(feature = "function-identity"))]
#[inline]
const fn add_function_identity_overlay(
    _coverage_map: &mut FileCoverage,
    _options: &InstrumentOptions,
    _hooks: &SatelliteHooks<'_, '_>,
) {
}

/// Compose `coverage_map` with the input source map when
/// [`InstrumentOptions::compose_input_source_map`] is set.
fn compose_coverage_map(
    mut coverage_map: FileCoverage,
    options: &InstrumentOptions,
    prepared_input_source_map: Option<&oxc_coverage_source_maps::PositionRemapper>,
) -> FileCoverage {
    // Fold the embedded `inputSourceMap` in before the map is serialized into
    // the coverage data of the setup, so the runtime `__coverage__`
    // ships original-source positions and a later `remap_coverage` is a no-op.
    // Ordered after the function-identity overlay so the overlay's ids stay
    // derived from pre-remap positions, which is what instrument-then-remap
    // produces (the remap pipeline does not rewrite the overlay). An unusable
    // input map yields `None` here, leaving the embedded map in place for the
    // lazy remap path.
    if options.compose_input_source_map
        && options.input_source_map.is_some()
        && let Some(composed) =
            prepared_input_source_map.and_then(|prepared| prepared.remap_coverage(&coverage_map))
    {
        return composed;
    }

    if let Some(input_sm) = options.input_source_map.as_deref() {
        coverage_map.input_source_map = serde_json::from_str(input_sm).ok();
    }

    coverage_map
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
}

/// Parse, scan pragmas, traverse the AST, and build the `FileCoverage` map
/// without performing codegen, preamble emission, or coverage-map JSON
/// serialization. This is the visit-only path `v8_to_istanbul` uses; the
/// codegen + preamble + hash work that `instrument()` performs is dead work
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

    let (mut pragmas, _unhandled_pragmas) = PragmaMap::from_program(&parsed.program, source, false);
    if pragmas.ignore_file {
        return Ok(V8CollectResult {
            coverage_map: empty_coverage(filename),
            arm_body_byte_spans: BTreeMap::new(),
            class_members: ClassMemberSpans::default(),
        });
    }

    let mut vite_code = if options.ignore_vite_code {
        ViteCode::collect(&parsed.program)
    } else {
        ViteCode::default()
    };
    pragmas.ignore_ranges(std::mem::take(&mut vite_code.ignored));
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let class_members = ClassMemberCollector::collect(&parsed.program);

    // This path prints no code, so the generated names need no collision
    // check against the bindings of the program.
    let bindings = CoverageBindings::unchecked(filename);
    let transform_options = kernel::TransformOptions {
        // This path emits no runtime helper, only the location maps that V8
        // UTF-16 ranges intersect against.
        track_optional_chain: options.track_optional_chain,
        track_logical_assignment: options.track_logical_assignment,
        ignore_class_methods: options.ignore_class_methods.clone(),
        // V8 reports a function range for a private method, so the method
        // needs its own fnMap entry. Without it, a consumer cannot match that
        // range to the method.
        record_private_methods: true,
        // `v8_to_istanbul` resolves arm 0 of an `if` through the arm bodies,
        // so the location shape does not change the counts.
        record_arm_bodies: true,
        // The other semantics keep their defaults: Istanbul naming for callback arguments, whose fnMap
        // names reach consumers that match a function entry on its name, and
        // the whole `if` as the location of arm 0.
        ..kernel::TransformOptions::default()
    };
    let TransformOutput { metadata, .. } = instrument_counters(
        &allocator,
        &mut parsed.program,
        scoping,
        TransformInput {
            pragmas,
            // V8-collect parses and traverses in one step, with no strip pass
            // in between, so no arrow body is wrapped ahead of the traverse.
            pre_expanded_arrows: PreExpandedArrows::default(),
            bindings: &bindings,
            options: transform_options,
        },
        // V8-collect composes no input source map and emits no code.
        SatelliteHooks { eager: None, wall_time: WallTimePass::new(&allocator, "", false) },
    );

    // A branch with no arm gets no entry in the coverage map, but keeps its
    // id. The keys here use the same ids, so they match the entries that
    // remain.
    let arm_body_byte_spans = collect_arm_body_byte_spans(&metadata);
    let lines = LineIndex::new(source);
    let mut coverage_map = file_coverage(filename, metadata, &lines);
    remove_vite_locations(&mut coverage_map, &lines, &vite_code);
    Ok(V8CollectResult { coverage_map, arm_body_byte_spans, class_members })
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
                prop.computed.then(|| prop.key.span()),
                prop.value.as_ref().map(GetSpan::span),
            ),
            AstKind::AccessorProperty(prop) => self.push_member(
                prop.r#static,
                prop.computed.then(|| prop.key.span()),
                prop.value.as_ref().map(GetSpan::span),
            ),
            AstKind::MethodDefinition(method) => {
                self.push_member(method.r#static, method.computed.then(|| method.key.span()), None);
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
    EmitResult { code: codegen_ret.code, source_map: codegen_ret.map.map(|sm| sm.to_json_string()) }
}

/// Error type for instrumentation failures.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum InstrumentError {
    /// The source could not be parsed.
    ParseError(String),
    /// The instrumenter no longer returns this error: the coverage setup is
    /// part of the AST, so no placement step can fail.
    #[deprecated(note = "the instrumenter no longer returns this error")]
    PreambleError(String),
    /// The coverage variable is not a standalone safe JavaScript identifier.
    InvalidCoverageVariable(String),
    /// The wall-time sample rate is outside `(0.0, 1.0]` or below the minimum
    /// representable stride (`1 / i32::MAX`).
    #[cfg(feature = "wall-time")]
    InvalidWallTimeSampleRate(f64),
    /// The TypeScript strip pass produced diagnostics. Only emitted when
    /// `InstrumentOptions::strip_typescript` is enabled. The vector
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
            Self::InvalidCoverageVariable(name) => {
                write!(
                    f,
                    "invalid coverage variable: {name:?} must be a standalone JavaScript identifier that is not inherited from Object.prototype"
                )
            }
            #[cfg(feature = "wall-time")]
            Self::InvalidWallTimeSampleRate(rate) => {
                write!(
                    f,
                    "invalid wall-time sample rate: {rate} must be a finite number in (0, 1] with stride at most {}",
                    i32::MAX
                )
            }
        }
    }
}

impl std::error::Error for InstrumentError {}
