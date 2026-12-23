//! Convert V8 UTF-16 range coverage into Istanbul `FileCoverage`.
//!
//! Thin orchestrator that combines this crate's AST-traversal pass
//! ([`crate::instrument::collect_for_v8_to_istanbul`]) with
//! `oxc_coverage_v8::apply_v8_coverage_with_class_members` for the V8-range intersection and
//! `oxc_coverage_v8`'s source-map extraction helpers for the inline /
//! external `//# sourceMappingURL=` trailer.
//!
//! For the user-facing description of the V8-to-Istanbul mapping, the CJS
//! wrapper offset semantics, and the per-arm `body_byte_span` resolution, see
//! the `oxc_coverage_v8` crate documentation.

use std::collections::BTreeMap;

pub use oxc_coverage_v8::{V8CoverageRange, V8FunctionCoverage};

use oxc_coverage_types::FileCoverage;
use oxc_coverage_v8::{
    apply_v8_coverage_with_class_members, extract_external_source_mapping_url,
    extract_inline_source_map,
};
use oxc_span::Span;

use crate::instrument::{InstrumentSourceType, collect_for_v8_to_istanbul};
use crate::source_text::LineIndex;

/// Errors produced by the V8-to-Istanbul conversion.
#[derive(Debug)]
pub enum V8ToIstanbulError {
    /// The source could not be parsed.
    Parse(String),
}

impl std::fmt::Display for V8ToIstanbulError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
}

impl std::error::Error for V8ToIstanbulError {}

/// Options for [`v8_to_istanbul_with_options`].
///
/// ```
/// use oxc_coverage_instrument::V8ToIstanbulOptions;
///
/// let options = V8ToIstanbulOptions::default().with_wrapper_length_utf16(62);
/// assert!(options.track_optional_chain);
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct V8ToIstanbulOptions {
    /// The UTF-16 length of the wrapper before the source, for producers that
    /// report wrapper-shifted ranges. Defaults to `0`.
    pub wrapper_length_utf16: u32,
    /// Explicit parser source type. When unset, infer it from the filename.
    pub source_type: Option<InstrumentSourceType>,
    /// Record receiver-safe optional chains (`?.`) as `optional-chain`
    /// branches. Defaults to `true`.
    pub track_optional_chain: bool,
    /// Record `||=`, `&&=` and `??=` as `binary-expr` branches. V8 has no
    /// range for the right side, so that arm never has a hit. Defaults to
    /// `true`.
    pub track_logical_assignment: bool,
    /// Class method names to leave out of the coverage.
    pub ignore_class_methods: Vec<String>,
    /// Leave out the code that Vite adds to a module: rewritten imports and
    /// exports, the `import.meta.env` assignment, and in-source tests
    /// (`if (import.meta.vitest)`). Defaults to `false`.
    pub ignore_vite_code: bool,
    /// Read the `ignore start` and `ignore stop` comments in the source.
    /// Defaults to `true`.
    ///
    /// Set this to `false` when a transform wrote the source, and read the
    /// comments in the original text. A transform can remove an `ignore stop`
    /// comment at the end of a block. The `ignore start` comment then ignores
    /// the rest of the file.
    pub read_range_hints: bool,
    /// Give the first path of an `if` with two paths the location of the body
    /// of the `if`. Defaults to `false`, which gives it the location of the
    /// whole `if`, as Istanbul does.
    ///
    /// Use this to find out if the body has a position in the original source.
    pub if_body_location: bool,
}

impl Default for V8ToIstanbulOptions {
    fn default() -> Self {
        Self {
            wrapper_length_utf16: 0,
            source_type: None,
            track_optional_chain: true,
            track_logical_assignment: true,
            ignore_class_methods: Vec::new(),
            ignore_vite_code: false,
            read_range_hints: true,
            if_body_location: false,
        }
    }
}

impl V8ToIstanbulOptions {
    /// Set [`V8ToIstanbulOptions::wrapper_length_utf16`].
    #[must_use]
    pub const fn with_wrapper_length_utf16(mut self, wrapper_length_utf16: u32) -> Self {
        self.wrapper_length_utf16 = wrapper_length_utf16;
        self
    }

