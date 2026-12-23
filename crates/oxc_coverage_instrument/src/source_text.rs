//! Conversion of byte offsets and spans to Istanbul positions.

use oxc_coverage_types::{Location, Position};
use oxc_span::Span;

/// The number of source bytes that share one entry of
/// [`LineIndex::line_of_block`].
const BLOCK_SIZE: usize = 64;

/// One logical ECMAScript line.
struct Line {
    /// The byte offset of the first character.
    start: u32,
    /// The number of multi-byte characters before the line.
    multi_byte_before: u32,
}

/// A character that UTF-8 encodes in more than one byte.
struct MultiByteChar {
    /// The byte offset of the character.
    offset: u32,
    /// The UTF-8 bytes minus the UTF-16 code units of the text from the start
    /// of the source through this character.
    excess: u32,
}

/// The lines of one source text, for the conversion of byte offsets to
/// Istanbul positions.
///
/// Istanbul and Babel report columns as UTF-16 code units (JavaScript string
/// indices), not UTF-8 bytes. The two differ only after a multi-byte
/// character, so the index records these characters and no conversion reads
/// the source again. The index uses 8 bytes for each multi-byte character, so
/// for text of two-byte characters it is four times the size of the source.
pub struct LineIndex {
    source_len: usize,
    lines: Vec<Line>,
    multi_byte: Vec<MultiByteChar>,
    /// The line that contains the first byte of each source block. A lookup
    /// starts there, so its cost does not depend on the number of lines.
    line_of_block: Vec<u32>,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut index = Self {
            source_len: bytes.len(),
            lines: vec![Line { start: 0, multi_byte_before: 0 }],
            multi_byte: Vec::new(),
            line_of_block: Vec::with_capacity(bytes.len() / BLOCK_SIZE + 1),
        };
        // Most bytes are ASCII and end no line. A test of eight bytes at a
        // time skips them.
        let (words, rest) = bytes.as_chunks::<8>();
        for (word_index, word) in words.iter().enumerate() {
            let mut found = line_ends_and_non_ascii(u64::from_le_bytes(*word));
            while found != 0 {
                index.scan_byte(bytes, word_index * 8 + found.trailing_zeros() as usize / 8);
                found &= found - 1;
            }
        }
        for at in bytes.len() - rest.len()..bytes.len() {
            index.scan_byte(bytes, at);
        }
        index.assign_blocks(bytes.len() / BLOCK_SIZE + 1);
        index
    }

    /// Record the line or the multi-byte character that the byte at `at`
    /// starts, if any. CRLF is one logical terminator of two bytes.
    fn scan_byte(&mut self, bytes: &[u8], at: usize) {
        match bytes[at] {
            b'\n' => self.push_line(at + 1),
            b'\r' if bytes.get(at + 1) != Some(&b'\n') => self.push_line(at + 1),
            // Two bytes are one UTF-16 unit, three are one, four are two.
            0xC0..=0xDF => self.push_multi_byte(at, 1),
            0xE0..=0xFF => {
                self.push_multi_byte(at, 2);
                // U+2028 and U+2029.
                if matches!(bytes[at..], [0xE2, 0x80, 0xA8 | 0xA9, ..]) {
                    self.push_line(at + 3);
                }
            }
            _ => {}
        }
    }

    fn push_line(&mut self, start: usize) {
        self.assign_blocks(start.div_ceil(BLOCK_SIZE));
        self.lines
            .push(Line { start: to_u32(start), multi_byte_before: to_u32(self.multi_byte.len()) });
    }

    fn push_multi_byte(&mut self, at: usize, excess: u32) {
        let before = self.multi_byte.last().map_or(0, |char| char.excess);
        self.multi_byte.push(MultiByteChar { offset: to_u32(at), excess: before + excess });
    }

    /// Give the last line to each block below `end` that has no line.
    fn assign_blocks(&mut self, end: usize) {
        if end > self.line_of_block.len() {
            self.line_of_block.resize(end, to_u32(self.lines.len() - 1));
        }
    }

    /// The Istanbul location of `span`.
    pub fn location(&self, span: Span) -> Location {
        Location { start: self.position(span.start), end: self.position(span.end) }
    }

    /// The one-based line and the zero-based column of a byte offset.
    pub fn position(&self, offset: u32) -> Position {
        let offset = to_u32(self.source_len).min(offset);
        let mut line = self.line_of_block[offset as usize / BLOCK_SIZE] as usize;
        while self.lines.get(line + 1).is_some_and(|next| next.start <= offset) {
            line += 1;
        }
        Position {
            line: to_u32(line + 1),
            column: offset - self.lines[line].start - self.excess_in_line(line, offset),
        }
    }

    /// The UTF-8 bytes minus the UTF-16 code units of the text between the
    /// start of `line` and `offset`.
    fn excess_in_line(&self, line: usize, offset: u32) -> u32 {
        let first = self.lines[line].multi_byte_before as usize;
        let end = self
            .lines
            .get(line + 1)
            .map_or(self.multi_byte.len(), |next| next.multi_byte_before as usize);
        if first == end {
            return 0;
        }
        let excess_before = |count: usize| match count.checked_sub(1) {
            Some(last) => self.multi_byte[last].excess,
            None => 0,
        };
        let count = self.multi_byte[first..end].partition_point(|char| char.offset < offset);
        excess_before(first + count) - excess_before(first)
    }
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The high bit of each byte of `word` that is a line feed, a carriage return
/// or not ASCII. Every other bit is zero.
const fn line_ends_and_non_ascii(word: u64) -> u64 {
    const LOW_BITS: u64 = u64::from_le_bytes([0x01; 8]);
    const HIGH_BITS: u64 = u64::from_le_bytes([0x80; 8]);
    /// The high bit of each byte of `word` that is zero.
    const fn zero_bytes(word: u64) -> u64 {
        !(((word & !HIGH_BITS) + !HIGH_BITS) | word | !HIGH_BITS)
    }
    (word & HIGH_BITS)
        | zero_bytes(word ^ (LOW_BITS * b'\n' as u64))
        | zero_bytes(word ^ (LOW_BITS * b'\r' as u64))
}

