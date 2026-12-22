//! A JSON writer for [`FileCoverage`] whose output equals the output of
//! `serde_json::to_string`.
//!
//! The instrumenter serializes one coverage map for each file. The writer
//! knows the shape of the map, so it writes each key as a constant and each
//! number without a formatter call.

use std::collections::BTreeMap;

use oxc_coverage_types::{BranchEntry, FileCoverage, FnEntry, Location, Position};

/// Serialize `coverage` to compact JSON.
///
/// Each pattern names every field, so a new field does not compile until this
/// function writes it.
pub fn coverage_json(coverage: &FileCoverage) -> String {
    let FileCoverage {
        path,
        statement_map,
        fn_map,
        branch_map,
        s,
        f,
        b,
        b_t,
        input_source_map,
        x_fallow_function_map,
    } = coverage;
    // An estimate of the output size, so the text grows at most a few times.
    let capacity = 128_usize
        .saturating_add(path.len())
        .saturating_add(statement_map.len().saturating_mul(96))
        .saturating_add(fn_map.len().saturating_mul(224))
        .saturating_add(branch_map.len().saturating_mul(288));
    let mut out = String::with_capacity(capacity);

    out.push_str("{\"path\":");
    string(&mut out, path);
    out.push_str(",\"statementMap\":");
    map(&mut out, statement_map, location);
    out.push_str(",\"fnMap\":");
    map(&mut out, fn_map, |out, FnEntry { name, line, decl, loc }| {
        out.push_str("{\"name\":");
        string(out, name);
        out.push_str(",\"line\":");
        number(out, *line);
        out.push_str(",\"decl\":");
        location(out, decl);
        out.push_str(",\"loc\":");
        location(out, loc);
        out.push('}');
    });
    out.push_str(",\"branchMap\":");
    map(&mut out, branch_map, |out, BranchEntry { loc, line, branch_type, locations }| {
        out.push_str("{\"loc\":");
        location(out, loc);
        out.push_str(",\"line\":");
        number(out, *line);
        out.push_str(",\"type\":");
        string(out, branch_type);
        out.push_str(",\"locations\":[");
        for (index, arm) in locations.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            location(out, arm);
        }
        out.push_str("]}");
    });
    out.push_str(",\"s\":");
    map(&mut out, s, |out, count| number(out, *count));
    out.push_str(",\"f\":");
    map(&mut out, f, |out, count| number(out, *count));
    out.push_str(",\"b\":");
    map(&mut out, b, |out, arms| counts(out, arms));
    if let Some(b_t) = b_t {
        out.push_str(",\"bT\":");
        map(&mut out, b_t, |out, arms| counts(out, arms));
    }
    // The two optional values have no fixed shape or are rare, so the generic
    // serializer writes them.
    if let Some(input_source_map) = input_source_map {
        out.push_str(",\"inputSourceMap\":");
        out.push_str(
            &serde_json::to_string(input_source_map).expect("a JSON value serializes infallibly"),
        );
    }
    if let Some(function_map) = x_fallow_function_map {
        out.push_str(",\"x_fallow_functionMap\":");
        out.push_str(
            &serde_json::to_string(function_map)
                .expect("the function identity map serializes infallibly"),
        );
    }
    out.push('}');
    out
}

fn map<T>(out: &mut String, entries: &BTreeMap<String, T>, value: impl Fn(&mut String, &T)) {
    out.push('{');
    for (index, (key, entry)) in entries.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        string(out, key);
        out.push(':');
        value(out, entry);
    }
    out.push('}');
}

fn location(out: &mut String, location: &Location) {
    out.push_str("{\"start\":");
    position(out, &location.start);
    out.push_str(",\"end\":");
    position(out, &location.end);
    out.push('}');
}

/// An unknown position is `{}`, as in the `Serialize` implementation of
/// [`Position`].
fn position(out: &mut String, position: &Position) {
    if position.line == 0 && position.column == 0 {
        out.push_str("{}");
        return;
    }
    out.push_str("{\"line\":");
    number(out, position.line);
    out.push_str(",\"column\":");
    number(out, position.column);
    out.push('}');
}

fn counts(out: &mut String, counts: &[u32]) {
    out.push('[');
    for (index, count) in counts.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        number(out, *count);
    }
    out.push(']');
}

fn number(out: &mut String, mut value: u32) {
    // `u32::MAX` has 10 decimal digits.
    let mut digits = ['0'; 10];
    let mut start = digits.len();
    loop {
        start = start.saturating_sub(1);
        digits[start] = char::from_digit(value % 10, 10).unwrap_or('0');
        value /= 10;
        if value == 0 {
            break;
        }
    }
    out.extend(&digits[start..]);
}

/// Write `text` as a JSON string. Text with a character that JSON escapes
/// goes through the generic serializer.
fn string(out: &mut String, text: &str) {
    if text.bytes().any(|byte| byte < 0x20 || byte == b'"' || byte == b'\\') {
        out.push_str(&serde_json::to_string(text).expect("a string serializes infallibly"));
    } else {
        out.push('"');
        out.push_str(text);
        out.push('"');
    }
}

#[cfg(test)]
mod tests {
    use oxc_coverage_types::FileCoverage;

    use super::{coverage_json, number};
    use crate::{InstrumentOptions, instrument};

    fn assert_equals_serde(coverage: &FileCoverage) {
        assert_eq!(coverage_json(coverage), serde_json::to_string(coverage).unwrap());
    }

    #[test]
    fn output_equals_serde_json_for_each_optional_field() {
        let source = "function f(a = 1) { return a ? b || c : d?.e; }\nswitch (x) { case 1: break; default: f(); }";
        let input_map =
            r#"{"version":3,"sources":["a \"quoted\"\\path.ts"],"names":[],"mappings":"AAAA"}"#;
        let cases = [
            InstrumentOptions::default(),
            InstrumentOptions { report_logic: true, ..InstrumentOptions::default() },
            InstrumentOptions {
                input_source_map: Some(input_map.to_string()),
                ..InstrumentOptions::default()
            },
            #[cfg(feature = "function-identity")]
            InstrumentOptions { function_identity_overlay: true, ..InstrumentOptions::default() },
        ];
        for options in cases {
            let result = instrument(source, "dir/file.js", &options).unwrap();
            assert_equals_serde(&result.coverage_map);
        }
    }

    #[test]
    fn output_equals_serde_json_for_text_that_json_escapes() {
        let source = "const o = { 'a\"b\\\\c\\n\\u0001é😀'() {} };";
        let result =
            instrument(source, "C:\\dir\\\"file\".js", &InstrumentOptions::default()).unwrap();
        assert_equals_serde(&result.coverage_map);
    }

    #[test]
    fn output_equals_serde_json_for_an_unknown_position_and_an_empty_map() {
        let mut coverage = instrument("if (a) b();", "file.js", &InstrumentOptions::default())
            .unwrap()
            .coverage_map;
        let branch = coverage.branch_map.get_mut("0").unwrap();
        branch.locations[1].start.line = 0;
        branch.locations[1].start.column = 0;
        coverage.fn_map.clear();
        coverage.f.clear();
        assert_equals_serde(&coverage);
    }

    #[test]
    fn numbers_have_no_leading_zero() {
        for value in [0, 7, 10, 99, 100, 4_294_967_295] {
            let mut out = String::new();
            number(&mut out, value);
            assert_eq!(out, value.to_string());
        }
    }
}
