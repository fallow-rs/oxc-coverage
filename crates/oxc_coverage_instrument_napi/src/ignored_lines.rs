//! `ignore start` and `ignore stop` comments in the original source.
//!
//! A transform before the instrumenter can move or remove comments, so Vitest
//! looks for these comments in the original text and ignores whole lines.

use std::collections::BTreeMap;

use oxc_coverage_instrument::FileCoverage;
use serde::{Deserialize, Serialize};

/// The comments that a coverage mode reads.
#[derive(Clone, Copy)]
pub enum LineHints {
    /// `istanbul ignore start` and `istanbul ignore stop`.
    Istanbul,
    /// Also the tools `v8`, `c8` and `node:coverage`, and `ignore next <n>`.
    V8,
}

impl LineHints {
    const fn tools(self) -> &'static [&'static str] {
        match self {
            Self::Istanbul => &["istanbul"],
            Self::V8 => &["istanbul", "v8", "c8", "node:coverage"],
        }
    }
}

enum Hint {
    Start,
    Stop,
    Next(u32),
}

/// Inclusive ranges of ignored lines, by original file.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct IgnoredLines(BTreeMap<String, Vec<(u32, u32)>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Originals {
    #[serde(default)]
    sources: Vec<Option<String>>,
    #[serde(default)]
    sources_content: Vec<Option<String>>,
}

impl IgnoredLines {
    /// Read the comments in the `sourcesContent` of a source map.
    pub fn in_source_map(source_map: &str, hints: LineHints) -> Self {
        // A second parse of the map is only necessary for a map with a hint.
        if !source_map.contains("ignore") {
            return Self::default();
        }
        let Ok(originals) = serde_json::from_str::<Originals>(source_map) else {
            return Self::default();
        };
        let files = originals.sources.into_iter().zip(originals.sources_content);
        Self(
            files
                .filter_map(|(path, text)| Some((path?, ignored_ranges(&text?, hints))))
                .filter(|(_, ranges)| !ranges.is_empty())
                .collect(),
        )
    }

    /// Read the comments in a file that has no source map.
    pub fn in_file(path: &str, text: &str, hints: LineHints) -> Self {
        let ranges = ignored_ranges(text, hints);
        if ranges.is_empty() {
            return Self::default();
        }
        Self(BTreeMap::from([(path.to_string(), ranges)]))
    }

    /// Whether `line` of the file `path` is an ignored line.
    pub fn contains(&self, path: &str, line: u32) -> bool {
        self.0.get(path).is_some_and(|ranges| is_in(ranges, line))
    }

    /// Remove each entry that starts on an ignored line.
    pub fn remove_from(&self, coverage: &mut FileCoverage) {
        let Some(ranges) = self.0.get(&coverage.path) else {
            return;
        };
        let ignored = |line: u32| is_in(ranges, line);

        coverage.statement_map.retain(|_, loc| !ignored(loc.start.line));
        coverage
            .fn_map
            .retain(|_, entry| !ignored(entry.decl.start.line) && !ignored(entry.loc.start.line));
        let hits = &mut coverage.b;
        coverage.branch_map.retain(|id, branch| {
            let kept: Vec<bool> =
                branch.locations.iter().map(|arm| !ignored(arm.start.line)).collect();
            let mut keep = kept.iter();
            branch.locations.retain(|_| keep.next() == Some(&true));
            if let Some(arms) = hits.get_mut(id) {
                let mut keep = kept.iter();
                arms.retain(|_| keep.next() == Some(&true));
            }
            !ignored(branch.loc.start.line) && !branch.locations.is_empty()
        });
        coverage.prune_orphan_counters();
    }
}

fn is_in(ranges: &[(u32, u32)], line: u32) -> bool {
    ranges.iter().any(|&(first, last)| first <= line && line <= last)
}

fn ignored_ranges(text: &str, hints: LineHints) -> Vec<(u32, u32)> {
    let mut ranges = Vec::new();
    let mut open: Option<u32> = None;
    if !text.contains("ignore") {
        return ranges;
    }
    for (line, content) in (1_u32..).zip(text.lines()) {
        match hint(content, hints) {
            Some(Hint::Start) => {
                open.get_or_insert(line);
            }
            Some(Hint::Stop) => ranges.extend(open.take().map(|first| (first, line))),
            Some(Hint::Next(count)) => ranges.push((line, line.saturating_add(count))),
            None => {}
        }
    }
    ranges.extend(open.map(|first| (first, u32::MAX)));
    ranges
}

fn hint(line: &str, hints: LineHints) -> Option<Hint> {
    line.match_indices("ignore").find_map(|(at, word)| {
        let tool = line[..at].trim_end();
        let kind = line[at + word.len()..].trim_start();
        let has_spaces = tool.len() < at && kind.len() < line.len() - at - word.len();
        if !has_spaces || !hints.tools().iter().any(|name| tool.ends_with(name)) {
            return None;
        }
        let end = kind.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        match &kind[..end.unwrap_or(kind.len())] {
            "start" => return Some(Hint::Start),
            "stop" => return Some(Hint::Stop),
            _ => {}
        }
        if matches!(hints, LineHints::Istanbul) {
            return None;
        }
        let count = kind.strip_prefix("next")?.trim_start();
        let digits = count.find(|c: char| !c.is_ascii_digit()).unwrap_or(count.len());
        count[..digits].parse().ok().map(Hint::Next)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_include_the_comment_lines() {
        let text = "a\n/* istanbul ignore start */\nb\n/* istanbul ignore stop */\nc\n\
                    // istanbul ignore start -- reason\nd";
        assert_eq!(ignored_ranges(text, LineHints::Istanbul), [(2, 4), (6, u32::MAX)]);
    }

    #[test]
    fn a_longer_word_is_not_a_range_comment() {
        let text = "// v8 ignore starting\na\n// v8 ignore start\nb\n// v8 ignore stop_1\nc\n\
                    // v8 ignore stop\nd";
        assert_eq!(ignored_ranges(text, LineHints::V8), [(3, 7)]);
    }

    #[test]
    fn only_v8_coverage_reads_the_other_tools_and_line_counts() {
        let text = "/* v8 ignore next 2 */\na\nb\n/* c8 ignore start */\nc\n/* v8 ignore stop */\n\
                    /* v8 ignore next */\nd";
        assert_eq!(ignored_ranges(text, LineHints::V8), [(1, 3), (4, 6)]);
        assert_eq!(ignored_ranges(text, LineHints::Istanbul), []);
    }
}
