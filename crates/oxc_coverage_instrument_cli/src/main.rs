//! CLI for the oxc-coverage suite.
//!
//! Two invocation shapes:
//!
//! Instrument (default, also via the explicit `instrument` subcommand). Options
//! go before or after FILE, and `--` ends them:
//!   `oxc-coverage-instrument FILE`                  # instrument, print to stdout
//!   `oxc-coverage-instrument FILE -o OUTPUT`        # instrument, write to file
//!   `oxc-coverage-instrument FILE --coverage-map`   # print coverage map JSON
//!   `oxc-coverage-instrument FILE --source-map`     # include source map
//!   `oxc-coverage-instrument FILE --compat istanbul` # match istanbul-lib-instrument
//!   `oxc-coverage-instrument FILE --strip-typescript` # remove TypeScript syntax
//!   `oxc-coverage-instrument --coverage-map -- FILE` # FILE can start with `-`
//!
//! Report (consumes a `coverage-final.json`):
//!   `oxc-coverage-instrument report --format text COVERAGE.json`
//!   `oxc-coverage-instrument report --format text-summary COVERAGE.json`
//!   `oxc-coverage-instrument report --format json-summary COVERAGE.json -o summary.json`
//!   `oxc-coverage-instrument report --format lcov --root /repo COVERAGE.json -o lcov.info`
//!   `oxc-coverage-instrument report --format cobertura --root /repo COVERAGE.json -o cobertura.xml`
//!   `oxc-coverage-instrument report --format html --root /repo COVERAGE.json --output-dir coverage/`

use std::{
    env,
    ffi::OsString,
    fmt, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use fallow_coverage_extensions::{ExtensionOptions, WallTimeOptions, instrument};
use oxc_coverage_instrument::{
    CompatProfile, InstrumentOptions, InstrumentResult, TypeScriptOptions,
};
use oxc_coverage_reports::{
    CoverageMap, Format, ReportNode,
    html::{self, HtmlOptions, WallTimeStore},
    summarize,
};
use oxc_coverage_types::parse_coverage_map_validated;

/// Name of the global the instrumented code writes into when
/// `--coverage-variable` is absent.
const DEFAULT_COVERAGE_VARIABLE: &str = "__coverage__";

/// Each value of `--compat` with the profile that it selects. The usage text and
/// the error for an unknown value take the names from this table.
const COMPAT_PROFILES: &[(&str, CompatProfile)] = &[("istanbul", CompatProfile::Istanbul)];

/// `--threshold` default: percentage at or above which html cells render green.
const DEFAULT_GREEN_THRESHOLD: f64 = 80.0;

/// Exit code for line coverage below `--fail-under`.
const EXIT_COVERAGE_THRESHOLD: u8 = 2;

/// Exit code for a valid coverage map that contains no files, or for
/// `--fail-under` with a report that contains no files.
const EXIT_EMPTY_COVERAGE: u8 = 3;

/// Write a line to stderr. `eprintln!` panics when the reader closed the pipe,
/// which replaces the exit code of the command, so this macro ignores the
/// error.
macro_rules! diagnostic {
    ($($arg:tt)*) => {{
        let _ = writeln!(io::stderr(), $($arg)*);
    }};
}

struct InstrumentArgs {
    filename: String,
    flags: InstrumentFlags,
}

/// The options of the instrument command.
struct InstrumentFlags {
    output_file: Option<String>,
    coverage_map_only: bool,
    source_map: bool,
    coverage_variable: String,
    compat: Option<CompatProfile>,
    strip_typescript: bool,
    wall_time: Option<WallTimeOptions>,
}

impl InstrumentFlags {
    fn new() -> Self {
        Self {
            output_file: None,
            coverage_map_only: false,
            source_map: false,
            coverage_variable: DEFAULT_COVERAGE_VARIABLE.to_string(),
            compat: None,
            strip_typescript: false,
            wall_time: None,
        }
    }

    fn validate_output_options(&self) -> Result<(), ExitCode> {
        if !self.coverage_map_only {
            return Ok(());
        }
        if self.output_file.is_some() {
            diagnostic!("error: --coverage-map cannot be combined with -o or --output");
            return Err(ExitCode::FAILURE);
        }
        if self.source_map {
            diagnostic!("error: --coverage-map cannot be combined with --source-map");
            return Err(ExitCode::FAILURE);
        }
        Ok(())
    }
}

/// The report that `--format` selects.
#[derive(Clone, Copy)]
enum ReportTarget {
    /// A report that goes to stdout or to the `-o` file.
    Stream(Format),
    /// The directory tree of the html reporter.
    Html,
}

impl ReportTarget {
    fn parse(name: &str) -> Option<Self> {
        if name == "html" { Some(Self::Html) } else { Format::parse(name).map(Self::Stream) }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Stream(format) => format.as_str(),
            Self::Html => "html",
        }
    }

    fn is_html(self) -> bool {
        matches!(self, Self::Html)
    }
}

