//! Markup of the wall-time section: a summary line, the filter controls and
//! one table row per sampled function, hottest first.
//!
//! The page CSP blocks `style` attributes, so every histogram bar takes its
//! geometry from SVG path data and its colour from a class.

use std::fmt::Write as _;

use oxc_coverage_report::ReportNode;

use super::index::{FunctionTiming, WallTimeIndex};
use super::store::BUCKETS;
use crate::escape::{html_attr, html_text};
use crate::html::paths::PhysicalPaths;

/// Rows on a folder page. A folder lists every function below it, so the
/// root page of a large project would otherwise repeat the whole report.
const FOLDER_ROWS: usize = 100;

/// Share of the self time that the hot functions cover together.
const HOT_SHARE: f64 = 0.8;

/// Histogram geometry in SVG user units.
const BAR_STEP: usize = 6;
const BAR_WIDTH: usize = 5;
const CHART_HEIGHT: f64 = 24.0;
/// Floor for a bucket with calls, so a single call stays visible.
const MIN_BAR: f64 = 2.0;

struct Row<'a> {
    timing: &'a FunctionTiming,
    href: String,
    /// Path of the owning file, on pages that list more than one file.
    file: Option<&'a str>,
}

/// Section for the detail page of the file with the coverage path `path`.
pub fn render_file_section(index: &WallTimeIndex, path: &str) -> Option<String> {
    let rows = index
        .file(path)
        .iter()
        .map(|timing| Row { timing, href: line_fragment(timing.line), file: None })
        .collect();
    render_section(rows, usize::MAX)
}

/// Section for the index page of `folder`, over every file below it.
pub fn render_folder_section(
    index: &WallTimeIndex,
    folder: &ReportNode,
    paths: &PhysicalPaths,
) -> Option<String> {
    let rows = index
        .below(folder)
        .into_iter()
        .map(|(file, timing)| Row {
            timing,
            href: paths.href_below(folder, file) + &line_fragment(timing.line),
            file: Some(&file.relative_path),
        })
        .collect();
    render_section(rows, FOLDER_ROWS)
}

fn line_fragment(line: u32) -> String {
    if line == 0 { String::new() } else { format!("#L{line}") }
}

fn render_section(mut rows: Vec<Row<'_>>, limit: usize) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    rows.sort_by(|a, b| {
        let (left, right) = (a.timing, b.timing);
        right
            .self_ms
            .total_cmp(&left.self_ms)
            .then_with(|| right.total_ms.total_cmp(&left.total_ms))
            .then_with(|| (a.file, left.line, &left.name).cmp(&(b.file, right.line, &right.name)))
    });
    let self_ms: f64 = rows.iter().map(|row| row.timing.self_ms).sum();
    let hot = hot_count(&rows, self_ms);
    let count = rows.len();

    let mut out = String::from("      <details class=\"wall-time\" open>\n");
    let _ = writeln!(
        out,
        "        <summary><h2>Wall time</h2> <span class=\"wt-total\">{count} sampled {}, {} ms self time</span></summary>",
        plural(count, "function", "functions"),
        milliseconds(self_ms),
    );
    let _ = writeln!(out, "        <p class=\"wt-note\">{}</p>", note(&rows, hot, limit));
    out.push_str(&render_controls(hot));
    out.push_str(concat!(
        "        <div class=\"wt-scroll\" role=\"region\" aria-label=\"Wall time by function\" tabindex=\"0\">\n",
        "          <table class=\"wt-table\" id=\"wt-table\">\n",
        "            <thead><tr>",
        "<th scope=\"col\" data-sortable>Function</th>",
        "<th scope=\"col\" data-sortable aria-sort=\"descending\">Self (ms)</th>",
        "<th scope=\"col\" data-sortable>Total (ms)</th>",
        "<th scope=\"col\" data-sortable>Mean (ms)</th>",
        "<th scope=\"col\" data-sortable>p95 (ms)</th>",
        "<th scope=\"col\" data-sortable>Max (ms)</th>",
        "<th scope=\"col\" data-sortable>Samples</th>",
        "<th scope=\"col\">Calls by total time",
        "<span class=\"wt-axis\" aria-hidden=\"true\"><span>&lt;0.25 ms</span><span>4+ s</span></span></th>",
        "</tr></thead>\n",
        "            <tbody>\n",
    ));
    for (position, row) in rows.iter().take(limit).enumerate() {
        out.push_str(&render_row(row, self_ms, position < hot));
    }
    out.push_str("            </tbody>\n          </table>\n        </div>\n      </details>\n");
    Some(out)
}

