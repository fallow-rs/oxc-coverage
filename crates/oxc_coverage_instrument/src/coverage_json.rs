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
    let FileCoverage { path, statement_map, fn_map, branch_map, s, f, b, b_t, input_source_map } =
        coverage;
    // An estimate of the output size, so the text grows at most a few times.
    let capacity = 128_usize
        .saturating_add(path.len())
        .saturating_add(statement_map.len().saturating_mul(96))
        .saturating_add(fn_map.len().saturating_mul(224))
        .saturating_add(branch_map.len().saturating_mul(288));
    let mut out = Vec::with_capacity(capacity);

    out.extend_from_slice(b"{\"path\":");
    string(&mut out, path);
    out.extend_from_slice(b",\"statementMap\":");
    map(&mut out, statement_map, location);
    out.extend_from_slice(b",\"fnMap\":");
    map(&mut out, fn_map, |out, FnEntry { name, line, decl, loc }| {
        out.extend_from_slice(b"{\"name\":");
        string(out, name);
        out.extend_from_slice(b",\"line\":");
        number(out, *line);
        out.extend_from_slice(b",\"decl\":");
        location(out, decl);
        out.extend_from_slice(b",\"loc\":");
        location(out, loc);
        out.push(b'}');
    });
    out.extend_from_slice(b",\"branchMap\":");
    map(&mut out, branch_map, |out, BranchEntry { loc, line, branch_type, locations }| {
        out.extend_from_slice(b"{\"loc\":");
        location(out, loc);
        out.extend_from_slice(b",\"line\":");
        number(out, *line);
        out.extend_from_slice(b",\"type\":");
        string(out, branch_type);
        out.extend_from_slice(b",\"locations\":[");
        for (index, arm) in locations.iter().enumerate() {
            if index > 0 {
                out.push(b',');
            }
            location(out, arm);
        }
        out.extend_from_slice(b"]}");
    });
    out.extend_from_slice(b",\"s\":");
    map(&mut out, s, |out, count| number(out, *count));
    out.extend_from_slice(b",\"f\":");
    map(&mut out, f, |out, count| number(out, *count));
    out.extend_from_slice(b",\"b\":");
    map(&mut out, b, |out, arms| counts(out, arms));
    if let Some(b_t) = b_t {
        out.extend_from_slice(b",\"bT\":");
        map(&mut out, b_t, |out, arms| counts(out, arms));
    }
    // The input source map has no fixed shape, so the generic serializer writes
    // it.
    if let Some(input_source_map) = input_source_map {
        out.extend_from_slice(b",\"inputSourceMap\":");
        serde_json::to_writer(&mut out, input_source_map)
            .expect("a JSON value serializes infallibly");
    }
    out.push(b'}');
    String::from_utf8(out).expect("JSON text of strings and numbers is UTF-8")
}

/// Serialize the counters of `coverage` for `CoverageMapStorage::External`:
/// `{"path":"a.js","s":[0],"f":[0],"b":[[0,0]],"bT":{"0":[0,0]}}`.
///
/// The index in an array is the counter id. An id without an entry has the count
/// `0`, or `[]` in `b`. An array without an entry is absent, but `f` is always
/// present, so a reader finds each file by the same test.
pub fn external_counters_json(coverage: &FileCoverage) -> String {
    let FileCoverage {
        path,
        statement_map: _,
        fn_map: _,
        branch_map: _,
        s,
        f,
        b,
        b_t,
        input_source_map: _,
    } = coverage;
    let mut out = Vec::new();
    out.extend_from_slice(b"{\"path\":");
    string(&mut out, path);
    let hits = |out: &mut Vec<u8>, count: Option<&u32>| number(out, count.copied().unwrap_or(0));
    if !s.is_empty() {
        out.extend_from_slice(b",\"s\":");
        array_by_id(&mut out, s, hits);
    }
    out.extend_from_slice(b",\"f\":");
    array_by_id(&mut out, f, hits);
    if !b.is_empty() {
        out.extend_from_slice(b",\"b\":");
        array_by_id(&mut out, b, |out, arms| counts(out, arms.map_or(&[], Vec::as_slice)));
    }
    if let Some(b_t) = b_t {
        out.extend_from_slice(b",\"bT\":");
        map(&mut out, b_t, |out, arms| counts(out, arms));
    }
    out.push(b'}');
    String::from_utf8(out).expect("JSON text of strings and numbers is UTF-8")
}