struct ReportArgs {
    coverage_file: String,
    output_file: Option<String>,
    /// `--output-dir` (html only). Defaults to `coverage/`.
    output_dir: PathBuf,
    target: ReportTarget,
    /// Root directory used to relativize `SF:` (lcov) and `<class filename>`
    /// (cobertura) paths, and to resolve relative `file.path` entries to disk
    /// when rendering the html source view. Defaults to the current working
    /// directory.
    root_dir: PathBuf,
    /// `--threshold` (html only). Percentage at or above which html cells
    /// render green; also the number quoted in the index page's
    /// "N of M files fall below the X% coverage threshold" sentence.
    green_threshold: f64,
    /// `--wall-time-file` (html only). JSON form of
    /// `globalThis.__fallow_wall_time__` from the same run as the coverage map.
    wall_time_file: Option<String>,
    /// Aggregate line-coverage floor. When supplied, reports still render,
    /// then the process exits with [`EXIT_COVERAGE_THRESHOLD`] if total line
    /// coverage is below the configured percentage.
    fail_under: Option<f64>,
}

struct ReportArgsDraft {
    coverage_file: Option<String>,
    output_file: Option<String>,
    output_dir: Option<PathBuf>,
    target: Option<ReportTarget>,
    root_dir: Option<PathBuf>,
    green_threshold: f64,
    threshold_was_set: bool,
    wall_time_file: Option<String>,
    fail_under: Option<f64>,
}

impl ReportArgsDraft {
    fn new() -> Self {
        Self {
            coverage_file: None,
            output_file: None,
            output_dir: None,
            target: None,
            root_dir: None,
            green_threshold: DEFAULT_GREEN_THRESHOLD,
            threshold_was_set: false,
            wall_time_file: None,
            fail_under: None,
        }
    }

    fn set_format(&mut self, value: &str) -> Result<(), ExitCode> {
        self.target = Some(ReportTarget::parse(value).ok_or_else(|| {
            diagnostic!(
                "error: unknown format '{value}'. Supported: text, text-summary, json-summary, lcov, cobertura, html"
            );
            ExitCode::FAILURE
        })?);
        Ok(())
    }

    fn set_coverage_file(&mut self, value: &str) -> Result<(), ExitCode> {
        if self.coverage_file.is_some() {
            diagnostic!("error: only one coverage file may be supplied (got '{value}')");
            return Err(ExitCode::FAILURE);
        }
        self.coverage_file = Some(value.to_owned());
        Ok(())
    }

    fn set_threshold(&mut self, value: &str) -> Result<(), ExitCode> {
        self.green_threshold = parse_percentage(value, "--threshold")?;
        self.threshold_was_set = true;
        Ok(())
    }

    fn set_fail_under(&mut self, value: &str) -> Result<(), ExitCode> {
        self.fail_under = Some(parse_percentage(value, "--fail-under")?);
        Ok(())
    }