/// Number of leading rows that reach [`HOT_SHARE`] of the self time, or `0`
/// when no row has self time.
fn hot_count(rows: &[Row<'_>], self_ms: f64) -> usize {
    if self_ms <= 0.0 {
        return 0;
    }
    let mut covered = 0.0;
    let below = rows.iter().take_while(|row| {
        covered += row.timing.self_ms;
        covered < self_ms * HOT_SHARE
    });
    (below.count() + 1).min(rows.len())
}

/// How to read the numbers. Every part is a fixed phrase or a number, so the
/// result needs no escaping.
fn note(rows: &[Row<'_>], hot: usize, limit: usize) -> String {
    let strides = rows.iter().map(|row| row.timing.sample_every);
    let (low, high) =
        strides.fold((u32::MAX, 1), |(low, high), (min, max)| (low.min(min), high.max(max)));
    let mut out = if high == 1 {
        "The instrumenter sampled every call.".to_owned()
    } else if low == high {
        format!(
            "The instrumenter sampled 1 in {high} calls. Times are sums over the sampled calls. The table does not list functions without a sampled call."
        )
    } else {
        format!(
            "The instrumenter sampled between 1 in {low} and 1 in {high} calls. Compare times only between functions with the same sample rate."
        )
    };
    out.push_str(" Self time excludes nested sampled calls and awaited time. Histogram bars use a log scale.");
    if hot > 0 {
        let _ = write!(
            out,
            " {hot} hot {} up at least 80% of the self time.",
            plural(hot, "function makes", "functions make"),
        );
    }
    if rows.len() > limit {
        let _ = write!(out, " The table lists the {limit} functions with the most self time.");
    }
    out
}

/// Hidden until `wall-time.js` runs, because the controls do nothing without
/// it.
fn render_controls(hot: usize) -> String {
    let mut out = String::from(concat!(
        "        <div class=\"wt-controls\" hidden>\n",
        "          <div class=\"filter-group\">\n",
        "            <label class=\"filter-group__label\" for=\"wt-filter\">Filter functions</label>\n",
        "            <input class=\"filter-input\" id=\"wt-filter\" type=\"search\" autocomplete=\"off\" spellcheck=\"false\" aria-controls=\"wt-table\" aria-describedby=\"wt-count\">\n",
        "          </div>\n",
    ));
    if hot > 0 {
        out.push_str("          <button type=\"button\" class=\"btn-ghost\" id=\"wt-hot-only\" aria-pressed=\"false\" aria-controls=\"wt-table\">Hot functions only</button>\n");
    }
    out.push_str(
        "          <div class=\"filter-count\" id=\"wt-count\" role=\"status\" aria-atomic=\"true\"></div>\n        </div>\n",
    );
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a mean over more than 2^52 samples does not need the last digit"
)]
fn render_row(row: &Row<'_>, self_ms: f64, hot: bool) -> String {
    let Row { timing, href, file } = row;
    let (hot_attr, hot_tag) =
        if hot { (" data-hot", " <span class=\"wt-hot\">hot</span>") } else { ("", "") };
    let location = match (file, timing.line) {
        (Some(file), 0) => html_text(file),
        (Some(file), line) => format!("{}:{line}", html_text(file)),
        (None, 0) => "unknown line".to_owned(),
        (None, line) => format!("line {line}"),
    };
    let name = if timing.name.is_empty() { "(unnamed)" } else { &timing.name };
    let mut out = format!(
        "              <tr{hot_attr}><th scope=\"row\"><a class=\"wt-name\" href=\"{}\">{}</a>{hot_tag}<span class=\"wt-loc\">{location}</span></th>",
        html_attr(href),
        html_text(name),
    );
    let _ = write!(
        out,
        "<td data-sort=\"{}\">{} <span class=\"wt-share\">{}</span></td>",
        timing.self_ms,
        milliseconds(timing.self_ms),
        share(timing.self_ms, self_ms),
    );
    push_milliseconds_cell(&mut out, timing.total_ms);
    push_milliseconds_cell(&mut out, timing.total_ms / timing.samples as f64);
    match timing.buckets.as_ref().and_then(p95_bucket) {
        Some(bucket) => {
            let _ = write!(out, "<td data-sort=\"{bucket}\">{}</td>", bucket_bound(bucket));
        }
        None => out.push_str("<td data-sort=\"-1\">n/a</td>"),
    }
    push_milliseconds_cell(&mut out, timing.max_ms);
    let _ = write!(out, "<td data-sort=\"{0}\">{0}</td>", timing.samples);
    let chart = timing.buckets.as_ref().map_or_else(|| "n/a".to_owned(), render_histogram);
    let _ = writeln!(out, "<td class=\"wt-dist\">{chart}</td></tr>");
    out
}

fn push_milliseconds_cell(out: &mut String, value: f64) {
    let _ = write!(out, "<td data-sort=\"{value}\">{}</td>", milliseconds(value));
}

/// Fixed two-decimal milliseconds, so a column stays aligned and one unit
/// covers every row.
fn milliseconds(value: f64) -> String {
    if value > 0.0 && value < 0.005 { "&lt;0.01".to_owned() } else { format!("{value:.2}") }
}

fn share(part: f64, whole: f64) -> String {
    if whole <= 0.0 {
        return "0%".to_owned();
    }
    let percent = part / whole * 100.0;
    if percent > 0.0 && percent < 1.0 { "&lt;1%".to_owned() } else { format!("{percent:.0}%") }
}

/// Bucket that holds the 95th percentile call.
fn p95_bucket(buckets: &[u64; BUCKETS]) -> Option<usize> {
    let total = buckets.iter().fold(0_u64, |sum, &count| sum.saturating_add(count));
    let rank = total - total / 20;
    let mut seen = 0_u64;
    buckets.iter().position(|&count| {
        seen = seen.saturating_add(count);
        count > 0 && seen >= rank
    })
}

/// Lower bound in ms of bucket `bucket`, which must be at least 1.
fn bucket_start(bucket: usize) -> String {
    if bucket < 3 {
        // The two buckets below 1 ms start at 0.25 ms and 0.5 ms.
        return if bucket == 1 { "0.25" } else { "0.5" }.to_owned();
    }
    (1_u32 << (bucket - 3)).to_string()
}

/// The p95 cell: a histogram gives only the bound of the bucket.
fn bucket_bound(bucket: usize) -> String {
    if bucket + 1 == BUCKETS {
        format!("&ge;{}", bucket_start(bucket))
    } else {
        format!("&lt;{}", bucket_start(bucket + 1))
    }
}

fn bucket_range(bucket: usize) -> String {
    if bucket == 0 {
        format!("below {} ms", bucket_start(1))
    } else if bucket + 1 == BUCKETS {
        format!("at {} ms or more", bucket_start(bucket))
    } else {
        format!("at {} to {} ms", bucket_start(bucket), bucket_start(bucket + 1))
    }
}

/// `log2(count + 1)`, which is above zero for a bucket with one call.
#[expect(clippy::cast_precision_loss, reason = "the result is rounded to a whole SVG unit")]
fn log2(count: u64) -> f64 {
    (count as f64 + 1.0).log2()
}

/// Inline bar chart with one bar per bucket. Bar heights are logarithmic: most
/// calls of a hot function are fast, and a linear scale hides the slow ones
/// that make it hot. The `<title>` names each bucket that has calls, for
/// assistive technology and as a pointer tooltip.
fn render_histogram(buckets: &[u64; BUCKETS]) -> String {
    let max = buckets.iter().copied().max().unwrap_or(0).max(1);
    let mut bars = String::new();
    let mut title = String::from("Calls by total time: ");
    for (bucket, &count) in buckets.iter().enumerate().filter(|(_, count)| **count > 0) {
        let height = (CHART_HEIGHT * log2(count) / log2(max)).round().max(MIN_BAR);
        let x = bucket * BAR_STEP;
        let _ = write!(bars, "M{x} {CHART_HEIGHT}v-{height}h{BAR_WIDTH}v{height}z");
        let separator = if title.ends_with(": ") { "" } else { ", " };
        let _ = write!(title, "{separator}{count} {}", bucket_range(bucket));
    }
    format!(
        "<svg class=\"wt-hist\" viewBox=\"0 0 {} {CHART_HEIGHT}\" preserveAspectRatio=\"none\" role=\"img\"><title>{title}</title><path d=\"{bars}\"/></svg>",
        BUCKETS * BAR_STEP - 1,
    )
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}
