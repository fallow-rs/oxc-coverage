//! File detail page: the source view with its per-line hit
//! gutter, branch notes, and the notice shown when the source file
//! cannot be read from disk.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use oxc_coverage_types::FileCoverage;

use super::RenderContext;
use super::highlight;
use super::line_coverage::{BranchSummary, compute_branched_lines, compute_fn_lines};
use super::page::{PageInput, SummaryHeaderInput, render_page, render_summary_header};
use super::wall_time::render_file_section;
use crate::ReportNode;
use crate::escape::html_text;
use crate::projection::line_hits;

pub(super) fn render_detail(
    node: &ReportNode,
    coverage: &FileCoverage,
    ctx: &RenderContext<'_>,
    depth: usize,
) -> String {
    let title = node.relative_path.clone();
    let source = read_source(coverage, ctx.root_dir);
    let statement_lines = line_hits(coverage);
    let branched_lines = compute_branched_lines(coverage);
    let fn_lines = compute_fn_lines(coverage);

    let mut body = String::new();
    body.push_str(&render_summary_header(SummaryHeaderInput {
        title: &title,
        summary: &node.summary,
        depth,
        node,
        threshold: ctx.options.green_threshold(),
    }));
    body.push_str("    <div class=\"pad1\">\n");
    let wall_time = ctx.wall_time.and_then(|index| render_file_section(index, &coverage.path));
    if let Some(section) = &wall_time {
        body.push_str(section);
    }
    body.push_str(
        "      <div class=\"detail-actions\">\n        <button type=\"button\" class=\"btn-ghost\" id=\"cov-next-uncovered\" aria-label=\"Jump to next uncovered line\" disabled>Next uncovered</button>\n      </div>\n",
    );
    body.push_str(&render_detail_source(
        source,
        &coverage.path,
        &statement_lines,
        &branched_lines,
        &fn_lines,
        ctx.wall_time.into_iter().flat_map(|index| index.lines(&coverage.path)),
    ));
    body.push_str("    </div>\n");
    body.push_str(
        "    <div class=\"copy-toast\" id=\"cov-copy-toast\" role=\"status\" aria-atomic=\"true\"></div>\n",
    );
    render_page(&PageInput {
        title: &title,
        depth,
        body: &body,
        has_wall_time: wall_time.is_some(),
    })
}

fn render_detail_source(
    source: Result<String, MissingSource>,
    coverage_path: &str,
    line_hits: &BTreeMap<u32, u32>,
    branched_lines: &BTreeMap<u32, BranchSummary>,
    fn_lines: &BTreeMap<u32, u32>,
    timed_lines: impl Iterator<Item = u32>,
) -> String {
    let mut out = String::new();
    match source {
        Ok(text) => {
            let source_lines = highlight::highlight_lines(&text, Path::new(coverage_path));
            out.push_str("      <table class=\"source\">\n");
            out.push_str(&render_source_table(&source_lines, line_hits, branched_lines, fn_lines));
            out.push_str("      </table>\n");
        }
        Err(missing) => {
            out.push_str(&render_source_unavailable_notice(&missing));
            out.push_str("      <table class=\"source\">\n");
            let lines = line_hits
                .keys()
                .chain(branched_lines.keys())
                .chain(fn_lines.keys())
                .copied()
                .chain(timed_lines)
                .collect();
            out.push_str(&render_source_unavailable(&lines, line_hits, branched_lines, fn_lines));
            out.push_str("      </table>\n");
        }
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a source file with more than u32::MAX lines cannot be addressed by istanbul's u32 line numbers"
)]
fn render_source_table(
    lines: &[String],
    line_hits: &BTreeMap<u32, u32>,
    branched: &BTreeMap<u32, BranchSummary>,
    fns: &BTreeMap<u32, u32>,
) -> String {
    let mut out = String::new();
    out.push_str("        <thead><tr><th class=\"line-num\">Line</th><th class=\"hits\">Hits</th><th class=\"src\">Source</th></tr></thead>\n        <tbody>\n");
    for (idx, line_html) in lines.iter().enumerate() {
        let line_no = (idx + 1) as u32;
        let stmt_hits = line_hits.get(&line_no).copied();
        let branch = branched.get(&line_no);
        let fn_hits = fns.get(&line_no).copied();
        out.push_str(&render_source_row(line_no, line_html, stmt_hits, branch, fn_hits));
    }
    out.push_str("        </tbody>\n");
    out
}

/// Render one source row. `src_html` is already escaped and may carry token
/// `<span class="stok-...">` markup; do not re-escape.
fn render_source_row(
    line_no: u32,
    src_html: &str,
    stmt_hits: Option<u32>,
    branch: Option<&BranchSummary>,
    fn_hits: Option<u32>,
) -> String {
    let class = source_row_class(stmt_hits, branch);
    let hits_text = match (stmt_hits, fn_hits) {
        (Some(h), _) | (None, Some(h)) => format!("{h}x"),
        _ => String::new(),
    };
    let fn_note = if matches!(fn_hits, Some(0)) && stmt_hits.is_some_and(|h| h > 0) {
        "<span class=\"fn-note\" aria-hidden=\"true\">fn 0x</span>"
    } else {
        ""
    };
    let glyph = severity_glyph(class);
    let aria = row_aria_label(line_no, class, branch, fn_hits);
    let branch_note = render_branch_note(branch);
    format!(
        "          <tr class=\"line {class}\" id=\"L{line_no}\" aria-label=\"{aria}\">\
<td class=\"line-num\">\
<button type=\"button\" class=\"line-anchor\" data-line=\"{line_no}\" aria-label=\"Copy link to line {line_no}\">{line_no}</button>\
</td>\
<td class=\"hits\">{glyph}{hits_text}{fn_note}</td>\
<td class=\"src\"><pre>{src_html}</pre>{branch_note}</td>\
</tr>\n",
    )
}