    fn finish(self) -> Result<ReportArgs, ExitCode> {
        let target = self.target.unwrap_or(ReportTarget::Stream(Format::Text));
        self.validate_output_options(target)?;

        let coverage_file = self.coverage_file.ok_or_else(|| {
            diagnostic!("error: report requires a coverage-final.json path");
            print_report_usage();
            ExitCode::FAILURE
        })?;

        let root_dir = self.root_dir.unwrap_or_else(|| {
            env::current_dir().unwrap_or_else(|e| {
                diagnostic!(
                    "warning: cannot determine current working directory ({e}); lcov/cobertura/html paths will not be relativized"
                );
                PathBuf::new()
            })
        });

        Ok(ReportArgs {
            coverage_file,
            output_file: self.output_file,
            output_dir: self.output_dir.unwrap_or_else(|| PathBuf::from("coverage")),
            target,
            root_dir,
            green_threshold: self.green_threshold,
            wall_time_file: self.wall_time_file,
            fail_under: self.fail_under,
        })
    }

    fn validate_output_options(&self, target: ReportTarget) -> Result<(), ExitCode> {
        if target.is_html() && self.output_file.is_some() {
            diagnostic!(
                "error: --format {} produces a directory tree; use --output-dir instead of -o",
                target.as_str()
            );
            return Err(ExitCode::FAILURE);
        }
        if !target.is_html() && self.output_dir.is_some() {
            diagnostic!(
                "error: --output-dir is only valid for multi-file formats (html); use -o for --format {}",
                target.as_str()
            );
            return Err(ExitCode::FAILURE);
        }
        // `--threshold` reaches only the html reporter, so accepting it on any
        // other format would silently do nothing.
        if self.threshold_was_set && !target.is_html() {
            diagnostic!(
                "error: --threshold only applies to --format html; remove it or switch formats"
            );
            return Err(ExitCode::FAILURE);
        }
        if self.wall_time_file.is_some() && !target.is_html() {
            diagnostic!(
                "error: --wall-time-file only applies to --format html; remove it or switch formats"
            );
            return Err(ExitCode::FAILURE);
        }

        Ok(())
    }
}

fn main() -> ExitCode {
    // `env::args` panics on an argument that is not valid Unicode.
    let args: Vec<String> = match env::args_os().map(OsString::into_string).collect() {
        Ok(args) => args,
        Err(arg) => {
            diagnostic!("error: argument is not valid Unicode: {}", arg.display());
            return ExitCode::FAILURE;
        }
    };
    match dispatch(&args) {
        Ok(code) | Err(code) => code,
    }
}

fn dispatch(args: &[String]) -> Result<ExitCode, ExitCode> {
    if args.len() < 2 || args[1] == "--help" || args[1] == "-h" {
        print_usage();
        return Ok(ExitCode::SUCCESS);
    }
    if args[1] == "--version" || args[1] == "-V" {
        print_version()?;
        return Ok(ExitCode::SUCCESS);
    }

    match args[1].as_str() {
        "report" => parse_report_args(&args[2..]).map(|a| run_report(&a)),
        "instrument" => parse_instrument_args(&args[2..]).map(|a| run_instrument(&a)),
        _ => parse_instrument_args(&args[1..]).map(|a| run_instrument(&a)),
    }
}

/// Record the one positional argument of the instrument command.
fn set_instrument_file(filename: &mut Option<String>, value: &str) -> Result<(), ExitCode> {
    if filename.is_some() {
        diagnostic!("error: unexpected argument: {value}");
        print_instrument_usage();
        return Err(ExitCode::FAILURE);
    }
    *filename = Some(value.to_owned());
    Ok(())
}

