//! Tests for the wall-time sections, driven through the reporter entry point.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use cow_utils::CowUtils as _;
use oxc_coverage_types::parse_coverage_map;

use super::WallTimeStore;
use crate::html::{HtmlOptions, write};

/// Three functions in two files. `src/a.js` sorts before `src/lib/b.js`.
/// The body of `hottest` starts one line below its declaration.
const COVERAGE: &str = r#"{
"src/a.js":{"path":"src/a.js","statementMap":{},"branchMap":{},"s":{},"b":{},"f":{"0":9,"1":9},"fnMap":{
 "0":{"name":"cold","line":3,"decl":{"start":{"line":3,"column":0},"end":{"line":3,"column":9}},"loc":{"start":{"line":3,"column":9},"end":{"line":4,"column":1}}},
 "1":{"name":"hottest","line":8,"decl":{"start":{"line":7,"column":0},"end":{"line":7,"column":9}},"loc":{"start":{"line":8,"column":2},"end":{"line":9,"column":1}}}}},
"src/lib/b.js":{"path":"src/lib/b.js","statementMap":{},"branchMap":{},"s":{},"b":{},"f":{"0":9},"fnMap":{
 "0":{"name":"warm","line":1,"decl":{"start":{"line":1,"column":0},"end":{"line":1,"column":9}},"loc":{"start":{"line":1,"column":9},"end":{"line":2,"column":1}}}}},
"src/lib/idle.js":{"path":"src/lib/idle.js","statementMap":{},"branchMap":{},"s":{},"b":{},"f":{},"fnMap":{}}}"#;

const STORE: &str = r#"{
"src/a.js":{"path":"src/a.js","hash":"h","sampleRate":0.01,"sampleEvery":100,"f":{
 "0":{"samples":4,"totalMs":10,"selfMs":10,"maxTotalMs":4,"histogram":[0,0,1,2,1,0,0,0,0,0,0,0,0,0,0,0]},
 "1":{"samples":20,"totalMs":5000,"selfMs":70,"maxTotalMs":4900,"histogram":[12,0,6,0,0,0,0,1,0,0,0,0,0,0,0,1]}}},
"src/lib/b.js":{"path":"src/lib/b.js","hash":"h","sampleRate":0.01,"sampleEvery":100,"f":{
 "0":{"samples":2,"totalMs":30,"selfMs":20,"maxTotalMs":20,"histogram":[0,0,0,0,0,0,2,0,0,0,0,0,0,0,0,0]}}}}"#;

/// Every emitted file, keyed by its `/`-separated path below the report root.
type Report = BTreeMap<String, String>;

fn render(coverage: &str, store: Option<&str>) -> Report {
    let dir = tempfile::TempDir::new().unwrap();
    let mut options = HtmlOptions::default();
    if let Some(store) = store {
        options = options.with_wall_time(WallTimeStore::from_json(store).unwrap());
    }
    let map = parse_coverage_map(coverage).unwrap();
    // A relative root keeps the temporary path out of the missing-source notice.
    write(&map, Path::new("missing-sources"), dir.path(), &options).unwrap();
    let mut report = Report::new();
    collect(dir.path(), "", &mut report);
    report
}

fn collect(dir: &Path, prefix: &str, report: &mut Report) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            collect(&path, &format!("{name}/"), report);
        } else {
            report.insert(name, fs::read_to_string(path).unwrap());
        }
    }
}

/// The table row of the function called `name`.
fn row<'a>(page: &'a str, name: &str) -> &'a str {
    page.lines()
        .find(|line| line.contains("class=\"wt-name\"") && line.contains(&format!(">{name}</a>")))
        .unwrap_or_else(|| panic!("no row for {name}:\n{page}"))
}

fn names(page: &str) -> Vec<&str> {
    page.split("class=\"wt-name\"")
        .skip(1)
        .map(|rest| rest.split_once('>').unwrap().1.split_once('<').unwrap().0)
        .collect()
}

#[test]
fn a_report_without_matching_samples_is_byte_identical_to_a_standard_report() {
    let standard = render(COVERAGE, None);
    let without_match = [
        "{}",
        r#"{"src/a.js":{"sampleEvery":1,"f":{}}}"#,
        r#"{"src/other.js":{"sampleEvery":1,"f":{"0":{"samples":1,"totalMs":1,"selfMs":1,"maxTotalMs":1}}}}"#,
        r#"{"src/a.js":{"sampleEvery":1,"f":{"9":{"samples":1,"totalMs":1,"selfMs":1,"maxTotalMs":1}}}}"#,
        r#"{"src/a.js":{"sampleEvery":1,"f":{"0":{"samples":0,"totalMs":0,"selfMs":0,"maxTotalMs":0}}}}"#,
    ];
    for store in without_match {
        assert_eq!(render(COVERAGE, Some(store)), standard, "store: {store}");
    }

    let is_trace = |text: &str| text.contains("wall-time") || text.contains("wt-");
    for (name, contents) in &standard {
        assert!(!is_trace(name) && !is_trace(contents), "wall-time trace in {name}");
    }
    let timed = render(COVERAGE, Some(STORE));
    assert!(timed.contains_key("wall-time.css") && timed.contains_key("wall-time.js"));
    assert!(is_trace(&timed["index.html"]));
}

