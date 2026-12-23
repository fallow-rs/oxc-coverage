//! Folder index page: the per-child summary table with its threshold
//! sentence, filter controls, and inline metric meters.

use std::fmt::Write as _;

use super::RenderContext;
use super::page::{PageInput, SummaryHeaderInput, pct_class, render_page, render_summary_header};
use super::paths::PhysicalPaths;
use super::wall_time::render_folder_section;
use crate::escape::{html_attr, html_text};
use crate::{Metric, ReportNode};

pub(super) fn render_folder_index(
    node: &ReportNode,
    children: &[ReportNode],
    ctx: &RenderContext<'_>,
    depth: usize,
) -> String {
    let title = if node.relative_path.is_empty() {
        "All files".to_owned()
    } else {
        node.relative_path.clone()
    };
    let threshold = ctx.options.green_threshold();
    let mut body = String::new();
    body.push_str(&render_summary_header(SummaryHeaderInput {
        title: &title,
        summary: &node.summary,
        depth,
        node,
        threshold,
    }));
    body.push_str("    <div class=\"pad1\">\n");
    let wall_time =
        ctx.wall_time.and_then(|index| render_folder_section(index, node, ctx.physical_paths));
    if let Some(section) = &wall_time {
        body.push_str(section);
    }
    let files = FileCounts::of(node, threshold);
    body.push_str(&render_threshold_summary(&files, threshold));
    body.push_str(&render_filter_group(files.total));
    body.push_str("      <table class=\"coverage-summary\" id=\"cov-file-table\">\n");
    body.push_str(&render_summary_table_header());
    body.push_str("        <tbody>\n");
    for child in children {
        body.push_str(&render_summary_row(child, threshold, ctx.physical_paths));
    }
    body.push_str("        </tbody>\n");
    body.push_str("      </table>\n");
    body.push_str("    </div>\n");
    render_page(&PageInput {
        title: &title,
        depth,
        body: &body,
        has_wall_time: wall_time.is_some(),
    })
}

/// The files below one node, and how many of them miss the threshold.
struct FileCounts {
    total: usize,
    below: usize,
}

impl FileCounts {
    /// Count the files of `node` and of its subfolders. A folder has no count of
    /// its own: its average can meet the threshold while one of its files does not.
    fn of(node: &ReportNode, threshold: f64) -> Self {
        if node.is_file() {
            return Self { total: 1, below: usize::from(node.summary.lines.pct < threshold) };
        }
        node.children().iter().map(|child| Self::of(child, threshold)).fold(
            Self { total: 0, below: 0 },
            |sum, counts| Self { total: sum.total + counts.total, below: sum.below + counts.below },
        )
    }
}

/// One-line summary above the file table: "N of M files fall below the
/// X% coverage threshold".
///
/// The count is against `summary.lines.pct`; `threshold` also drives colour
/// bucketing for every metric, so a file with 95% lines and 30% branches
/// counts as above while its branch cell still renders red.
fn render_threshold_summary(files: &FileCounts, threshold: f64) -> String {
    let FileCounts { total, below } = *files;
    if total == 0 {
        return String::new();
    }
    let attrs = format!(
        "id=\"cov-threshold-summary\" aria-live=\"polite\" data-threshold-pct=\"{threshold:.2}\" data-total-files=\"{total}\" data-below-files=\"{below}\""
    );
    if below == 0 {
        return format!(
            "      <p class=\"threshold-summary\" {attrs}><strong>All {total} files</strong> meet the {threshold}% coverage threshold.</p>\n",
        );
    }
    format!(
        "      <p class=\"threshold-summary\" {attrs}><strong>{below}</strong> of {total} files fall below the {threshold}% coverage threshold.</p>\n",
    )
}

/// Filter input + live count region. JS enhances both; without JS the
/// input is still focusable and the region stays empty.
fn render_filter_group(file_count: usize) -> String {
    format!(
        concat!(
            "      <div class=\"filter-group\">\n",
            "        <label class=\"filter-group__label\" for=\"cov-filter\">Filter files</label>\n",
            "        <input class=\"filter-input\" id=\"cov-filter\" type=\"search\" autocomplete=\"off\" spellcheck=\"false\" placeholder=\"type to filter, press / to focus\" aria-controls=\"cov-file-table\" aria-describedby=\"cov-filter-count\">\n",
            "        <div class=\"filter-count\" id=\"cov-filter-count\" role=\"status\" aria-atomic=\"true\" data-total=\"{total}\"></div>\n",
            "      </div>\n",
        ),
        total = file_count,
    )
}

fn render_summary_table_header() -> String {
    let mut out = String::from("        <thead><tr>");
    for col in ["File", "Statements", "Branches", "Functions", "Lines"] {
        let _ = write!(out, "<th>{col}</th>");
    }
    out.push_str("</tr></thead>\n");
    out
}

fn render_summary_row(child: &ReportNode, threshold: f64, paths: &PhysicalPaths) -> String {
    let href = html_attr(paths.href_from_parent(child));
    let display = html_text(&child.name);
    let row_class = pct_class(child.summary.lines.pct, threshold);
    let files = FileCounts::of(child, threshold);
    let mut out = format!(
        "          <tr class=\"row-{row_class}\" data-file=\"{file}\" data-files=\"{total}\" data-files-below=\"{below}\">\n",
        file = html_attr(&child.name),
        total = files.total,
        below = files.below,
    );
    let _ = writeln!(out, "            <td class=\"file\"><a href=\"{href}\">{display}</a></td>");
    let metrics = [
        ("Statements", child.summary.statements),
        ("Branches", child.summary.branches),
        ("Functions", child.summary.functions),
        ("Lines", child.summary.lines),
    ];
    for (idx, (label, metric)) in metrics.iter().enumerate() {
        out.push_str(&render_summary_metric_cell(
            label,
            *metric,
            threshold,
            idx == metrics.len() - 1,
        ));
    }
    out.push_str("          </tr>\n");
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pct is clamped to 0.0..=100.0 before the cast"
)]
fn render_summary_metric_cell(
    label: &str,
    metric: Metric,
    threshold: f64,
    include_meter: bool,
) -> String {
    let mc = pct_class(metric.pct, threshold);
    // The page policy blocks `style` attributes, so the width of the fill is an
    // SVG attribute.
    let meter = if include_meter {
        let pct = metric.pct.clamp(0.0, 100.0);
        format!(
            "<span class=\"cov-meter cov-meter--{mc}\" role=\"meter\" aria-label=\"{label} coverage\" aria-valuenow=\"{val}\" aria-valuemin=\"0\" aria-valuemax=\"100\"><svg class=\"cov-meter__fill\" viewBox=\"0 0 100 1\" preserveAspectRatio=\"none\" aria-hidden=\"true\"><rect width=\"{val}\" height=\"1\"/></svg></span>",
            val = pct as u32,
        )
    } else {
        String::new()
    };
    format!(
        "            <td class=\"pct {mc}\">{:.2}%<span class=\"quiet\"> ({}/{})</span>{meter}</td>\n",
        metric.pct, metric.covered, metric.total,
    )
}