fn parse_instrument_args(args: &[String]) -> Result<InstrumentArgs, ExitCode> {
    let mut filename = None;
    let mut flags = InstrumentFlags::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => flags.output_file = Some(take_value(args, &mut i, "--output")?),
            "--coverage-map" => flags.coverage_map_only = true,
            "--source-map" => flags.source_map = true,
            "--coverage-variable" => {
                flags.coverage_variable = take_value(args, &mut i, "--coverage-variable")?;
            }
            "--compat" => {
                let value = take_value(args, &mut i, "--compat")?;
                flags.compat = Some(parse_compat_profile(&value)?);
            }
            "--strip-typescript" => flags.strip_typescript = true,
            "--wall-time" => {
                if flags.wall_time.is_none() {
                    flags.wall_time = Some(WallTimeOptions::default());
                }
            }
            "--wall-time-sample-rate" => {
                let raw = take_value(args, &mut i, "--wall-time-sample-rate")?;
                let rate = parse_sample_rate(&raw)?;
                flags.wall_time = Some(WallTimeOptions::new(rate));
            }
            "--version" | "-V" => {
                print_version()?;
                return Err(ExitCode::SUCCESS);
            }
            "--help" | "-h" => {
                print_instrument_usage();
                return Err(ExitCode::SUCCESS);
            }
            "--" => {
                for value in &args[i + 1..] {
                    set_instrument_file(&mut filename, value)?;
                }
                break;
            }
            other if other.starts_with('-') => {
                diagnostic!("error: unknown option: {other}");
                print_instrument_usage();
                return Err(ExitCode::FAILURE);
            }
            other => set_instrument_file(&mut filename, other)?,
        }
        i += 1;
    }

    let Some(filename) = filename else {
        diagnostic!("error: instrument requires a file argument");
        print_instrument_usage();
        return Err(ExitCode::FAILURE);
    };
    flags.validate_output_options()?;
    Ok(InstrumentArgs { filename, flags })
}

fn parse_report_args(args: &[String]) -> Result<ReportArgs, ExitCode> {
    let mut report = ReportArgsDraft::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" | "-f" => {
                let value = take_value(args, &mut i, "--format")?;
                report.set_format(&value)?;
            }
            "-o" | "--output" => report.output_file = Some(take_value(args, &mut i, "--output")?),
            "--output-dir" => {
                report.output_dir = Some(PathBuf::from(take_value(args, &mut i, "--output-dir")?));
            }
            "--root" => report.root_dir = Some(PathBuf::from(take_value(args, &mut i, "--root")?)),
            "--threshold" => {
                let value = take_value(args, &mut i, "--threshold")?;
                report.set_threshold(&value)?;
            }
            "--wall-time-file" => {
                report.wall_time_file = Some(take_value(args, &mut i, "--wall-time-file")?);
            }
            "--fail-under" => {
                let value = take_value(args, &mut i, "--fail-under")?;
                report.set_fail_under(&value)?;
            }
            "--help" | "-h" => {
                print_report_usage();
                return Err(ExitCode::SUCCESS);
            }
            other if other.starts_with('-') => {
                diagnostic!("error: unknown option: {other}");
                print_report_usage();
                return Err(ExitCode::FAILURE);
            }
            other => report.set_coverage_file(other)?,
        }
        i += 1;
    }

    report.finish()
}

fn take_value(args: &[String], i: &mut usize, flag: &str) -> Result<String, ExitCode> {
    *i += 1;
    if *i < args.len() {
        Ok(args[*i].clone())
    } else {
        diagnostic!("error: {flag} requires a value");
        Err(ExitCode::FAILURE)
    }
}

/// `true` when the token has a path separator, a leading `~`, or a file
/// extension.
///
/// A bare word (`inst`, `repot`) is far more likely a mistyped subcommand than
/// a filename the user meant, which is what the caller uses this to decide.
fn looks_like_path(s: &str) -> bool {
    s.contains('/') || s.contains('\\') || s.starts_with('~') || Path::new(s).extension().is_some()
}

fn parse_percentage(value: &str, flag: &str) -> Result<f64, ExitCode> {
    let parsed = value.parse::<f64>().map_err(|_| {
        diagnostic!("error: {flag} must be a number between 0 and 100, got '{value}'");
        ExitCode::FAILURE
    })?;
    // `f64::from_str` accepts `nan`, `inf` and `-inf`; reject them before the
    // range check, which silently returns false for NaN.
    if !parsed.is_finite() {
        diagnostic!("error: {flag} must be a finite number between 0 and 100, got '{value}'");
        return Err(ExitCode::FAILURE);
    }
    if !(0.0..=100.0).contains(&parsed) {
        diagnostic!("error: {flag} {parsed} is outside [0, 100]; pick a percentage in that range");
        return Err(ExitCode::FAILURE);
    }
    Ok(parsed)
}

