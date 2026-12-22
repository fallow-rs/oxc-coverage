//! Conversion of byte offsets and spans to Istanbul positions.

use oxc_coverage_types::{Location, Position};
use oxc_span::Span;

use crate::kernel::source_text::find_line_terminator;

/// Compute the byte offset at which each logical ECMAScript line starts.
fn line_starts(source: &str) -> Vec<u32> {
    let mut starts = vec![0];
    let mut cursor = 0usize;
    while let Some((relative, width)) = find_line_terminator(&source[cursor..]) {
        cursor += relative + width;
        starts.push(u32::try_from(cursor).unwrap_or(u32::MAX));
    }
    starts
}

/// The line starts of one source text, for the conversion of byte offsets to
/// Istanbul positions.
pub struct LineIndex<'s> {
    source: &'s str,
    line_starts: Vec<u32>,
    source_is_ascii: bool,
}

impl<'s> LineIndex<'s> {
    pub fn new(source: &'s str) -> Self {
        Self { source, line_starts: line_starts(source), source_is_ascii: source.is_ascii() }
    }

    /// The Istanbul location of `span`.
    pub fn location(&self, span: Span) -> Location {
        Location { start: self.position(span.start), end: self.position(span.end) }
    }

    /// The one-based line and the zero-based column of a byte offset.
    pub fn position(&self, offset: u32) -> Position {
        let line = self.line_starts.partition_point(|&start| start <= offset).saturating_sub(1);
        let line_start = self.line_starts[line] as usize;
        let end = (offset as usize).min(self.source.len());
        // Istanbul and Babel report columns as UTF-16 code units (JavaScript
        // string indices), not UTF-8 bytes. For an ASCII source the byte
        // distance equals the UTF-16 distance; otherwise the chars have to be
        // walked and their UTF-16 widths summed.
        let column = if self.source_is_ascii {
            end - line_start
        } else {
            self.source[line_start..end].chars().map(char::len_utf16).sum::<usize>()
        };
        Position {
            line: u32::try_from(line + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LineIndex, line_starts};

    #[test]
    fn line_starts_treat_crlf_as_one_break() {
        assert_eq!(line_starts("a\r\nb"), vec![0, 3]);
    }

    #[test]
    fn columns_are_utf16_code_units() {
        let source = "a\u{2028}😀x";
        let offset = u32::try_from(source.find('x').unwrap()).unwrap();
        let position = LineIndex::new(source).position(offset);
        assert_eq!((position.line, position.column), (2, 2));
    }
}
