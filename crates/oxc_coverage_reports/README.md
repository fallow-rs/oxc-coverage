# oxc_coverage_reports

Istanbul-compatible coverage summaries and reporters for the oxc-coverage suite.
It is a partial Rust port of `istanbul-lib-report` and `istanbul-reports`: it has
only the reporters below.

## Overview

`summarize` turns a `CoverageMap` into a folder and file `ReportNode` tree. Each
node carries a `CoverageSummary` with the covered, total, skipped, and percentage
values for statements, branches, functions, and lines. Each reporter module
writes that tree in one of the Istanbul-compatible output formats. `Format`
selects a reporter that writes one stream, typically from a CLI flag.

## Reporters

- `text`: console table with per-folder and per-file rows, without ANSI colors.
- `text_summary`: one line for each of the four metrics, useful for piping to a
  pull-request comment or a CI summary.
- `json_summary`: the `coverage-summary.json` shape of Istanbul, for scripts,
  badges, and dashboard tools.
- `lcov`: an LCOV tracefile consumed by Codecov, Coveralls, and the `lcov` and
  `genhtml` toolchain.
  `lcov::write_dialect` with `LcovDialect::Istanbul` writes what
  `istanbul-reports` `lcovonly` writes.
- `cobertura`: Cobertura XML consumed by the GitLab merge-request widget,
  Jenkins, Azure DevOps, and Codecov.
- `html`: a self-contained directory of HTML pages with a per-file source gutter,
  behind the `html` Cargo feature.

```rust
use oxc_coverage_reports::{json_summary, summarize};
use oxc_coverage_types::parse_coverage_map;

let map = parse_coverage_map(json).unwrap();
let root = summarize(&map);
let mut buf = Vec::new();
json_summary::write(&root, &mut buf).unwrap();
```

The HTML report ships sortable index tables, a filter box, an auto/light/dark
theme toggle, copyable line anchors, a jump-to-next-uncovered button, and a strict
Content-Security-Policy so the rendered report performs zero outbound network
requests. Detail pages colour each line by hit, miss, or partial branch. The
`highlight` feature adds server-side syntax highlighting via
[syntect](https://docs.rs/syntect).

### Features

No feature is on by default.

| Feature | Adds | Dependencies |
|:--------|:-----|:-------------|
| `html` | The `html` module. Source text is escaped and not highlighted. | `cap-std`, `cap-fs-ext`, `rayon`, `oxc_coverage_source_maps` |
| `highlight` | Syntax highlighting of the source view, and `html`. | `syntect`, `two-face` |

`highlight` adds the grammar data, which is the largest part of a build with both
features. `html` adds `oxc_coverage_source_maps`, because only the HTML reporter
applies an `inputSourceMap`.

```bash
cargo add oxc_coverage_reports --features highlight
```

### Wall-time sections

The HTML report can show the samples of the wall-time extension in
[`fallow_coverage_extensions`](https://github.com/fallow-rs/oxc-coverage/blob/main/crates/fallow_coverage_extensions/README.md).
Pass the JSON form of `globalThis.__fallow_wall_time__` with the coverage map of
the same run:

```rust
use oxc_coverage_reports::html::{HtmlOptions, WallTimeStore};

let options = HtmlOptions::default().with_wall_time(WallTimeStore::from_json(json)?);
```

- Each index and detail page with samples gets a table of its functions, hottest
  first. The columns are self, total, mean, p95 and maximum time, the sample
  count, and a histogram of the calls by total time.
- The table sorts by column, filters by name or path, and can show only the hot
  functions. These are the functions that make up 80% of the self time.
- The p95 column gives the bound of a log2 bucket, not an exact time.
- An index page lists at most 100 functions.
- The store joins the coverage map on path and `fnMap` id. Pass the coverage map
  as collected, before a remap or a merge. The reporter applies each
  `inputSourceMap` to both.
- Without a matching sample, the report is byte-identical to a standard report.

## Custom reporters

`walk` drives a `Visitor` over the tree. It calls `on_summary` for each folder
and `on_detail` for each file.

```rust
use oxc_coverage_reports::{ReportNode, Visitor, summarize, walk};
use oxc_coverage_types::parse_coverage_map;

struct Counter { files: usize, folders: usize }
impl Visitor for Counter {
    fn on_detail(&mut self, _node: &ReportNode) -> std::io::Result<()> {
        self.files += 1;
        Ok(())
    }
    fn on_summary(&mut self, _node: &ReportNode) -> std::io::Result<()> {
        self.folders += 1;
        Ok(())
    }
}

let map = parse_coverage_map(json).unwrap();
let root = summarize(&map);
let mut visitor = Counter { files: 0, folders: 0 };
walk(&root, &mut visitor).unwrap();
```

## Architecture

`summarize` computes a `CoverageSummary` for each `FileCoverage` and groups the
files by common path prefix. A folder has the merged summary of its children.
`walk` is a depth-first traversal over the finished tree, so a reporter does not
repeat the percentage arithmetic.

Every key of the coverage map becomes one file node and counts in the totals. The
tree uses the segments of a key between `/` or `\` separators, without the empty and
the `.` segments, so `/src/x.js` and `src/x.js` have the same normalized path. The first key in map order then keeps
the plain name, and the others get a number: `x.js` and `x.js (2)`. The number
skips a name that another file or subfolder of the folder owns. The `path` of
each `FileCoverage` stays as recorded.

Each reporter of a `Format` implements `Visitor` or reads the tree directly, and
writes into any `io::Write`, so the caller decides between a file, stdout, and an
in-memory buffer. The `html` reporter writes a directory tree, so it is not a
`Format`. Its entry point is `html::write`, which returns the `ReportNode` tree
that the pages show. Use that tree for a coverage threshold: the `html` reporter
applies each `inputSourceMap` before it summarizes, so its totals can differ from
`summarize` of the same coverage map.

## Migration from `0.4`

This crate contains the former `oxc_coverage_report` crate. Remove that
dependency and use the paths of this crate.

| Before | After |
|:-------|:------|
| `oxc_coverage_report::summarize`, `walk` | `oxc_coverage_reports::summarize`, `walk` |
| `oxc_coverage_report::{ReportNode, NodeKind, Visitor}` | `oxc_coverage_reports::{ReportNode, NodeKind, Visitor}` |
| `oxc_coverage_report::{CoverageSummary, Metric}` | `oxc_coverage_reports::{CoverageSummary, Metric}` |
| `oxc_coverage_report::CoverageMap` | `oxc_coverage_types::CoverageMap`, also re-exported as `oxc_coverage_reports::CoverageMap` |
| `Format::Html.write_to_dir(&map, root_dir, output_dir, &options)` | `html::write(&map, root_dir, output_dir, &options)` |
| `Format::parse("html")` | `None`; compare the name with `"html"` before the call |
| `Format::is_multi_file` | none: each `Format` writes one stream |
| a `match` on `Format` without a wildcard arm | add a wildcard arm: `Format` is `#[non_exhaustive]` |
| `html::HtmlOptions` without the `html` feature | enable the `html` feature |
| `oxc_coverage_reports` with default features, for the HTML report | `features = ["highlight"]` |
| `default-features = false` | no longer necessary: no feature is on by default |
| `features = ["html"]`, for highlighted source | `features = ["highlight"]`; `html` alone gives escaped source without token spans |