#[test]
fn only_pages_with_samples_change_in_a_timed_report() {
    let standard = render(COVERAGE, None);
    let timed = render(COVERAGE, Some(STORE));
    let changed: Vec<&str> = timed
        .iter()
        .filter(|(name, contents)| standard.get(*name) != Some(*contents))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        changed,
        [
            "a.js.html",
            "index.html",
            "lib/b.js.html",
            "lib/index.html",
            "wall-time.css",
            "wall-time.js"
        ],
    );
    assert!(timed["lib/index.html"].contains("href=\"../wall-time.css\""));
    assert!(timed["lib/index.html"].contains("src=\"../wall-time.js\" defer"));
}

#[test]
fn folder_page_ranks_every_function_below_it_by_self_time() {
    let report = render(COVERAGE, Some(STORE));
    let page = &report["index.html"];
    assert_eq!(names(page), ["hottest", "warm", "cold"]);
    assert!(page.contains("3 sampled functions, 100.00 ms self time"), "got:\n{page}");
    assert!(page.contains("The instrumenter sampled 1 in 100 calls."), "got:\n{page}");
    assert!(page.contains("2 hot functions make up at least 80% of the self time."));

    // 70 + 20 of 100 ms reaches 80%, so the third function is not hot.
    assert!(row(page, "hottest").contains("<tr data-hot>"));
    assert!(row(page, "warm").contains("<tr data-hot>"));
    assert!(!row(page, "cold").contains("hot</span>"));

    assert!(row(page, "warm").contains("href=\"lib/b.js.html#L1\""));
    assert!(row(page, "warm").contains("lib/b.js:1</span>"));
    assert_eq!(names(&report["lib/index.html"]), ["warm"]);
    assert!(report["lib/index.html"].contains("href=\"b.js.html#L1\""));
    assert_eq!(names(&report["a.js.html"]), ["hottest", "cold"]);
    // The fixture has no source and no statements, so only the samples put
    // line 7 in the source table.
    assert!(report["a.js.html"].contains("href=\"#L7\""));
    assert!(report["a.js.html"].contains("id=\"L7\""));
}

#[test]
fn row_shows_the_function_totals_and_the_histogram() {
    let report = render(COVERAGE, Some(STORE));
    let cells: Vec<&str> = row(&report["a.js.html"], "hottest").split("<td").skip(1).collect();
    let expected = [
        " data-sort=\"70\">70.00 <span class=\"wt-share\">88%</span></td>",
        " data-sort=\"5000\">5000.00</td>",
        " data-sort=\"250\">250.00</td>",
        // Rank 19 of 20 is the call in the 16 to 32 ms bucket.
        " data-sort=\"7\">&lt;32</td>",
        " data-sort=\"4900\">4900.00</td>",
        " data-sort=\"20\">20</td>",
    ];
    assert_eq!(cells[..6], expected);
    let chart = cells[6];
    // Heights are 24 * log2(count + 1) / log2(12 + 1), rounded.
    assert!(
        chart.contains("<title>Calls by total time: 12 below 0.25 ms, 6 at 0.5 to 1 ms, 1 at 16 to 32 ms, 1 at 4096 ms or more</title>"),
        "got:\n{chart}",
    );
    assert!(
        chart.contains("d=\"M0 24v-24h5v24zM12 24v-18h5v18zM42 24v-6h5v6zM90 24v-6h5v6z\""),
        "got:\n{chart}",
    );
}

