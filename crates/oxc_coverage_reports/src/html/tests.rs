//! Tests for the html reporter entry point, grouped by concern: rejection of
//! unsafe output paths, physical-path collision mapping, the emitted CSS/JS
//! assets, and the rendered markup.

use super::*;
use oxc_coverage_types::parse_coverage_map;
use std::fs;
use std::path::PathBuf;

fn write_to_temp(json: &str) -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    let map = parse_coverage_map(json).unwrap();
    write(&map, Path::new(""), dir.path(), &HtmlOptions::default()).unwrap();
    dir
}

fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.extend(walkdir(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

mod output_safety {
    use super::*;

    fn assert_rejects_unsafe_report_path(json: &str, rejected_path: &str) {
        let dir = tempfile::TempDir::new().unwrap();
        let output_dir = dir.path().join("report");
        let sentinel = dir.path().join("escape").join("pwn.js.html");
        fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
        fs::write(&sentinel, "sentinel").unwrap();
        let map = parse_coverage_map(json).unwrap();

        let error = write(&map, Path::new(""), &output_dir, &HtmlOptions::default()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains(rejected_path), "got: {error}");
        assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
        assert!(!output_dir.join("base.css").exists());
        assert!(!output_dir.join("coverage-tokens.css").exists());
        assert!(!output_dir.join("base.js").exists());
    }

    #[test]
    fn rejects_parent_traversal_before_writing_assets() {
        let json = r#"{"safe/a.js":{"path":"safe/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"../escape/pwn.js":{"path":"../escape/pwn.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        assert_rejects_unsafe_report_path(json, "../escape/pwn.js");
    }

    #[test]
    fn rejects_windows_parent_traversal_before_writing_assets() {
        let json = r#"{"safe/a.js":{"path":"safe/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"..\\escape\\pwn.js":{"path":"..\\escape\\pwn.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        assert_rejects_unsafe_report_path(json, "../escape/pwn.js");
    }

    #[test]
    fn writes_pages_for_windows_paths_and_dot_segments() {
        let json = r#"{"C:\\p\\src\\a.js":{"path":"C:\\p\\src\\a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"C:\\p\\.\\b.js":{"path":"C:\\p\\.\\b.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        assert!(dir.path().join("src/a.js.html").is_file());
        assert!(dir.path().join("b.js.html").is_file());
    }

    #[test]
    fn rejects_windows_drive_prefixes_before_writing_assets() {
        let json = r#"{"C:/safe/a.js":{"path":"C:/safe/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"D:/other/b.js":{"path":"D:/other/b.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        assert_rejects_unsafe_report_path(json, "C:/safe/a.js");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_output_component_before_writing_assets() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::TempDir::new().unwrap();
        let output_dir = dir.path().join("report");
        let outside_dir = dir.path().join("outside");
        let sentinel = outside_dir.join("pwn.js.html");
        fs::create_dir_all(&output_dir).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(&sentinel, "sentinel").unwrap();
        symlink(&outside_dir, output_dir.join("link")).unwrap();
        let map = parse_coverage_map(
            r#"{"safe.js":{"path":"safe.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"link/pwn.js":{"path":"link/pwn.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#,
        )
        .unwrap();

        let error = write(&map, Path::new(""), &output_dir, &HtmlOptions::default()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("link"), "got: {error}");
        assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
        assert!(!output_dir.join("base.css").exists());
        assert!(!output_dir.join("coverage-tokens.css").exists());
        assert!(!output_dir.join("base.js").exists());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_output_component_replaced_by_symlink_after_root_open() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::TempDir::new().unwrap();
        let output_dir = dir.path().join("report");
        let nested_dir = output_dir.join("link");
        let outside_dir = dir.path().join("outside");
        let sentinel = outside_dir.join("pwn.js.html");
        fs::create_dir_all(&nested_dir).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(&sentinel, "sentinel").unwrap();
        let map = parse_coverage_map(
            r#"{"safe.js":{"path":"safe.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"link/pwn.js":{"path":"link/pwn.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#,
        )
        .unwrap();

        let result =
            write_report(&map, Path::new(""), &output_dir, &HtmlOptions::default(), || {
                let _output_root = fs::File::open(&output_dir)?;
                fs::rename(&nested_dir, output_dir.join("original-link"))?;
                symlink(&outside_dir, &nested_dir)
            });

        assert!(result.is_err(), "a replaced output component must fail the report write");
        assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
    }

    #[test]
    fn replaces_hard_linked_report_leaf_without_truncating_outside_inode() {
        let dir = tempfile::TempDir::new().unwrap();
        let output_dir = dir.path().join("report");
        let sentinel = dir.path().join("outside-sentinel");
        fs::create_dir_all(&output_dir).unwrap();
        fs::write(&sentinel, "sentinel").unwrap();
        fs::hard_link(&sentinel, output_dir.join("a.js.html")).unwrap();
        let map = parse_coverage_map(
            r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#,
        )
        .unwrap();

        write(&map, Path::new(""), &output_dir, &HtmlOptions::default()).unwrap();

        assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
        assert!(
            fs::read_to_string(output_dir.join("a.js.html")).unwrap().contains("<!doctype html>")
        );
    }
}

mod collisions {
    use super::*;

    const COLLISION_COVERAGE: &str = r#"{
      "index":{"path":"index","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},
      "keep.js":{"path":"keep.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},
      "src/index":{"path":"src/index","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},
      "base.css/a.js":{"path":"base.css/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},
      "base.js/a.js":{"path":"base.js/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},
      "coverage-tokens.css/a.js":{"path":"coverage-tokens.css/a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}
    }"#;

    #[test]
    fn renders_root_and_nested_index_files_without_overwriting_folder_indexes() {
        let dir = write_to_temp(COLLISION_COVERAGE);

        let root_index = fs::read_to_string(dir.path().join("index.html")).unwrap();
        assert!(root_index.contains("<title>Coverage: All files</title>"));
        assert!(root_index.contains("href=\"index.oxc-file-1.html\""));
        assert!(dir.path().join("index.oxc-file-1.html").exists());

        let nested_index = fs::read_to_string(dir.path().join("src/index.html")).unwrap();
        assert!(nested_index.contains("href=\"index.oxc-file-1.html\""));
        assert!(dir.path().join("src/index.oxc-file-1.html").exists());
    }

    #[test]
    fn renders_asset_named_root_directories_and_keeps_assets_intact() {
        let dir = write_to_temp(COLLISION_COVERAGE);
        for asset in ["base.css", "coverage-tokens.css", "base.js"] {
            assert!(dir.path().join(asset).is_file(), "asset must remain a file: {asset}");
            let mapped_dir = format!("{asset}.oxc-dir-1");
            assert!(dir.path().join(&mapped_dir).join("index.html").is_file());
            assert!(
                fs::read_to_string(dir.path().join("index.html")).unwrap().contains(&mapped_dir)
            );
        }
    }
}

mod emitted_assets {
    use super::*;

    #[test]
    fn writes_root_index_detail_and_bundled_assets() {
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        let root_index = fs::read_to_string(dir.path().join("index.html")).unwrap();
        assert!(root_index.contains("<title>Coverage: All files</title>"));
        assert!(root_index.contains("<link rel=\"stylesheet\" href=\"base.css\">"));
        let detail = fs::read_to_string(dir.path().join("a.js.html")).unwrap();
        assert!(detail.contains("<title>Coverage: a.js</title>"));
        assert_eq!(fs::read_to_string(dir.path().join("base.css")).unwrap(), assets::BASE_CSS);
        assert_eq!(
            fs::read_to_string(dir.path().join("coverage-tokens.css")).unwrap(),
            assets::COVERAGE_TOKENS_CSS,
        );
        assert_eq!(fs::read_to_string(dir.path().join("base.js")).unwrap(), assets::BASE_JS);
    }

    #[test]
    fn emitted_assets_have_no_external_urls() {
        // Corporate-proxy hardening: the report must not contain any
        // absolute external URL in HTML, CSS, or JS.
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/foo.js":{"path":"src/foo.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        let banned = [
            "http://",
            "https://",
            "ws://",
            "wss://",
            "//cdn.",
            "fonts.googleapis",
            "fonts.gstatic",
        ];
        for path in walkdir(dir.path()) {
            let Ok(text) = fs::read_to_string(&path) else { continue };
            for needle in banned {
                assert!(
                    !text.contains(needle),
                    "{path:?} contains external reference {needle:?}:\n{text}"
                );
            }
        }
    }
}

mod markup {
    use super::*;
    use crate::escape::html_text;

    const DAMAGED_BRANCH: &str = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":3}}},"fnMap":{},"branchMap":{"0":{"loc":{"start":{"line":1,"column":0},"end":{"line":1,"column":3}},"line":1,"type":"if","locations":[{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},{"start":{"line":1,"column":2},"end":{"line":1,"column":3}}]}},"s":{"0":1},"f":{},"b":{"0":[4,0,9]}}}"#;

    #[test]
    fn branch_metadata_controls_detail_arms() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "if (x) y;\n").unwrap();
        let map = parse_coverage_map(DAMAGED_BRANCH).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert!(detail.contains("true=4"));
        assert!(detail.contains("false=0"));
        assert!(!detail.contains("arm 3"));
    }

    #[test]
    fn nested_folders_have_correct_css_href_depth() {
        // The summarizer strips common prefixes so a SINGLE file under "src/"
        // would collapse to root. Use one file at root and one nested so the
        // tree actually keeps the "src/" folder.
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/foo.js":{"path":"src/foo.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        let detail = fs::read_to_string(dir.path().join("src").join("foo.js.html")).unwrap();
        assert!(
            detail.contains("href=\"../base.css\""),
            "expected ../base.css href in nested file, got:\n{detail}"
        );
        assert!(detail.contains("src=\"../base.js\""), "nested script href wrong: {detail}");
        let root_detail = fs::read_to_string(dir.path().join("a.js.html")).unwrap();
        assert!(
            root_detail.contains("href=\"base.css\""),
            "expected base.css href at root, got:\n{root_detail}"
        );
        assert!(root_detail.contains("src=\"base.js\""), "root script href wrong: {root_detail}");
    }

    #[test]
    fn html_special_chars_are_escaped_in_titles_and_breadcrumbs() {
        // Use '&' as the HTML-special character: it exercises the escaping
        // path (`&` -> `&amp;`) AND is a valid filename on every platform,
        // unlike `<` or `>` which Windows path APIs reject.
        let json = r#"{"root.js":{"path":"root.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/a&b.js":{"path":"src/a&b.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        let detail = fs::read_to_string(dir.path().join("src").join("a&b.js.html")).unwrap();
        assert!(detail.contains("a&amp;b.js"), "got:\n{detail}");
    }

    #[test]
    fn detail_row_class_marks_misses() {
        // The coverage key is a relative path resolved against `root_dir` so
        // the same JSON works on every platform; an absolute Windows path
        // (`C:\\...`) would round-trip through the report tree as a
        // non-relative folder component, which Windows path APIs reject.
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "const x = 1;\n").unwrap();
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":12}}},"fnMap":{},"branchMap":{},"s":{"0":0},"f":{},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert!(detail.contains("line miss"), "expected miss class; got:\n{detail}");
    }

    #[test]
    fn every_page_carries_csp_and_script_tag() {
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}},"src/foo.js":{"path":"src/foo.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        for html_path in walkdir(dir.path())
            .into_iter()
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("html"))
        {
            let html = fs::read_to_string(&html_path).unwrap();
            assert!(html.contains("Content-Security-Policy"), "missing CSP meta in {html_path:?}");
            assert!(
                html.contains("connect-src &#39;none&#39;"),
                "CSP lacks connect-src 'none' in {html_path:?}"
            );
            assert!(
                html.contains("font-src &#39;none&#39;"),
                "CSP lacks font-src 'none' in {html_path:?}"
            );
            assert!(html.contains("<script src="), "missing <script> in {html_path:?}");
            assert!(html.contains("base.js"), "page does not reference base.js in {html_path:?}");
            assert!(
                html.contains(" defer></script>"),
                "<script> not marked defer in {html_path:?}"
            );
            assert!(html.contains("viewport"), "missing viewport meta in {html_path:?}");
        }
    }

    #[test]
    fn index_emits_threshold_summary_and_filter_group() {
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let dir = write_to_temp(json);
        let root_index = fs::read_to_string(dir.path().join("index.html")).unwrap();
        assert!(
            root_index.contains("id=\"cov-threshold-summary\""),
            "threshold summary should expose a stable id",
        );
        assert!(
            root_index.contains("data-threshold-pct=\"80\""),
            "threshold summary should expose its threshold for JS updates",
        );
        assert!(
            root_index.contains("data-files=\"1\" data-files-below=\"0\""),
            "summary rows should expose file counts for filter-reactive threshold counts",
        );
        assert!(root_index.contains("id=\"cov-filter\""), "filter input missing");
        assert!(
            root_index.contains("<label class=\"filter-group__label\" for=\"cov-filter\""),
            "filter input must have an explicit <label>",
        );
        assert!(
            root_index.contains("id=\"cov-filter-count\" role=\"status\""),
            "filter result counter must be a polite live region",
        );
        assert!(
            root_index.contains("aria-controls=\"cov-file-table\""),
            "filter input must reference the controlled table",
        );
        assert!(root_index.contains("role=\"meter\""), "cov-meter must carry role=\"meter\"");
        assert!(
            root_index.contains("aria-valuemax=\"100\""),
            "cov-meter must declare aria-valuemax",
        );
    }

    #[test]
    fn source_rows_carry_line_anchor_button_and_severity_glyph() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "const x = 1;\n").unwrap();
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":12}}},"fnMap":{},"branchMap":{},"s":{"0":0},"f":{},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert!(detail.contains("id=\"L1\""), "missed line should have id=\"L1\" anchor target");
        assert!(
            detail.contains("class=\"line-anchor\" data-line=\"1\""),
            "missed line should expose a line-anchor button",
        );
        assert!(
            detail.contains("aria-label=\"Copy link to line 1\""),
            "line-anchor button must be self-labeling for screen readers",
        );
        assert!(
            detail.contains("sev-glyph sev-glyph--miss"),
            "missed line should carry the [M] severity glyph",
        );
        assert!(
            detail.contains("aria-label=\"Line 1, not covered\""),
            "missed row should carry a human-readable aria-label",
        );
        assert!(
            detail.contains("id=\"cov-next-uncovered\""),
            "detail page missing Next uncovered button",
        );
    }

    #[test]
    fn partial_branch_rows_show_per_arm_counts() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "if (x) y;\n").unwrap();
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":9}}},"fnMap":{},"branchMap":{"0":{"loc":{"start":{"line":1,"column":0},"end":{"line":1,"column":9}},"line":1,"type":"if","locations":[{"start":{"line":1,"column":4},"end":{"line":1,"column":5}},{"start":{"line":1,"column":6},"end":{"line":1,"column":9}}]}},"s":{"0":1},"f":{},"b":{"0":[12,0]}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert_eq!(
            detail.contains("stok-"),
            cfg!(feature = "highlight"),
            "only the `highlight` feature adds token spans:\n{detail}",
        );
        assert!(detail.contains("line partial"), "partial branch row class missing:\n{detail}");
        assert!(detail.contains("branch-arm--hit"), "hit arm marker missing:\n{detail}");
        assert!(detail.contains("true=12"), "true-arm count missing:\n{detail}");
        assert!(detail.contains("branch-arm--miss"), "miss arm marker missing:\n{detail}");
        assert!(detail.contains("false=0"), "false-arm count missing:\n{detail}");
        assert!(
            detail.contains("true arm hit 12 times, false arm missed 0 times"),
            "aria label should expose branch-arm detail:\n{detail}",
        );
    }

    #[test]
    fn a_missed_branch_on_a_line_without_a_statement_is_uncovered() {
        // One statement starts on line 1. The ternaries start on lines 2 to 4.
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "f(\n a ? 1 : 2,\n b ? 1 : 2,\n c ? 1 : 2);\n").unwrap();
        let ternary = |id: u32, line: u32| {
            let span = |column: u32| {
                format!(
                    r#"{{"start":{{"line":{line},"column":{column}}},"end":{{"line":{line},"column":{}}}}}"#,
                    column + 1
                )
            };
            format!(
                r#""{id}":{{"loc":{},"line":{line},"type":"cond-expr","locations":[{},{}]}}"#,
                span(1),
                span(5),
                span(9)
            )
        };
        let json = format!(
            r#"{{"a.js":{{"path":"a.js","statementMap":{{"0":{{"start":{{"line":1,"column":0}},"end":{{"line":4,"column":12}}}}}},"fnMap":{{}},"branchMap":{{{},{},{}}},"s":{{"0":1}},"f":{{}},"b":{{"0":[1,0],"1":[0,0],"2":[1,1]}}}}}}"#,
            ternary(0, 2),
            ternary(1, 3),
            ternary(2, 4),
        );
        let map = parse_coverage_map(&json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        for row in [
            "<tr class=\"line hit\" id=\"L1\" aria-label=\"Line 1, covered\"",
            "<tr class=\"line partial\" id=\"L2\" aria-label=\"Line 2, partially covered: ",
            "<tr class=\"line miss\" id=\"L3\" aria-label=\"Line 3, not covered: ",
            "<tr class=\"line no-stmt\" id=\"L4\" aria-label=\"Line 4, no statement: ",
        ] {
            assert!(detail.contains(row), "missing {row}:\n{detail}");
        }
    }

    /// The escaped source text and the line count of a page without token spans.
    #[cfg(not(feature = "highlight"))]
    #[test]
    fn source_without_highlight_is_escaped_text_with_one_row_per_line() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "if (x < 1 && y) z = \"it's\";\n</pre><script>\n")
            .unwrap();
        let map = parse_coverage_map(DAMAGED_BRANCH).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        let cells: Vec<&str> = detail
            .split("<td class=\"src\"><pre>")
            .skip(1)
            .map(|cell| cell.split("</pre>").next().unwrap())
            .collect();
        assert_eq!(
            cells,
            ["if (x &lt; 1 &amp;&amp; y) z = \"it's\";", "&lt;/pre&gt;&lt;script&gt;", ""],
        );
        assert!(detail.contains("<tr class=\"line partial\" id=\"L1\""), "got:\n{detail}");
    }

    #[test]
    fn covered_function_declaration_line_gets_fn_zero_cue_not_miss_class() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("a.js"), "function f() {}\n").unwrap();
        let json = r#"{"a.js":{"path":"a.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":15}}},"fnMap":{"0":{"name":"f","line":1,"decl":{"start":{"line":1,"column":0},"end":{"line":1,"column":10}},"loc":{"start":{"line":1,"column":13},"end":{"line":1,"column":15}}}},"branchMap":{},"s":{"0":1},"f":{"0":0},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert!(detail.contains("class=\"line hit\""), "decl line should stay hit:\n{detail}");
        assert!(detail.contains("fn 0x"), "function-uncalled cue missing:\n{detail}");
        assert!(
            detail.contains("Line 1, covered: function not called"),
            "aria label should expose uncalled function:\n{detail}",
        );
    }

    #[test]
    fn missing_source_detail_keeps_the_branch_and_function_data() {
        // `f` on line 1 never ran. Line 3 has a statement and a branch with a
        // missed arm, and line 5 has only such a branch.
        let branch = |id: u32, line: u32| {
            let span = format!(
                r#"{{"start":{{"line":{line},"column":0}},"end":{{"line":{line},"column":9}}}}"#
            );
            format!(
                r#""{id}":{{"loc":{span},"line":{line},"type":"if","locations":[{span},{span}]}}"#
            )
        };
        let json = format!(
            r#"{{"missing.js":{{"path":"missing.js","statementMap":{{"0":{{"start":{{"line":3,"column":0}},"end":{{"line":3,"column":9}}}}}},"fnMap":{{"0":{{"name":"f","line":1,"decl":{{"start":{{"line":1,"column":0}},"end":{{"line":1,"column":10}}}},"loc":{{"start":{{"line":1,"column":13}},"end":{{"line":1,"column":15}}}}}}}},"branchMap":{{{},{}}},"s":{{"0":1}},"f":{{"0":0}},"b":{{"0":[1,0],"1":[7,0]}}}}}}"#,
            branch(0, 3),
            branch(1, 5),
        );
        let dir = tempfile::TempDir::new().unwrap();
        let map = parse_coverage_map(&json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("missing.js.html")).unwrap();
        assert!(detail.contains("Source file unavailable at"), "got:\n{detail}");
        assert!(detail.contains("Line 1, no statement: function not called"), "got:\n{detail}");
        assert!(detail.contains("<tr class=\"line partial\" id=\"L3\""), "got:\n{detail}");
        assert!(detail.contains("id=\"L5\"") && detail.contains("true=7"), "got:\n{detail}");
    }

    #[test]
    fn missing_source_detail_shows_path_and_search_root_notice() {
        let dir = tempfile::TempDir::new().unwrap();
        let json = r#"{"missing.js":{"path":"missing.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":12}}},"fnMap":{},"branchMap":{},"s":{"0":0},"f":{},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("missing.js.html")).unwrap();
        assert!(
            detail.contains("Source file unavailable at"),
            "missing source notice absent:\n{detail}",
        );
        assert!(detail.contains("missing.js"), "attempted path missing:\n{detail}");
        assert!(
            detail.contains(&html_text(&dir.path().display().to_string())),
            "search root missing from notice:\n{detail}",
        );
    }

    #[test]
    fn source_with_an_invalid_utf8_byte_is_shown() {
        let dir = tempfile::TempDir::new().unwrap();
        // `\xe9` is a Latin-1 character and invalid UTF-8.
        fs::write(dir.path().join("a.js"), b"// \xe9 comment\nlet a;\n").unwrap();
        let json = r#"{"a.js":{"path":"a.js","statementMap":{},"fnMap":{},"branchMap":{},"s":{},"f":{},"b":{}}}"#;
        let map = parse_coverage_map(json).unwrap();
        let out_dir = dir.path().join("html");
        write(&map, dir.path(), &out_dir, &HtmlOptions::default()).unwrap();
        let detail = fs::read_to_string(out_dir.join("a.js.html")).unwrap();
        assert!(detail.contains("\u{FFFD} comment"), "got:\n{detail}");
        assert!(!detail.contains("Source file unavailable"), "got:\n{detail}");
    }

    #[test]
    fn a_map_without_files_has_no_known_percentage() {
        let tmp = write_to_temp("{}");
        let index = std::fs::read_to_string(tmp.path().join("index.html")).unwrap();
        assert_eq!(index.matches(">Unknown%<").count(), 4, "got: {index}");
        assert!(!index.contains("kpi-cell--"), "got: {index}");
    }

    #[test]
    fn threshold_summary_counts_the_files_of_a_folder() {
        let file = |path: &str, hits: u32| {
            format!(
                r#""{path}":{{"path":"{path}","statementMap":{{"0":{{"start":{{"line":1,"column":0}},"end":{{"line":1,"column":1}}}}}},"fnMap":{{}},"branchMap":{{}},"s":{{"0":{hits}}},"f":{{}},"b":{{}}}}"#
            )
        };
        let entries =
            [file("src/a.js", 1), file("src/b.js", 1), file("src/c/d.js", 0), file("lib/e.js", 1)];
        let map = parse_coverage_map(&format!("{{{}}}", entries.join(","))).unwrap();
        let dir = tempfile::TempDir::new().unwrap();
        // The folder `src` is at 66.66%, above the threshold. One file below it is not.
        let options = HtmlOptions::new(62.5).unwrap();
        write(&map, Path::new(""), dir.path(), &options).unwrap();
        let root = fs::read_to_string(dir.path().join("index.html")).unwrap();
        assert!(
            root.contains("<strong>1</strong> of 4 files fall below the 62.5% coverage threshold"),
            "got: {root}"
        );
        assert!(root.contains("data-total-files=\"4\" data-below-files=\"1\""), "got: {root}");
        assert!(root.contains("data-files=\"3\" data-files-below=\"1\""), "got: {root}");
        assert!(!root.contains("style="), "the page policy blocks style attributes: {root}");
    }

    #[test]
    fn custom_threshold_drives_summary_sentence_and_pct_class() {
        // Two files: one at 70% lines, one at 90% lines. With the default
        // 80% threshold the 70% file is "below"; with --threshold 60 both
        // are "above" and the row colour bucketing flips.
        let json = r#"{
            "lo.js":{"path":"lo.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},"1":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}},"2":{"start":{"line":3,"column":0},"end":{"line":3,"column":1}},"3":{"start":{"line":4,"column":0},"end":{"line":4,"column":1}},"4":{"start":{"line":5,"column":0},"end":{"line":5,"column":1}},"5":{"start":{"line":6,"column":0},"end":{"line":6,"column":1}},"6":{"start":{"line":7,"column":0},"end":{"line":7,"column":1}},"7":{"start":{"line":8,"column":0},"end":{"line":8,"column":1}},"8":{"start":{"line":9,"column":0},"end":{"line":9,"column":1}},"9":{"start":{"line":10,"column":0},"end":{"line":10,"column":1}}},"fnMap":{},"branchMap":{},"s":{"0":1,"1":1,"2":1,"3":1,"4":1,"5":1,"6":1,"7":0,"8":0,"9":0},"f":{},"b":{}},
            "hi.js":{"path":"hi.js","statementMap":{"0":{"start":{"line":1,"column":0},"end":{"line":1,"column":1}},"1":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}},"2":{"start":{"line":3,"column":0},"end":{"line":3,"column":1}},"3":{"start":{"line":4,"column":0},"end":{"line":4,"column":1}},"4":{"start":{"line":5,"column":0},"end":{"line":5,"column":1}},"5":{"start":{"line":6,"column":0},"end":{"line":6,"column":1}},"6":{"start":{"line":7,"column":0},"end":{"line":7,"column":1}},"7":{"start":{"line":8,"column":0},"end":{"line":8,"column":1}},"8":{"start":{"line":9,"column":0},"end":{"line":9,"column":1}},"9":{"start":{"line":10,"column":0},"end":{"line":10,"column":1}}},"fnMap":{},"branchMap":{},"s":{"0":1,"1":1,"2":1,"3":1,"4":1,"5":1,"6":1,"7":1,"8":1,"9":0},"f":{},"b":{}}
        }"#;
        let map = parse_coverage_map(json).unwrap();

        // Under the default 80% threshold the 70% file buckets "medium"
        // (>= 50%) and counts as the one file below threshold.
        let dir_default = tempfile::TempDir::new().unwrap();
        write(&map, Path::new(""), dir_default.path(), &HtmlOptions::default()).unwrap();
        let default_root = fs::read_to_string(dir_default.path().join("index.html")).unwrap();
        assert!(
            default_root.contains("1</strong> of 2 files fall below the 80%"),
            "default threshold should report 1 below 80%: {default_root}",
        );
        assert!(
            default_root.contains("row-medium"),
            "70% file should bucket medium under default threshold",
        );

        // Custom 60%: both files are above; sentence should report all met.
        let dir_loose = tempfile::TempDir::new().unwrap();
        let opts = HtmlOptions::new(60.0).unwrap();
        write(&map, Path::new(""), dir_loose.path(), &opts).unwrap();
        let loose_root = fs::read_to_string(dir_loose.path().join("index.html")).unwrap();
        assert!(
            loose_root.contains("All 2 files</strong> meet the 60% coverage threshold"),
            "60% threshold should clear all files: {loose_root}",
        );
        assert!(
            loose_root.contains("row-high"),
            "70% file should bucket high under a 60% threshold",
        );
    }
}