fn parse_compat_profile(value: &str) -> Result<CompatProfile, ExitCode> {
    COMPAT_PROFILES.iter().find(|(name, _)| *name == value).map(|(_, profile)| *profile).ok_or_else(
        || {
            diagnostic!(
                "error: unknown compat profile '{value}'. Supported: {}",
                compat_profile_names()
            );
            ExitCode::FAILURE
        },
    )
}

fn compat_profile_names() -> String {
    COMPAT_PROFILES.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
}

fn parse_sample_rate(value: &str) -> Result<f64, ExitCode> {
    let parsed = value.parse::<f64>().map_err(|_| {
        diagnostic!("error: --wall-time-sample-rate must be a number in (0, 1], got '{value}'");
        ExitCode::FAILURE
    })?;
    if !parsed.is_finite() || parsed <= 0.0 || parsed > 1.0 {
        diagnostic!(
            "error: --wall-time-sample-rate must be a finite number in (0, 1], got '{value}'"
        );
        return Err(ExitCode::FAILURE);
    }
    let stride = (1.0 / parsed).round();
    if !stride.is_finite() || stride < 1.0 || stride > f64::from(i32::MAX) {
        diagnostic!("error: --wall-time-sample-rate stride exceeds {}, got '{value}'", i32::MAX);
        return Err(ExitCode::FAILURE);
    }
    Ok(parsed)
}