    /// Set [`V8ToIstanbulOptions::source_type`].
    #[must_use]
    pub const fn with_source_type(mut self, source_type: Option<InstrumentSourceType>) -> Self {
        self.source_type = source_type;
        self
    }

    /// Set [`V8ToIstanbulOptions::track_optional_chain`].
    #[must_use]
    pub const fn with_track_optional_chain(mut self, track: bool) -> Self {
        self.track_optional_chain = track;
        self
    }

    /// Set [`V8ToIstanbulOptions::track_logical_assignment`].
    #[must_use]
    pub const fn with_track_logical_assignment(mut self, track: bool) -> Self {
        self.track_logical_assignment = track;
        self
    }

    /// Set [`V8ToIstanbulOptions::ignore_class_methods`].
    #[must_use]
    pub fn with_ignore_class_methods(mut self, names: Vec<String>) -> Self {
        self.ignore_class_methods = names;
        self
    }

    /// Set [`V8ToIstanbulOptions::ignore_vite_code`].
    #[must_use]
    pub const fn with_ignore_vite_code(mut self, ignore: bool) -> Self {
        self.ignore_vite_code = ignore;
        self
    }

    /// Set [`V8ToIstanbulOptions::read_range_hints`].
    #[must_use]
    pub const fn with_read_range_hints(mut self, read: bool) -> Self {
        self.read_range_hints = read;
        self
    }

    /// Set [`V8ToIstanbulOptions::if_body_location`].
    #[must_use]
    pub const fn with_if_body_location(mut self, if_body_location: bool) -> Self {
        self.if_body_location = if_body_location;
        self
    }
}

/// Convert V8 function coverage into Istanbul `FileCoverage`.
///
/// `wrapper_length_utf16` is an explicit UTF-16 code-unit base for coverage producers
/// that report wrapper-shifted ranges. Pass 0 for source-relative Node inspector
/// coverage.
///
/// Statement and function counts come from the smallest V8 range that contains
/// the location. A branch arm gets the count of its own V8 range. An arm with
/// no range gets a count from its parent range, as `apply_v8_coverage` in
/// `oxc_coverage_v8` describes. When the source carries an
/// inline `//# sourceMappingURL=data:application/json;base64,...` comment, the
/// embedded map is decoded and attached as `inputSourceMap` so the result
/// chains cleanly into [`crate::remap_coverage`].
///
/// A private class method (`#name() {}`) gets its own `fnMap` entry named
/// `#name`, because V8 reports a function range for it. Istanbul
/// instrumentation gives a private method no `fnMap` entry, so
/// [`crate::instrument()`] does not record one.
///
/// To resolve an external `//# sourceMappingURL=foo.js.map` reference rather
/// than the inline data-URL form, use [`v8_to_istanbul_with_loader`] and
/// supply a loader that reads the map JSON from disk (or fetches it).
///
/// # Errors
///
/// Returns [`V8ToIstanbulError::Parse`] if `source` cannot be parsed.
pub fn v8_to_istanbul(
    source: &str,
    filename: &str,
    functions: &[V8FunctionCoverage],
    wrapper_length_utf16: u32,
) -> Result<FileCoverage, V8ToIstanbulError> {
    v8_to_istanbul_with_loader(source, filename, functions, wrapper_length_utf16, |_| None)
}

