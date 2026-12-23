//! JSON text as an object literal, for a program that declares `JSON`.
//!
//! The setup reads the coverage data with `JSON.parse`. A program that
//! declares a root binding named `JSON` can make that object unusable when
//! the setup runs: a lexical binding is in its temporal dead zone, and a
//! function declaration of a script replaces the property of the global
//! object. For such a program the setup holds the data as a literal.

use std::borrow::Cow;

use oxc_allocator::{GetAllocator, Vec as ArenaVec};
use oxc_ast::{ast::*, builder::AstBuilder};
use oxc_span::SPAN;
use oxc_syntax::operator::UnaryOperator;

/// The deepest nesting of arrays and objects that the reader accepts. The
/// reader calls itself one time for each level.
const MAX_DEPTH: usize = 128;

/// Build the expression that has the value of `JSON.parse(text)`.
///
/// Returns `None` when `text` is not JSON, when it nests deeper than
/// [`MAX_DEPTH`], or when a string has a surrogate with no pair, which a
/// string literal of the AST cannot hold.
pub fn json_expression<'a>(text: &str, ast: &AstBuilder<'a>) -> Option<Expression<'a>> {
    let mut reader = Reader { text, at: 0, ast };
    let value = reader.value(0)?;
    reader.skip_whitespace();
    (reader.at == text.len()).then_some(value)
}

struct Reader<'a, 't, 'n> {
    text: &'t str,
    /// A byte offset in `text`. It is always on a character boundary: the
    /// reader moves over ASCII bytes and over complete string content only.
    at: usize,
    ast: &'n AstBuilder<'a>,
}

