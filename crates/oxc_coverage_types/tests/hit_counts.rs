//! Tests for `FileCoverage::set_hit_counts`.

use oxc_coverage_types::{FileCoverage, HitCountError, HitCounts};

/// A map with the statement ids 0 and 2, one function and one branch with
/// two arms.
fn coverage() -> FileCoverage {
    let loc = r#"{"start":{"line":1,"column":0},"end":{"line":1,"column":1}}"#;
    FileCoverage::from_json(&format!(
        r#"{{"path":"a.js","statementMap":{{"0":{loc},"2":{loc}}},
            "fnMap":{{"0":{{"name":"f","line":1,"decl":{loc},"loc":{loc}}}}},
            "branchMap":{{"0":{{"loc":{loc},"line":1,"type":"if","locations":[{loc},{loc}]}}}},
            "s":{{"0":9,"2":9}},"f":{{"0":9}},"b":{{"0":[9,9]}}}}"#
    ))
    .unwrap()
}

#[test]
fn counts_replace_those_of_the_map_across_an_id_gap() {
    let mut coverage = coverage();
    coverage.set_hit_counts(&HitCounts::new(&[1, 0, 3], &[4], &[vec![5, 6]])).unwrap();
    assert_eq!((coverage.s["0"], coverage.s["2"]), (1, 3));
    assert_eq!(coverage.s.len(), 2);
    assert_eq!(coverage.f["0"], 4);
    assert_eq!(coverage.b["0"], [5, 6]);
}

#[test]
fn wrong_counts_are_an_error_and_change_no_value() {
    let arms = [vec![5, 6]];
    let one_arm = [vec![5]];
    let cases: [(HitCounts<'_>, HitCountError); 5] = [
        (
            HitCounts::new(&[1, 0, 3, 0], &[4], &arms),
            HitCountError::Length { counter: "s", expected: 3, actual: 4 },
        ),
        (
            HitCounts::new(&[1, 0, 3], &[], &arms),
            HitCountError::Length { counter: "f", expected: 1, actual: 0 },
        ),
        (
            HitCounts::new(&[1, 2, 3], &[4], &arms),
            HitCountError::UnknownId { counter: "s", id: "1".to_string() },
        ),
        (
            HitCounts::new(&[1, 0, 3], &[4], &one_arm),
            HitCountError::Arms { counter: "b", id: "0".to_string(), expected: 2, actual: 1 },
        ),
        (
            HitCounts::new(&[1, 0, 3], &[4], &[]),
            HitCountError::Length { counter: "b", expected: 1, actual: 0 },
        ),
    ];
    let before = serde_json::to_string(&coverage()).unwrap();
    for (hits, expected) in cases {
        let mut coverage = coverage();
        assert_eq!(coverage.set_hit_counts(&hits), Err(expected));
        assert_eq!(serde_json::to_string(&coverage).unwrap(), before);
    }
}

#[test]
fn a_map_without_numeric_ids_is_an_error() {
    for id in ["first", "01", "+1", "-1", ""] {
        let mut coverage = coverage();
        let location = coverage.statement_map["0"].clone();
        coverage.statement_map.insert(id.to_string(), location);
        assert_eq!(
            coverage.set_hit_counts(&HitCounts::new(&[1, 0, 3], &[4], &[vec![5, 6]])),
            Err(HitCountError::InvalidId { counter: "s", id: id.to_string() })
        );
    }
}