/// Like [`v8_to_istanbul`], but with a loader for external `sourceMappingURL`
/// references.
///
/// When the source carries a `//# sourceMappingURL=` trailer that is not an
/// inline `data:application/json` URL, the loader is called with the URL as
/// reported by the trailer (e.g. `foo.js.map`, `https://cdn.example/x.js.map`).
/// Returning `Some(json)` attaches the parsed map as `inputSourceMap` on the
/// result so a subsequent [`crate::remap_coverage`] resolves
/// positions back to the original source in one chained call. Returning
/// `None` leaves `inputSourceMap` unset.
///
/// The loader is sync and infallible: side channels (disk I/O errors, HTTP
/// failures) collapse to `None`. Caller-side URL resolution (relative paths,
/// http schemes, file:// URIs) is intentionally not handled here.
///
/// # Example
///
/// ```
/// use oxc_coverage_instrument::{V8CoverageRange, V8FunctionCoverage, v8_to_istanbul_with_loader};
///
/// let source = "const x = 1;\n//# sourceMappingURL=app.js.map\n";
/// let functions = vec![V8FunctionCoverage {
///     function_name: String::new(),
///     ranges: vec![V8CoverageRange { start_offset: 0, end_offset: source.len() as u32, count: 1 }],
///     is_block_coverage: false,
/// }];
///
/// // Loader keyed on the trailer URL; here we just keep one map in-memory,
/// // but a real caller would read from disk relative to `filename`.
/// let map_json = r#"{"version":3,"sources":["src/app.ts"],"mappings":"AAAA","names":[]}"#;
/// let fc = v8_to_istanbul_with_loader(source, "app.js", &functions, 0, |url| {
///     if url == "app.js.map" { Some(map_json.to_string()) } else { None }
/// })
/// .unwrap();
///
/// // The loader-supplied map is attached and can be chained into remap_coverage.
/// assert!(fc.input_source_map.is_some());
/// ```
///
/// # Errors
///
/// Returns [`V8ToIstanbulError::Parse`] if `source` cannot be parsed.
pub fn v8_to_istanbul_with_loader<L>(
    source: &str,
    filename: &str,
    functions: &[V8FunctionCoverage],
    wrapper_length_utf16: u32,
    loader: L,
) -> Result<FileCoverage, V8ToIstanbulError>
where
    L: Fn(&str) -> Option<String>,
{
    let options = V8ToIstanbulOptions::default().with_wrapper_length_utf16(wrapper_length_utf16);
    let mut file_coverage = v8_to_istanbul_with_options(source, filename, functions, &options)?;

    if file_coverage.input_source_map.is_none() {
        if let Some(inline_map) = extract_inline_source_map(source) {
            file_coverage.input_source_map = Some(inline_map);
        } else if let Some(url) = extract_external_source_mapping_url(source)
            && let Some(json) = loader(url)
        {
            file_coverage.input_source_map = serde_json::from_str::<serde_json::Value>(&json).ok();
        }
    }

    Ok(file_coverage)
}

/// Like [`v8_to_istanbul`], with a [`V8ToIstanbulOptions`] argument. It does
/// not read the `sourceMappingURL` trailer: a host that passes options has the
/// source map, and sets `inputSourceMap` itself.
///
/// # Errors
///
/// Returns [`V8ToIstanbulError::Parse`] if `source` cannot be parsed.
pub fn v8_to_istanbul_with_options(
    source: &str,
    filename: &str,
    functions: &[V8FunctionCoverage],
    options: &V8ToIstanbulOptions,
) -> Result<FileCoverage, V8ToIstanbulError> {
    let collected = collect_for_v8_to_istanbul(source, filename, options)
        .map_err(|e| V8ToIstanbulError::Parse(e.to_string()))?;
    let mut file_coverage = collected.coverage_map;
    apply_v8_coverage_with_class_members(
        &mut file_coverage,
        source,
        functions,
        options.wrapper_length_utf16,
        &collected.arm_body_byte_spans,
        &collected.class_members,
    );
    if options.if_body_location {
        locate_if_bodies(&mut file_coverage, &collected.lines, &collected.arm_body_byte_spans);
    }
    Ok(file_coverage)
}

fn locate_if_bodies(
    coverage: &mut FileCoverage,
    lines: &LineIndex,
    arm_body_byte_spans: &BTreeMap<String, Vec<(u32, u32)>>,
) {
    for (id, branch) in &mut coverage.branch_map {
        if branch.branch_type == "if"
            && let [body, _] = &mut branch.locations[..]
            && let Some([(start, end), _]) = arm_body_byte_spans.get(id).map(Vec::as_slice)
        {
            *body = lines.location(Span::new(*start, *end));
        }
    }
}