#[cfg(test)]
mod tests {
    use oxc_coverage_types::Position;

    use super::{BLOCK_SIZE, LineIndex};

    /// The position from a walk over the characters before `offset`.
    fn position_by_walk(source: &str, offset: usize) -> (u32, u32) {
        let (mut line, mut column) = (1, 0);
        for (at, ch) in source[..offset].char_indices() {
            let ends_line = match ch {
                '\n' | '\u{2028}' | '\u{2029}' => true,
                '\r' => source.as_bytes().get(at + 1) != Some(&b'\n'),
                _ => false,
            };
            if ends_line {
                (line, column) = (line + 1, 0);
            } else {
                column += u32::try_from(ch.len_utf16()).unwrap();
            }
        }
        (line, column)
    }

    #[test]
    fn positions_count_utf16_units_after_each_line_terminator() {
        let text =
            "a\r\nb\rc\nd\u{2028}\u{1F600}x\u{2029}\u{e9}\u{65e5}y\u{2027}\r\n\r\r\n\n\u{1F600}";
        // Each shift puts the characters at other places in the words and
        // the blocks of the index. The two line ends are the last bytes of
        // the source.
        for (shift, end) in (0..=BLOCK_SIZE).flat_map(|shift| [(shift, "\r"), (shift, "\r\n")]) {
            let (before, between) = ("-".repeat(shift), "-".repeat(3 * BLOCK_SIZE));
            let source = format!("{before}{text}{between}{text}{end}");
            let index = LineIndex::new(&source);
            for offset in (0..=source.len()).filter(|&offset| source.is_char_boundary(offset)) {
                let Position { line, column } = index.position(u32::try_from(offset).unwrap());
                assert_eq!(
                    (line, column),
                    position_by_walk(&source, offset),
                    "shift {shift}, end {end:?}, offset {offset}"
                );
            }
        }
    }

    #[test]
    fn an_offset_after_the_end_is_the_end() {
        let index = LineIndex::new("a\n\u{e9}");
        let Position { line, column } = index.position(u32::MAX);
        assert_eq!((line, column), (2, 1));
        let Position { line, column } = LineIndex::new("").position(1);
        assert_eq!((line, column), (1, 0));
    }
}