impl<'a, 't> Reader<'a, 't, '_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at = self.at.saturating_add(1);
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self
            .text
            .as_bytes()
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(word.as_bytes()));
        if found {
            self.at = self.at.saturating_add(word.len());
        }
        found
    }

    fn value(&mut self, depth: usize) -> Option<Expression<'a>> {
        self.skip_whitespace();
        match self.peek()? {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => {
                let value = self.string()?;
                Some(self.string_literal(&value))
            }
            b't' => {
                self.eat_word("true").then(|| Expression::new_boolean_literal(SPAN, true, self.ast))
            }
            b'f' => self
                .eat_word("false")
                .then(|| Expression::new_boolean_literal(SPAN, false, self.ast)),
            b'n' => self.eat_word("null").then(|| Expression::new_null_literal(SPAN, self.ast)),
            _ => self.number(),
        }
    }

    fn string_literal(&self, value: &str) -> Expression<'a> {
        Expression::new_string_literal(SPAN, self.ast.allocator().alloc_str(value), None, self.ast)
    }

    fn object(&mut self, depth: usize) -> Option<Expression<'a>> {
        if depth >= MAX_DEPTH || !self.eat(b'{') {
            return None;
        }
        let mut properties = ArenaVec::new_in(self.ast);
        self.skip_whitespace();
        if self.eat(b'}') {
            return Some(Expression::new_object_expression(SPAN, properties, self.ast));
        }
        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.skip_whitespace();
            if !self.eat(b':') {
                return None;
            }
            let value = self.value(depth.saturating_add(1))?;
            // A `"__proto__": value` property of an object literal sets the
            // prototype of the object. `JSON.parse` adds a property with that
            // name, as a computed key does.
            let name = if key == "__proto__" {
                PropertyKey::from(self.string_literal(&key))
            } else {
                let key = self.ast.allocator().alloc_str(&key);
                PropertyKey::new_static_string_literal(SPAN, key, None, self.ast)
            };
            properties
                .push(ObjectPropertyKind::new_object_property(SPAN, name, value, false, self.ast));
            self.skip_whitespace();
            if self.eat(b'}') {
                return Some(Expression::new_object_expression(SPAN, properties, self.ast));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Expression<'a>> {
        if depth >= MAX_DEPTH || !self.eat(b'[') {
            return None;
        }
        let mut elements = ArenaVec::new_in(self.ast);
        self.skip_whitespace();
        if self.eat(b']') {
            return Some(Expression::new_array_expression(SPAN, elements, self.ast));
        }
        loop {
            let value = self.value(depth.saturating_add(1))?;
            elements.push(ArrayExpressionElement::from(value));
            self.skip_whitespace();
            if self.eat(b']') {
                return Some(Expression::new_array_expression(SPAN, elements, self.ast));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    /// A number. A negative number is a unary minus on a literal, as the
    /// parser builds it.
    fn number(&mut self) -> Option<Expression<'a>> {
        let negative = self.eat(b'-');
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) {
            self.at = self.at.saturating_add(1);
        }
        let digits = self.text.get(start..self.at)?;
        if !digits.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let value: f64 = digits.parse().ok().filter(|value: &f64| value.is_finite())?;
        let literal = Expression::new_numeric_literal(SPAN, value, None, self.ast);
        Some(if negative {
            Expression::new_unary_expression(SPAN, UnaryOperator::UnaryNegation, literal, self.ast)
        } else {
            literal
        })
    }

    /// The value of a string. It borrows from the text when the string has no
    /// escape.
    fn string(&mut self) -> Option<Cow<'t, str>> {
        if !self.eat(b'"') {
            return None;
        }
        let text = self.text;
        let start = self.at;
        let mut value: Option<String> = None;
        let mut copied = start;
        loop {
            match self.peek()? {
                b'"' => {
                    let end = self.at;
                    self.at = self.at.saturating_add(1);
                    let rest = text.get(copied..end)?;
                    return Some(match value {
                        None => Cow::Borrowed(rest),
                        Some(mut value) => {
                            value.push_str(rest);
                            Cow::Owned(value)
                        }
                    });
                }
                b'\\' => {
                    let value = value.get_or_insert_with(String::new);
                    value.push_str(text.get(copied..self.at)?);
                    self.at = self.at.saturating_add(1);
                    let escape = self.peek()?;
                    self.at = self.at.saturating_add(1);
                    value.push(match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode_escape()?,
                        _ => return None,
                    });
                    copied = self.at;
                }
                // JSON does not allow a control character in a string.
                0..=0x1f => return None,
                // A byte of a multi-byte character is not `"` or `\`, so the
                // reader can step over the bytes one at a time.
                _ => self.at = self.at.saturating_add(1),
            }
        }
    }

    /// The character of a `\uXXXX` escape, after the `\u`. A high surrogate
    /// needs the escape of its low surrogate directly after it.
    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if !(0xd800..0xdc00).contains(&first) {
            return char::from_u32(first);
        }
        if !self.eat_word("\\u") {
            return None;
        }
        let second = self.hex4()?;
        if !(0xdc00..0xe000).contains(&second) {
            return None;
        }
        let high = first.wrapping_sub(0xd800) << 10;
        let low = second.wrapping_sub(0xdc00);
        char::from_u32(0x1_0000_u32.saturating_add(high | low))
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = self.text.get(self.at..self.at.saturating_add(4))?;
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        self.at = self.at.saturating_add(4);
        u32::from_str_radix(digits, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use oxc_allocator::Allocator;

    use super::*;

    fn show_string(literal: &StringLiteral<'_>) -> String {
        format!("{:?}", literal.value.as_str().expect("a string with no lone surrogate"))
    }

    /// Print the value of a literal as JSON, with each string in the debug
    /// form of Rust and a `computed:` mark on a computed key.
    fn show(expression: &Expression<'_>) -> String {
        match expression {
            Expression::NullLiteral(_) => "null".to_string(),
            Expression::BooleanLiteral(literal) => literal.value.to_string(),
            Expression::NumericLiteral(literal) => literal.value.to_string(),
            Expression::StringLiteral(literal) => show_string(literal),
            Expression::UnaryExpression(unary) => format!("-{}", show(&unary.argument)),
            Expression::ArrayExpression(array) => {
                let elements: Vec<String> = array
                    .elements
                    .iter()
                    .map(|element| show(element.as_expression().expect("an expression")))
                    .collect();
                format!("[{}]", elements.join(","))
            }
            Expression::ObjectExpression(object) => {
                let properties: Vec<String> = object
                    .properties
                    .iter()
                    .map(|property| {
                        let ObjectPropertyKind::ObjectProperty(property) = property else {
                            panic!("a property");
                        };
                        let mark = if property.key.is_computed() { "computed:" } else { "" };
                        let (PropertyKey::StaticStringLiteral(key)
                        | PropertyKey::StringLiteral(key)) = &property.key
                        else {
                            panic!("a string key");
                        };
                        let key = show_string(key);
                        format!("{mark}{key}:{}", show(&property.value))
                    })
                    .collect();
                format!("{{{}}}", properties.join(","))
            }
            _ => panic!("not a JSON value"),
        }
    }

    fn read(text: &str) -> Option<String> {
        let allocator = Allocator::default();
        let ast = AstBuilder::new_fresh(&allocator);
        json_expression(text, &ast).as_ref().map(show)
    }

    #[test]
    fn each_json_value_becomes_a_literal() {
        assert_eq!(
            read(r#" { "a" : [ 1 , -2.5 , 1e3 , true , false , null ] , "b" : { } , "c" : [ ] } "#)
                .as_deref(),
            Some(r#"{"a":[1,-2.5,1000,true,false,null],"b":{},"c":[]}"#)
        );
    }

    #[test]
    fn a_string_gets_the_value_of_each_escape() {
        assert_eq!(
            read(r#"["plain é 😀","\"\\\/\b\f\n\r\t","\u00e9\ud83d\ude00\u0000"]"#).as_deref(),
            Some(r#"["plain é 😀","\"\\/\u{8}\u{c}\n\r\t","é😀\0"]"#)
        );
    }

    #[test]
    fn a_proto_key_is_a_computed_key() {
        assert_eq!(
            read(r#"{"__proto__":1,"\u005f_proto__":2,"proto":3}"#).as_deref(),
            Some(r#"{computed:"__proto__":1,computed:"__proto__":2,"proto":3}"#)
        );
    }

    #[test]
    fn text_that_is_not_json_gives_no_literal() {
        for text in [
            "",
            "{",
            r#"{"a":}"#,
            r#"{"a" 1}"#,
            "{'a':1}",
            "[1,]",
            "[1 2]",
            "1 2",
            "t",
            "truth",
            "-",
            "+1",
            ".5",
            "1e999",
            r#""open"#,
            r#""\x""#,
            r#""\u12""#,
            "\"line\nbreak\"",
        ] {
            assert_eq!(read(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_surrogate_with_no_pair_gives_no_literal() {
        for text in [r#""\ud83d""#, r#""\ud83dx""#, r#""\ud83d\u0041""#, r#""\ude00""#] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn nesting_has_a_limit() {
        let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(read(&nested(MAX_DEPTH)).is_some());
        assert_eq!(read(&nested(MAX_DEPTH + 1)), None);
    }
}
