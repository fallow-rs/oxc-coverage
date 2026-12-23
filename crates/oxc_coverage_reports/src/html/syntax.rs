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
//! [`syntect::parsing::ScopeStack`]. Each line opens a span for every scope
//! that is still active and closes all its spans, because each line has its own
//! table cell. So multi-line strings, block comments, and template literals
//! colour their continuation lines correctly.
//!
//! The `SyntaxSet` is built on first use and cached behind a
//! [`std::sync::OnceLock`]; subsequent calls share the bundled
//! ~500 KB grammar archive.
//!
//! [syntect]: https://docs.rs/syntect

use std::path::Path;
use std::sync::OnceLock;

use syntect::html::{ClassStyle, line_tokens_to_classed_spans};
use syntect::parsing::{ParseState, ScopeStack, ScopeStackOp, SyntaxSet};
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
        let mut html = open_spans(&scope_stack);
        // `line_tokens_to_classed_spans` mutates `scope_stack` to the
        // post-line state, which is what carries a multi-line string or
        // block comment into its continuation lines.
        let ops = parse_state
            .parse_line(line, syntaxes)
            .expect("syntect line parsing should succeed on valid UTF-8");
        let (mut tokens, _delta) =
            line_tokens_to_classed_spans(line, ops.as_slice(), CLASS_STYLE, &mut scope_stack)
                .expect("syntect span emission should succeed on valid UTF-8");
        // A line comment includes its newline, so the newline can be before a
        // closing tag.
        if let Some(newline) = tokens.rfind('\n') {
            tokens.remove(newline);
        }
        html.push_str(&tokens);
        html.push_str(&"</span>".repeat(scope_stack.len()));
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

/// One open span for each scope of `stack`, from the outermost scope inwards.
fn open_spans(stack: &ScopeStack) -> String {
    let pushes: Vec<(usize, ScopeStackOp)> =
        stack.as_slice().iter().map(|&scope| (0, ScopeStackOp::Push(scope))).collect();
    line_tokens_to_classed_spans("", &pushes, CLASS_STYLE, &mut ScopeStack::new())
        .expect("a push on a scope stack cannot fail")
        .0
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
    fn a_token_over_several_lines_has_its_class_on_each_line() {
        let source = "/*\n * doc\n */ // end\nconst s = `x\n  mid\nend`;\n";
        let lines = token_lines(source, Path::new("a.ts")).unwrap();
        for (line, class) in [(1, "stok-comment stok-block"), (4, "stok-string stok-template")] {
            assert!(lines[line].contains(class), "no {class} on line {}: {lines:?}", line + 1);
        }
        // Each line goes into its own table cell, so it closes what it opens.
        for line in &lines {
            assert!(!line.contains('\n'), "{line}");
            assert_eq!(line.matches("<span").count(), line.matches("</span>").count(), "{line}");
        }
    }
}
