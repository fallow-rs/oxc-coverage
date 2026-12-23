//! Token spans for the source view, from [`syntect`]. Only the `highlight`
//! feature builds this module.
//!
//! Token spans use [`syntect::html::ClassStyle::SpacedPrefixed`] with the
//! prefix `stok-`, so emitted classes look like `class="stok-comment
//! stok-line stok-double-slash"`. CSS targets the leading-segment classes
//! (`stok-comment`, `stok-keyword`, `stok-string`, ...) and maps them to
//! the `--tok-*` custom properties in `coverage-tokens.css`; the trailing
//! scope-tail classes stay in the markup so a consumer can theme at a
//! finer grain.
//!
//! Scope state is carried across lines via a shared
//! [`syntect::parsing::ScopeStack`], so multi-line strings, block
//! comments, and template literals colour their continuation lines
//! correctly.
//!
//! The `SyntaxSet` is built on first use and cached behind a
//! [`std::sync::OnceLock`]; subsequent calls share the bundled
//! ~500 KB grammar archive.
//!
//! [syntect]: https://docs.rs/syntect

use std::path::Path;
use std::sync::OnceLock;

use syntect::html::{ClassStyle, line_tokens_to_classed_spans};
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Prefix applied to every emitted token class. Keeps the syntax-token
/// class namespace separate from the existing coverage-row classes
/// (`hit`, `miss`, `partial`, `no-stmt`, `sortable`, `tok-k`, ...).
const CLASS_PREFIX: &str = "stok-";

const CLASS_STYLE: ClassStyle = ClassStyle::SpacedPrefixed { prefix: CLASS_PREFIX };

/// The bundled grammar archive, parsed once per process.
///
/// [`two_face::syntax::extra_newlines`] extends syntect's default-fancy
/// bundle with TypeScript, TSX, JSX and many other grammars the stock
/// ship-set leaves out.
fn syntax_set() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

/// Render `source` as one HTML string with token spans per input line, or
/// [`None`] when no grammar matches the extension of `file_path`. The file need
/// not exist on disk.
///
/// The trailing newline is stripped from each line: the table layout re-adds
/// line breaks via row boundaries.
pub(super) fn token_lines(source: &str, file_path: &Path) -> Option<Vec<String>> {
    let syntaxes = syntax_set();
    let syntax = syntaxes.find_syntax_by_extension(file_path.extension()?.to_str()?)?;

    let mut parse_state = ParseState::new(syntax);
    let mut scope_stack = ScopeStack::new();
    let mut out: Vec<String> = Vec::new();

    for line in LinesWithEndings::from(source) {
        // `line_tokens_to_classed_spans` mutates `scope_stack` to the
        // post-line state, which is what carries a multi-line string or
        // block comment into its continuation lines.
        let ops = parse_state
            .parse_line(line, syntaxes)
            .expect("syntect line parsing should succeed on valid UTF-8");
        let (mut html, _delta) =
            line_tokens_to_classed_spans(line, ops.as_slice(), CLASS_STYLE, &mut scope_stack)
                .expect("syntect span emission should succeed on valid UTF-8");
        if html.ends_with('\n') {
            html.pop();
        }
        out.push(html);
    }

    // `LinesWithEndings` yields no entry for the empty region after a
    // trailing `\n`, and none at all for empty input. The caller numbers
    // lines as if it walked `source.split('\n')`, so pad to that shape.
    if source.ends_with('\n') || source.is_empty() {
        out.push(String::new());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_typescript_with_prefixed_classes() {
        let lines = token_lines("const x: number = 1;\n", Path::new("a.ts")).unwrap();
        // The source line plus the empty region after its trailing `\n`.
        assert_eq!(lines.len(), 2, "got {} lines: {lines:?}", lines.len());
        assert!(lines[0].contains("stok-"), "expected prefixed class: {}", lines[0]);
        assert!(lines[0].contains("const"), "must keep source literal text");
        assert!(lines[0].contains("number"), "must keep source literal text");
        assert_eq!(lines[1], "");
    }

    #[test]
    fn multi_line_string_carries_scope_state() {
        // A template literal opened on line 1 stays in string scope on line
        // 2, which only holds if the `ScopeStack` carries across lines.
        let src = "const s = `line1\nline2`;\n";
        let lines = token_lines(src, Path::new("a.ts")).unwrap();
        assert!(lines[0].contains("stok-string"), "line 1 string scope missing: {}", lines[0]);
        assert!(
            lines[1].contains("stok-string"),
            "line 2 should continue string scope: {}",
            lines[1]
        );
    }
}
