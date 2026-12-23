//! Source text of a detail page as one HTML string per line.
//!
//! The per-line shape matches the line-numbered table layout in
//! [`super::detail_page`], so each line drops straight into a `<pre>` cell. The
//! `highlight` feature adds token spans. Without it, each line is escaped text.

use std::path::Path;

use cow_utils::CowUtils as _;

#[cfg(feature = "highlight")]
use super::syntax::token_lines;
use crate::escape::html_text;

/// A build without the `highlight` feature has no grammar for any file.
#[cfg(not(feature = "highlight"))]
fn token_lines(_source: &str, _file_path: &Path) -> Option<Vec<String>> {
    None
}

/// Render `source` as one HTML string per ECMAScript line.
///
/// The line numbers of a coverage map count `\r\n`, `\r`, U+2028 and U+2029 as
/// line ends. A split on `\n` only puts the hits of each later line on the wrong
/// row.
///
/// `file_path` is consulted only for the extension-based language lookup. A
/// file without a grammar becomes escaped text, so the report never breaks on
/// an obscure file type.
pub fn highlight_lines(source: &str, file_path: &Path) -> Vec<String> {
    let source = source.cow_replace("\r\n", "\n");
    let source = source.cow_replace(&['\r', '\u{2028}', '\u{2029}'][..], "\n");
    token_lines(&source, file_path).unwrap_or_else(|| source.split('\n').map(html_text).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_extension_falls_back_to_escaped_text() {
        let lines = highlight_lines("hello <world> & friends", Path::new("file.unknown"));
        assert_eq!(lines.len(), 1, "single line, no trailing newline");
        assert!(lines[0].contains("hello"));
        assert!(lines[0].contains("&lt;world&gt;"));
        assert!(lines[0].contains("&amp;"));
        assert!(!lines[0].contains("stok-"), "fallback should not emit token spans: {}", lines[0]);

        // A path with no extension at all takes the same fallback branch.
        assert_eq!(highlight_lines("hello <world> & friends", Path::new("")), lines);
    }

    #[test]
    fn empty_source_yields_one_empty_line() {
        // Mirrors `"".split('\n')` which yields one empty string.
        assert_eq!(highlight_lines("", Path::new("a.ts")), vec![String::new()]);
        assert_eq!(highlight_lines("", Path::new("")), vec![String::new()]);
    }

    #[test]
    fn hostile_source_is_escaped() {
        let lines = highlight_lines("// <script>alert(1)</script>\n", Path::new("a.js"));
        assert!(!lines[0].contains("<script>"), "raw <script> tag leaked: {}", lines[0]);
        assert!(lines[0].contains("&lt;script&gt;"), "expected escaped script tag: {}", lines[0]);
    }

    #[test]
    fn each_ecmascript_line_end_starts_a_row() {
        let source = "a\nb\r\nc\rd\u{2028}e\u{2029}f";
        assert_eq!(highlight_lines(source, Path::new("")), ["a", "b", "c", "d", "e", "f"]);
        // The grammar path gives the same rows, with token spans.
        assert_eq!(highlight_lines(source, Path::new("a.ts")).len(), 6);
    }
}