#[test]
fn p95_reports_the_bucket_bound_at_each_edge() {
    let cases = [
        ("[1]", "&lt;0.25"),
        ("[0,1]", "&lt;0.5"),
        ("[0,0,1]", "&lt;1"),
        ("[0,0,0,1]", "&lt;2"),
        ("[19,0,0,1]", "&lt;0.25"),
        ("[18,0,0,2]", "&lt;2"),
        ("[0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]", "&lt;4096"),
        ("[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]", "&ge;4096"),
        ("[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]", "n/a"),
        ("[]", "n/a"),
    ];
    for (histogram, expected) in cases {
        let store = format!(
            r#"{{"src/a.js":{{"sampleEvery":1,"f":{{"0":{{"samples":1,"totalMs":1,"selfMs":1,"maxTotalMs":1,"histogram":{histogram}}}}}}}}}"#
        );
        let report = render(COVERAGE, Some(&store));
        let page = &report["a.js.html"];
        let p95 = row(page, "cold").split("<td").nth(4).unwrap();
        assert!(p95.contains(&format!(">{expected}</td>")), "{histogram}: got {p95}");
        assert!(page.contains("The instrumenter sampled every call."), "got:\n{page}");
    }
}

#[test]
fn entries_without_histogram_or_self_time_still_render() {
    let store = r#"{"src/a.js":{"sampleEvery":2,"f":{"0":{"samples":3,"totalMs":0.012,"selfMs":0,"maxTotalMs":0.004}}},
        "src/lib/b.js":{"sampleEvery":5,"f":{"0":{"samples":1,"totalMs":1,"selfMs":0,"maxTotalMs":1}}}}"#;
    let report = render(COVERAGE, Some(store));
    let page = &report["index.html"];
    let cold = row(page, "cold");
    assert!(cold.contains("data-sort=\"0.004\">&lt;0.01</td>"), "got:\n{cold}");
    assert_eq!(cold.matches("n/a").count(), 2, "got:\n{cold}");
    assert!(
        page.contains("The instrumenter sampled between 1 in 2 and 1 in 5 calls."),
        "got:\n{page}"
    );
    assert!(!page.contains("data-hot") && !page.contains("wt-hot-only"), "got:\n{page}");
}