fn run_instrument(cli: &InstrumentArgs) -> ExitCode {
    let source = match fs::read_to_string(&cli.filename) {
        Ok(s) => s,
        Err(e) => {
            diagnostic!("error: cannot read {}: {e}", cli.filename);
            // A bare token like `totally-unknown` lands here when the user
            // mistyped a subcommand, so name the real ones rather than leave
            // them chasing a phantom file path.
            if e.kind() == io::ErrorKind::NotFound && !looks_like_path(&cli.filename) {
                diagnostic!(
                    "       (not a known subcommand either; expected `instrument`, `report`, or a file path)"
                );
            }
            return ExitCode::FAILURE;
        }
    };

    let opts = InstrumentOptions::default()
        .with_coverage_variable(cli.flags.coverage_variable.clone())
        .with_source_map(cli.flags.source_map)
        .with_compat(cli.flags.compat)
        .with_typescript(cli.flags.strip_typescript.then(TypeScriptOptions::new));
    let extensions = ExtensionOptions::default().with_wall_time(cli.flags.wall_time);

    let result = match instrument(&source, &cli.filename, &opts, &extensions) {
        Ok(r) => r,
        Err(e) => {
            diagnostic!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    if cli.flags.coverage_map_only {
        return print_coverage_map(&result);
    }
    write_outputs(cli, &result)
}

fn run_report(args: &ReportArgs) -> ExitCode {
    let map = match read_coverage_map(args) {
        Ok(map) => map,
        Err(code) => return code,
    };

    match args.target {
        ReportTarget::Html => render_html_report(args, &map),
        ReportTarget::Stream(format) => render_report_stream(args, format, &summarize(&map)),
    }
}

fn read_coverage_map(args: &ReportArgs) -> Result<CoverageMap, ExitCode> {
    let json = match fs::read_to_string(&args.coverage_file) {
        Ok(s) => s,
        Err(e) => {
            diagnostic!("error: cannot read {}: {e}", args.coverage_file);
            return Err(ExitCode::FAILURE);
        }
    };
    let map = match parse_coverage_map_validated(&json) {
        Ok(m) => m,
        Err(e) => {
            diagnostic!("error: {} is not a valid coverage-final.json ({e})", args.coverage_file);
            return Err(ExitCode::FAILURE);
        }
    };
    if map.is_empty() {
        diagnostic!("error: {} contains no files", args.coverage_file);
        return Err(ExitCode::from(EXIT_EMPTY_COVERAGE));
    }

    Ok(map)
}

fn read_wall_time(path: &str) -> Result<WallTimeStore, ExitCode> {
    let json = fs::read_to_string(path).map_err(|e| {
        diagnostic!("error: cannot read {path}: {e}");
        ExitCode::FAILURE
    })?;
    WallTimeStore::from_json(&json).map_err(|e| {
        diagnostic!("error: {path} is not a valid wall-time file ({e})");
        ExitCode::FAILURE
    })
}

fn render_html_report(args: &ReportArgs, map: &CoverageMap) -> ExitCode {
    let mut html_opts = match HtmlOptions::new(args.green_threshold) {
        Ok(opts) => opts,
        Err(e) => {
            diagnostic!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(path) = &args.wall_time_file {
        match read_wall_time(path) {
            Ok(store) => html_opts = html_opts.with_wall_time(store),
            Err(code) => return code,
        }
    }
    let root = match html::write(map, &args.root_dir, &args.output_dir, &html_opts) {
        Ok(root) => root,
        Err(e) => {
            diagnostic!("error: failed to render report: {e}");
            return ExitCode::FAILURE;
        }
    };
    diagnostic!("HTML report written to {}", args.output_dir.display());
    apply_fail_under(&root, args.fail_under)
}

fn render_report_stream(args: &ReportArgs, format: Format, root: &ReportNode) -> ExitCode {
    if let Some(path) = &args.output_file {
        let mut file = match fs::File::create(path) {
            Ok(f) => f,
            Err(e) => {
                diagnostic!("error: cannot write {path}: {e}");
                return ExitCode::FAILURE;
            }
        };
        if let Err(e) = format.write(root, &args.root_dir, &mut file) {
            diagnostic!("error: failed to render report: {e}");
            return ExitCode::FAILURE;
        }
    } else {
        let stdout = io::stdout();
        let mut handle = stdout.lock();
        let written = format.write(root, &args.root_dir, &mut handle);
        if let Err(e) = written.and_then(|()| handle.flush()) {
            diagnostic!("error: failed to render report: {e}");
            return ExitCode::FAILURE;
        }
    }
    apply_fail_under(root, args.fail_under)
}

/// `root` is the tree that the report shows, so the gate and the report agree.
fn apply_fail_under(root: &ReportNode, fail_under: Option<f64>) -> ExitCode {
    if let Some(floor) = fail_under {
        // The HTML report remaps the map, and the remap can drop each file.
        if root.children().is_empty() {
            diagnostic!("error: the report contains no files, so --fail-under has no coverage");
            return ExitCode::from(EXIT_EMPTY_COVERAGE);
        }
        let actual = root.summary.lines.pct;
        if actual < floor {
            diagnostic!("coverage {actual:.2}% is below --fail-under {floor:.2}%");
            return ExitCode::from(EXIT_COVERAGE_THRESHOLD);
        }
    }
    ExitCode::SUCCESS
}

fn print_coverage_map(result: &InstrumentResult) -> ExitCode {
    match serde_json::to_string_pretty(&result.coverage_map) {
        Ok(json) => write_stdout(format_args!("{json}\n")).err().unwrap_or(ExitCode::SUCCESS),
        Err(e) => {
            diagnostic!("error: failed to serialize coverage map: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write_outputs(cli: &InstrumentArgs, result: &InstrumentResult) -> ExitCode {
    if let Some(path) = &cli.flags.output_file {
        if let Err(code) = write_code_and_map(path, &cli.filename, result) {
            return code;
        }
    } else if let Err(code) = write_stdout(format_args!("{}", result.code)) {
        return code;
    }

    if let Some(sm) = &result.source_map
        && let Err(code) = write_or_print_source_map(cli.flags.output_file.as_deref(), sm)
    {
        return code;
    }

    ExitCode::SUCCESS
}

fn write_code_and_map(
    path: &str,
    filename: &str,
    result: &InstrumentResult,
) -> Result<(), ExitCode> {
    if let Err(e) = fs::write(path, &result.code) {
        diagnostic!("error: cannot write {path}: {e}");
        return Err(ExitCode::FAILURE);
    }
    let map_path = format!("{path}.map.json");
    let map_json = serde_json::to_string_pretty(&result.coverage_map).map_err(|e| {
        diagnostic!("error: failed to serialize coverage map: {e}");
        ExitCode::FAILURE
    })?;
    if let Err(e) = fs::write(&map_path, map_json) {
        diagnostic!("error: cannot write {map_path}: {e}");
        return Err(ExitCode::FAILURE);
    }
    diagnostic!("Instrumented: {filename} \u{2192} {path}");
    diagnostic!("Coverage map: {map_path}");
    Ok(())
}

fn write_or_print_source_map(output_file: Option<&str>, sm: &str) -> Result<(), ExitCode> {
    match output_file {
        Some(out) => {
            let sm_path = format!("{out}.map");
            if let Err(e) = fs::write(&sm_path, sm) {
                diagnostic!("error: cannot write {sm_path}: {e}");
                return Err(ExitCode::FAILURE);
            }
            diagnostic!("Source map: {sm_path}");
        }
        None => {
            if let Err(e) = writeln!(io::stderr(), "{sm}") {
                diagnostic!("error: cannot write the source map to stderr: {e}");
                return Err(ExitCode::FAILURE);
            }
        }
    }
    Ok(())
}

/// Write `text` to stdout. The flush reports the error of a write that stdout
/// still buffers, which is otherwise lost at the exit of the process.
fn write_stdout(text: fmt::Arguments<'_>) -> Result<(), ExitCode> {
    let mut stdout = io::stdout().lock();
    stdout.write_fmt(text).and_then(|()| stdout.flush()).map_err(|e| {
        diagnostic!("error: cannot write to stdout: {e}");
        ExitCode::FAILURE
    })
}

fn print_version() -> Result<(), ExitCode> {
    write_stdout(format_args!("oxc-coverage-instrument {}\n", env!("CARGO_PKG_VERSION")))
}

fn print_usage() {
    diagnostic!(
        "oxc-coverage-instrument {}
Istanbul-compatible JS/TS coverage instrumentation and reporting using Oxc

USAGE:
    oxc-coverage-instrument [instrument] [options] <file> [options]
    oxc-coverage-instrument report --format <fmt> <coverage.json> [options]

INSTRUMENT OPTIONS:
    -o, --output <file>          Write instrumented code to file (default: stdout)
                                 Also writes <file>.map.json with the coverage map.
    --coverage-map               Print only the coverage map JSON
    --source-map                 Generate source map
    --coverage-variable <name>   Coverage variable name (default: __coverage__)
    --compat <profile>           Match the coverage data of another instrumenter: {compat_profiles}
    --strip-typescript           Remove TypeScript syntax from the output (default: keep it)
    --                           End the options, so that the file name can start with `-`

INSTRUMENT OPTIONS (FALLOW EXTENSION):
    --wall-time                  Enable per-function wall-time sampling (default: 0.01)
    --wall-time-sample-rate <r>  Enable wall-time sampling at rate r in (0, 1]

REPORT OPTIONS:
    -f, --format <fmt>           Output format: text (default), text-summary, json-summary, lcov, cobertura, html
    -o, --output <file>          Write report to file (default: stdout). Not valid for --format html.
    --output-dir <dir>           Output directory for multi-file formats (html). Default: ./coverage
    --root <dir>                 Root directory used to relativize source paths and resolve html source view (default: cwd)
    --threshold <pct>            Percentage at or above which html-report cells render green
                                 (0-100, default: 80). Cells below this go amber down to 50%
                                 and red below 50%. Affects display only; does not gate the
                                 process exit code. Rejected on non-html formats.
    --wall-time-file <file>      Wall-time samples to show in the html report: the JSON form of
                                 globalThis.__fallow_wall_time__ from the same run as the
                                 coverage file. Rejected on non-html formats.
    --fail-under <pct>           Render the report, then exit 2 if the aggregate line coverage
                                 that it shows is below this percentage. Works with every format.

SOURCE MAPS:
    When the coverage file has inputSourceMap entries, html remaps them and shows
    original source positions. The other formats do not remap: they show the paths and
    positions of the generated code. The totals and the --fail-under result can differ.

GLOBAL OPTIONS:
    -V, --version                Print version
    -h, --help                   Print help",
        env!("CARGO_PKG_VERSION"),
        compat_profiles = compat_profile_names()
    );
}

fn print_instrument_usage() {
    diagnostic!(
        "oxc-coverage-instrument instrument

USAGE:
    oxc-coverage-instrument [instrument] [options] <file> [options]

OPTIONS:
    -o, --output <file>          Write instrumented code to file (default: stdout)
                                 Also writes <file>.map.json with the coverage map.
    --coverage-map               Print only the coverage map JSON
    --source-map                 Generate source map
    --coverage-variable <name>   Coverage variable name (default: __coverage__)
    --compat <profile>           Match the coverage data of another instrumenter: {compat_profiles}
    --strip-typescript           Remove TypeScript syntax from the output (default: keep it)
    --                           End the options, so that the file name can start with `-`
    -V, --version                Print version
    -h, --help                   Print this help

OPTIONS (FALLOW EXTENSION):
    --wall-time                  Enable per-function wall-time sampling (default: 0.01)
    --wall-time-sample-rate <r>  Enable wall-time sampling at rate r in (0, 1]",
        compat_profiles = compat_profile_names()
    );
}

fn print_report_usage() {
    diagnostic!(
        "oxc-coverage-instrument report

USAGE:
    oxc-coverage-instrument report --format <fmt> <coverage.json> [options]

OPTIONS:
    -f, --format <fmt>           Output format: text (default), text-summary, json-summary, lcov, cobertura, html
    -o, --output <file>          Write report to file (default: stdout). Not valid for --format html.
    --output-dir <dir>           Output directory for multi-file formats (html). Default: ./coverage
    --root <dir>                 Root directory used to relativize source paths and resolve html source view (default: cwd)
    --threshold <pct>            Percentage at or above which html-report cells render green
                                 (0-100, default: 80). Cells below this go amber down to 50%
                                 and red below 50%. Affects display only; does not gate the
                                 process exit code. Rejected on non-html formats.
    --wall-time-file <file>      Wall-time samples to show in the html report: the JSON form of
                                 globalThis.__fallow_wall_time__ from the same run as the
                                 coverage file. Rejected on non-html formats.
    --fail-under <pct>           Render the report, then exit 2 if the aggregate line coverage
                                 that it shows is below this percentage. Works with every format.
    -h, --help                   Print this help

SOURCE MAPS:
    When the coverage file has inputSourceMap entries, html remaps them and shows
    original source positions. The other formats do not remap: they show the paths and
    positions of the generated code. The totals and the --fail-under result can differ."
    );
}

#[cfg(test)]
mod tests {
    use super::{parse_instrument_args, parse_percentage};

    #[test]
    fn instrument_option_before_the_file_consumes_a_value_that_starts_with_a_dash() {
        let args = ["-o", "-out.js", "app.js", "--source-map"].map(str::to_owned);
        let parsed = parse_instrument_args(&args).unwrap();
        assert_eq!(parsed.filename, "app.js");
        assert_eq!(parsed.flags.output_file.as_deref(), Some("-out.js"));
        assert!(parsed.flags.source_map);

        // `--` as a value does not end the options.
        let args = ["app.js", "-o", "--", "--source-map"].map(str::to_owned);
        let parsed = parse_instrument_args(&args).unwrap();
        assert_eq!(parsed.flags.output_file.as_deref(), Some("--"));
        assert!(parsed.flags.source_map);
    }

    #[test]
    fn parse_percentage_accepts_bounds_and_rejects_invalid_values() {
        assert_eq!(parse_percentage("0", "--threshold").unwrap().to_bits(), 0.0_f64.to_bits());
        assert_eq!(parse_percentage("50.5", "--fail-under").unwrap().to_bits(), 50.5_f64.to_bits());
        assert_eq!(parse_percentage("100", "--threshold").unwrap().to_bits(), 100.0_f64.to_bits());

        for bad in ["high", "-1", "100.1", "250", "nan", "NaN", "inf", "-inf"] {
            assert!(
                parse_percentage(bad, "--threshold").is_err(),
                "expected `{bad}` to be rejected"
            );
        }
    }
}