/// Write an array with one element for each id from 0 to the highest id of
/// `entries`. `value` gets `None` for an id without an entry.
fn array_by_id<T>(
    out: &mut Vec<u8>,
    entries: &BTreeMap<String, T>,
    value: impl Fn(&mut Vec<u8>, Option<&T>),
) {
    let mut slots: Vec<Option<&T>> = Vec::with_capacity(entries.len());
    for (key, entry) in entries {
        let id: usize = key.parse().expect("the instrumenter keys each entry by its counter id");
        if id >= slots.len() {
            slots.resize_with(id.saturating_add(1), || None);
        }
        slots[id] = Some(entry);
    }
    out.push(b'[');
    for (index, slot) in slots.into_iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        value(out, slot);
    }
    out.push(b']');
}

fn map<T>(out: &mut Vec<u8>, entries: &BTreeMap<String, T>, value: impl Fn(&mut Vec<u8>, &T)) {
    out.push(b'{');
    for (index, (key, entry)) in entries.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        string(out, key);
        out.push(b':');
        value(out, entry);
    }
    out.push(b'}');
}

fn location(out: &mut Vec<u8>, location: &Location) {
    out.extend_from_slice(b"{\"start\":");
    position(out, &location.start);
    out.extend_from_slice(b",\"end\":");
    position(out, &location.end);
    out.push(b'}');
}

/// An unknown position is `{}`, as in the `Serialize` implementation of
/// [`Position`].
fn position(out: &mut Vec<u8>, position: &Position) {
    if position.line == 0 && position.column == 0 {
        out.extend_from_slice(b"{}");
        return;
    }
    out.extend_from_slice(b"{\"line\":");
    number(out, position.line);
    out.extend_from_slice(b",\"column\":");
    number(out, position.column);
    out.push(b'}');
}

fn counts(out: &mut Vec<u8>, counts: &[u32]) {
    out.push(b'[');
    for (index, count) in counts.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        number(out, *count);
    }
    out.push(b']');
}

/// The two ASCII digits of each number below 100.
const DIGIT_PAIRS: [[u8; 2]; 100] = {
    let mut pairs = [[b'0'; 2]; 100];
    let mut value = 1;
    while value < pairs.len() {
        let [tens, ones] = pairs[value - 1];
        pairs[value] = if ones == b'9' { [tens + 1, b'0'] } else { [tens, ones + 1] };
        value += 1;
    }
    pairs
};

/// Write `value` in decimal. Each append has a constant length, so it needs no
/// call to copy the digits.
fn number(out: &mut Vec<u8>, value: u32) {
    let pair = |value: u32| DIGIT_PAIRS[value as usize % 100];
    match value {
        0..10 => out.push(pair(value)[1]),
        10..100 => out.extend_from_slice(&pair(value)),
        100..1_000 => {
            let [tens, ones] = pair(value);
            out.extend_from_slice(&[pair(value / 100)[1], tens, ones]);
        }
        1_000..10_000 => four_digits(out, value),
        _ => {
            number(out, value / 10_000);
            four_digits(out, value % 10_000);
        }
    }
}

/// Write `value`, which is less than 10,000, with leading zeros.
fn four_digits(out: &mut Vec<u8>, value: u32) {
    let [thousands, hundreds] = DIGIT_PAIRS[value as usize / 100 % 100];
    let [tens, ones] = DIGIT_PAIRS[value as usize % 100];
    out.extend_from_slice(&[thousands, hundreds, tens, ones]);
}

/// Write `text` as a JSON string. Text with a character that JSON escapes
/// goes through the generic serializer.
fn string(out: &mut Vec<u8>, text: &str) {
    if text.bytes().any(|byte| byte < 0x20 || byte == b'"' || byte == b'\\') {
        serde_json::to_writer(out, text).expect("a string serializes infallibly");
    } else {
        out.push(b'"');
        out.extend_from_slice(text.as_bytes());
        out.push(b'"');
    }
}

#[cfg(test)]
mod tests {
    use oxc_coverage_types::FileCoverage;

    use super::{coverage_json, number};
    use crate::{InputSourceMap, InstrumentOptions, instrument};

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
            InstrumentOptions::default().with_report_logic(true),
            InstrumentOptions::default()
                .with_input_source_map(Some(InputSourceMap::new(input_map))),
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
    fn numbers_equal_their_decimal_string() {
        for value in (0..=10_100).chain([99_999, 100_000, 100_000_001, u32::MAX]) {
            let mut out = Vec::new();
            number(&mut out, value);
            assert_eq!(out, value.to_string().as_bytes());
        }
    }
}
