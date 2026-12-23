//! ECMAScript line terminators.

/// Find the first ECMAScript line terminator and return its byte offset and
/// byte width. CRLF is one logical terminator spanning two bytes.
pub fn find_line_terminator(source: &str) -> Option<(usize, usize)> {
    for (index, ch) in source.char_indices() {
        match ch {
            '\r' => {
                let width = if source.as_bytes().get(index + 1) == Some(&b'\n') { 2 } else { 1 };
                return Some((index, width));
            }
            '\n' => return Some((index, 1)),
            '\u{2028}' | '\u{2029}' => return Some((index, ch.len_utf8())),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::find_line_terminator;

    #[test]
    fn crlf_is_one_terminator_of_two_bytes() {
        assert_eq!(find_line_terminator("a\r\nb"), Some((1, 2)));
        assert_eq!(find_line_terminator("a\u{2028}b"), Some((1, 3)));
        assert_eq!(find_line_terminator("ab"), None);
    }
}