#[test]
fn folder_page_stops_at_the_row_limit_and_says_so() {
    let (functions, samples): (Vec<String>, Vec<String>) = (0..101)
        .map(|id| {
            let span = format!(
                r#"{{"start":{{"line":{0},"column":0}},"end":{{"line":{0},"column":9}}}}"#,
                id + 1
            );
            (
                format!(
                    r#""{id}":{{"name":"f{id}","line":{0},"decl":{span},"loc":{span}}}"#,
                    id + 1
                ),
                format!(
                    r#""{id}":{{"samples":1,"totalMs":{0},"selfMs":{0},"maxTotalMs":{0}}}"#,
                    id + 1
                ),
            )
        })
        .unzip();
    let coverage = format!(
        r#"{{"a.js":{{"path":"a.js","statementMap":{{}},"branchMap":{{}},"s":{{}},"b":{{}},"f":{{}},"fnMap":{{{}}}}}}}"#,
        functions.join(",")
    );
    let store = format!(r#"{{"a.js":{{"sampleEvery":1,"f":{{{}}}}}}}"#, samples.join(","));
    let report = render(&coverage, Some(&store));
    let index = &report["index.html"];
    assert_eq!(names(index).len(), 100);
    assert!(!names(index).contains(&"f0"), "the coldest function is the one left out");
    assert!(index.contains("The table lists the 100 functions with the most self time."));
    assert_eq!(names(&report["a.js.html"]).len(), 101);
}

#[test]
fn hostile_names_stay_text_and_pages_keep_the_csp() {
    let hostile = r#"</a><img src=x onerror=\"alert(1)\">'&"#;
    let coverage = COVERAGE.cow_replace("\"warm\"", &format!("\"{hostile}\"")).into_owned();
    let coverage = coverage.cow_replace("b.js", "b&'c.js");
    let store = STORE.cow_replace("b.js", "b&'c.js");
    let standard = render(&coverage, None);
    let timed = render(&coverage, Some(&store));
    let page = &timed["index.html"];
    assert!(
        page.contains(">&lt;/a&gt;&lt;img src=x onerror=\"alert(1)\"&gt;'&amp;</a>"),
        "got:\n{page}",
    );
    assert!(page.contains("href=\"lib/b%26%27c.js.html#L1\""), "got:\n{page}");
    assert!(page.contains("lib/b&amp;'c.js:1</span>"), "got:\n{page}");

    let csp = |page: &str| {
        page.lines().find(|line| line.contains("Content-Security-Policy")).unwrap().to_owned()
    };
    let is_page = |name: &str| Path::new(name).extension().is_some_and(|ext| ext == "html");
    for (name, contents) in timed.iter().filter(|(name, _)| is_page(name)) {
        assert_eq!(csp(contents), csp(&standard[name]), "{name}");
        assert!(!contents.contains("<img"), "markup injection in {name}");
        assert_eq!(
            contents.matches("<script").count(),
            contents.matches("<script src=\"").count(),
            "inline script in {name}",
        );
        // The policy blocks `style` attributes, so the section must not use one.
        if let Some((_, rest)) = contents.split_once("<details class=\"wall-time\"") {
            let section = rest.split_once("</details>").unwrap().0;
            assert!(!section.contains("style="), "style attribute in {name}");
        }
    }
    for asset in ["wall-time.css", "wall-time.js"] {
        for banned in ["://", "innerHTML", "outerHTML", "insertAdjacentHTML", "eval(", "url("] {
            assert!(!timed[asset].contains(banned), "{asset} contains {banned}");
        }
    }
}

#[test]
fn a_folder_named_like_an_asset_moves_only_in_a_timed_report() {
    let coverage = COVERAGE.cow_replace("src/lib/", "src/wall-time.css/");
    let store = STORE.cow_replace("src/lib/", "src/wall-time.css/");
    let standard = render(&coverage, None);
    assert!(standard.contains_key("wall-time.css/b.js.html"));
    let timed = render(&coverage, Some(&store));
    assert_eq!(timed["wall-time.css"], super::WALL_TIME_CSS);
    let href = row(&timed["index.html"], "warm").split_once("href=\"").unwrap().1;
    let (target, _) = href.split_once("#L1\"").unwrap();
    assert!(timed.contains_key(target), "broken link {target}");
}

/// One generated file whose two lines map as `mappings` says.
fn bundle(path: &str, sources: &str, mappings: &str) -> String {
    let function = |name: &str, line: u32| {
        let span = format!(
            r#"{{"start":{{"line":{line},"column":0}},"end":{{"line":{line},"column":9}}}}"#
        );
        format!(r#"{{"name":"{name}","line":{line},"decl":{span},"loc":{span}}}"#)
    };
    format!(
        r#""{path}":{{"path":"{path}","statementMap":{{}},"branchMap":{{}},"s":{{}},"b":{{}},"f":{{"0":1,"1":1}},"fnMap":{{"0":{},"1":{}}},"inputSourceMap":{{"version":3,"names":[],"sources":{sources},"mappings":"{mappings}"}}}}"#,
        function("one", 1),
        function("two", 2),
    )
}

fn bundle_store(path: &str) -> String {
    format!(
        r#""{path}":{{"sampleEvery":1,"f":{{"0":{{"samples":1,"totalMs":1,"selfMs":1,"maxTotalMs":1,"histogram":[0,0,0,1]}},"1":{{"samples":2,"totalMs":40,"selfMs":40,"maxTotalMs":30,"histogram":[0,0,0,0,0,1,0,1]}}}}}}"#
    )
}

#[test]
fn samples_follow_functions_through_the_source_map_remap() {
    // Line 1 maps to one.ts and line 2 to two.ts, so `two` has id 1 in the
    // bundle and id 0 in the report.
    let coverage = format!("{{{}}}", bundle("dist/x.js", r#"["one.ts","two.ts"]"#, "AAAA;ACAA"));
    let report = render(&coverage, Some(&format!("{{{}}}", bundle_store("dist/x.js"))));
    assert!(row(&report["one.ts.html"], "one").contains("data-sort=\"1\">1.00"));
    assert!(row(&report["two.ts.html"], "two").contains("data-sort=\"40\">40.00"));
    assert_eq!(names(&report["index.html"]), ["two", "one"]);
}

#[test]
fn samples_of_functions_the_remap_folds_together_are_summed() {
    // Both lines of both bundles map to one original position.
    let sources = r#"["one.ts"]"#;
    let coverage = format!(
        "{{{},{}}}",
        bundle("dist/x.js", sources, "AAAA;AAAA"),
        bundle("dist/y.js", sources, "AAAA;AAAA"),
    );
    let store = format!("{{{},{}}}", bundle_store("dist/x.js"), bundle_store("dist/y.js"));
    let report = render(&coverage, Some(&store));
    let page = &report["one.ts.html"];
    assert_eq!(names(page), ["one"]);
    let cells: Vec<&str> = row(page, "one").split("<td").skip(1).collect();
    assert!(cells[0].contains("data-sort=\"82\""), "self: {}", cells[0]);
    assert!(cells[4].contains("data-sort=\"30\""), "max: {}", cells[4]);
    assert!(cells[5].contains("data-sort=\"6\""), "samples: {}", cells[5]);
    assert!(
        cells[6].contains("2 at 1 to 2 ms, 2 at 4 to 8 ms, 2 at 16 to 32 ms"),
        "chart: {}",
        cells[6]
    );
}

#[test]
fn from_json_rejects_a_coverage_map() {
    assert!(WallTimeStore::from_json(COVERAGE).is_err());
    assert!(WallTimeStore::from_json(STORE).is_ok());
}
