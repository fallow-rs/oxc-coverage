//! Coverage summaries and reporters for the oxc-coverage suite.
//!
//! This crate is a partial Rust port of [`istanbul-lib-report`][lib-report] and
//! [`istanbul-reports`][reports], with only the reporters below.
//! [`summarize`] turns a [`CoverageMap`] into a folder and file [`ReportNode`]
//! tree with a [`CoverageSummary`] per node.
//! Each reporter module writes such a tree in one of the Istanbul-compatible
//! formats.
//!
//! A custom reporter implements [`Visitor`] and passes it to [`walk`].
//!
//! Available reporters:
//!
//! - [`text`]: console table with per-folder / per-file rows, without ANSI
//!   colors.
//! - [`text_summary`]: one line for each of the four metrics, useful for piping
//!   to a PR comment or CI summary.
//! - [`json_summary`]: `coverage-summary.json` shape of Istanbul, for scripts,
//!   badges, and dashboard tools.
//! - [`lcov`]: LCOV `tracefile` consumed by Codecov, Coveralls, and the
//!   `lcov`/`genhtml` toolchain.
//! - [`cobertura`]: Cobertura XML consumed by GitLab MR widget, Jenkins,
//!   Azure DevOps, and Codecov.
//! - `html`: self-contained directory of HTML pages with per-file source
//!   gutter. This reporter is available with the `html` Cargo feature. It ships
//!   sortable index tables, an auto/light/dark theme toggle, and a strict
//!   Content-Security-Policy so the report performs zero outbound network
//!   requests. The `highlight` Cargo feature adds server-side syntax
//!   highlighting via [syntect].
//!
//! [syntect]: https://docs.rs/syntect
//!
//! # Example
//!
//! ```
//! use oxc_coverage_types::parse_coverage_map;
//! use oxc_coverage_reports::{json_summary, summarize};
//!
//! let map = parse_coverage_map(r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#).unwrap();
//! let root = summarize(&map);
//! let mut buf = Vec::new();
//! json_summary::write(&root, &mut buf).unwrap();
//! assert!(String::from_utf8(buf).unwrap().contains("\"total\""));
//! ```
//!
//! [lib-report]: https://github.com/istanbuljs/istanbuljs/tree/istanbul-lib-report-v3.0.1/packages/istanbul-lib-report
//! [reports]: https://github.com/istanbuljs/istanbuljs/tree/istanbul-reports-v3.2.0/packages/istanbul-reports

pub mod cobertura;
mod escape;
#[cfg(feature = "html")]
pub mod html;
pub mod json_summary;
pub mod lcov;
mod projection;
mod summarizer;
mod summary;
pub mod text;
pub mod text_summary;
mod tree;
mod visitor;

use std::path::Path;

pub use oxc_coverage_types::CoverageMap;
pub use summarizer::summarize;
pub use summary::{CoverageSummary, Metric};
pub use tree::{NodeKind, ReportNode};
pub use visitor::{Visitor, walk};

/// A reporter that writes one stream, selected at runtime, typically from a CLI
/// flag.
///
/// The html reporter writes a directory tree, so it is not a `Format`. Call
/// `html::write`, which the `html` Cargo feature adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// Fixed-width console table, one row per folder and file. See [`text`].
    Text,
    /// One line for each of the four metrics. See [`text_summary`].
    TextSummary,
    /// `coverage-summary.json`. See [`json_summary`].
    JsonSummary,
    /// LCOV tracefile. See [`lcov`].
    Lcov,
    /// Cobertura XML. See [`cobertura`].
    Cobertura,
}

impl Format {
    /// Parse a CLI-style format name: `text`, `text-summary`,
    /// `json-summary`, `lcov`, or `cobertura`.
    ///
    /// Returns `None` for anything else, including `html` and a name that
    /// differs only in case; the caller owns the user-facing error.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "text" => Some(Self::Text),
            "text-summary" => Some(Self::TextSummary),
            "json-summary" => Some(Self::JsonSummary),
            "lcov" => Some(Self::Lcov),
            "cobertura" => Some(Self::Cobertura),
            _ => None,
        }
    }

    /// The CLI-style name of this format, the inverse of [`Format::parse`].
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::TextSummary => "text-summary",
            Self::JsonSummary => "json-summary",
            Self::Lcov => "lcov",
            Self::Cobertura => "cobertura",
        }
    }

    /// Render `root` in this format to `out`.
    ///
    /// `root_dir` is only consulted by formats that emit source-file paths
    /// (currently [`Format::Lcov`] and [`Format::Cobertura`]); other formats
    /// ignore it. Pass `Path::new("")` if path relativization is not needed.
    ///
    /// # Errors
    /// Returns [`std::io::Error`] if `out` fails to accept a write.
    pub fn write<W: std::io::Write>(
        self,
        root: &ReportNode,
        root_dir: &Path,
        out: &mut W,
    ) -> std::io::Result<()> {
        match self {
            Self::Text => text::write(root, out),
            Self::TextSummary => text_summary::write(root, out),
            Self::JsonSummary => json_summary::write(root, out),
            Self::Lcov => lcov::write(root, root_dir, out),
            Self::Cobertura => cobertura::write(root, root_dir, out),
        }
    }
}