fn render_branch_note(branch: Option<&BranchSummary>) -> String {
    branch.map_or(String::new(), |b| {
        if b.total == 0 {
            String::new()
        } else if let Some(detail) = b.detail_html() {
            format!(" <span class=\"branch-note\" aria-hidden=\"true\">{detail}</span>")
        } else {
            format!(
                " <span class=\"branch-note\" aria-hidden=\"true\">branches {}/{}</span>",
                b.covered, b.total
            )
        }
    })
}

/// Non-color cue placed in the hits column. Coverage status is also
/// already on the `<tr>` class; the glyph is `aria-hidden` so screen
/// readers don't double-announce alongside the `aria-label` on the row.
fn severity_glyph(class: &str) -> &'static str {
    match class {
        "hit" => "<span class=\"sev-glyph sev-glyph--hit\" aria-hidden=\"true\">[H]</span>",
        "miss" => "<span class=\"sev-glyph sev-glyph--miss\" aria-hidden=\"true\">[M]</span>",
        "partial" => "<span class=\"sev-glyph sev-glyph--partial\" aria-hidden=\"true\">[P]</span>",
        _ => "",
    }
}

/// Human-readable status used as the row's `aria-label`. Avoids the raw
/// class tokens (`miss` and friends) that would otherwise leak into
/// assistive-technology output. The result needs no escaping: every part
/// is drawn from a bounded set of phrases plus a line number and hit
/// counts.
fn row_aria_label(
    line_no: u32,
    class: &str,
    branch: Option<&BranchSummary>,
    fn_hits: Option<u32>,
) -> String {
    let phrase = match class {
        "hit" => "covered",
        "miss" => "not covered",
        "partial" => "partially covered",
        _ => "no statement",
    };
    let mut out = format!("Line {line_no}, {phrase}");
    let details = branch.and_then(BranchSummary::detail_aria);
    if let Some(details) = &details {
        out.push_str(": ");
        out.push_str(details);
    }
    if matches!(fn_hits, Some(0)) {
        out.push_str(if details.is_some() { "; " } else { ": " });
        out.push_str("function not called");
    }
    out
}

/// Coverage class of one source row.
///
/// A branch can start on a line without a statement, for example a ternary in
/// a JSX child. Its missed arms decide the class of that line, so the row has a
/// color and the "Next uncovered" button stops on it.
fn source_row_class(stmt_hits: Option<u32>, branch: Option<&BranchSummary>) -> &'static str {
    let missed_arms = branch.filter(|b| b.covered < b.total);
    match (stmt_hits, missed_arms) {
        (Some(0), _) => "miss",
        (None, Some(b)) if b.covered == 0 => "miss",
        (_, Some(_)) => "partial",
        (Some(_), None) => "hit",
        (None, None) => "no-stmt",
    }
}

fn render_source_unavailable_notice(missing: &MissingSource) -> String {
    format!(
        "      <p class=\"source-unavailable\">Source file unavailable at <code>{}</code> (search root: <code>{}</code>).</p>\n",
        html_text(&missing.display_path),
        html_text(&missing.search_root),
    )
}

/// One row per line in `lines`, with the same coverage data as a row of the
/// source view. Links to those lines keep a target.
fn render_source_unavailable(
    lines: &BTreeSet<u32>,
    line_hits: &BTreeMap<u32, u32>,
    branched: &BTreeMap<u32, BranchSummary>,
    fns: &BTreeMap<u32, u32>,
) -> String {
    let mut out = String::from(
        "        <thead><tr><th class=\"line-num\">Line</th><th class=\"hits\">Hits</th><th class=\"src\">Source</th></tr></thead>\n        <tbody>\n",
    );
    for line in lines {
        out.push_str(&render_source_row(
            *line,
            "(source unavailable)",
            line_hits.get(line).copied(),
            branched.get(line),
            fns.get(line).copied(),
        ));
    }
    out.push_str("        </tbody>\n");
    out
}

struct MissingSource {
    display_path: String,
    search_root: String,
}

fn read_source(file: &FileCoverage, root_dir: &Path) -> Result<String, MissingSource> {
    if file.path.is_empty() {
        return Err(MissingSource {
            display_path: "(empty coverage path)".to_owned(),
            search_root: root_dir.display().to_string(),
        });
    }
    let path = Path::new(&file.path);
    let absolute: PathBuf =
        if path.is_absolute() { path.to_path_buf() } else { root_dir.join(path) };
    // Node.js and istanbul-reports read an invalid UTF-8 byte as U+FFFD, so a
    // Latin-1 character in a comment must not hide the source.
    match fs::read(&absolute) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(_) => Err(MissingSource {
            display_path: absolute.display().to_string(),
            search_root: root_dir.display().to_string(),
        }),
    }
}
