//! V8 inspector coverage to Istanbul `FileCoverage` conversion.
//!
//! V8's inspector protocol reports coverage as `[startOffset, endOffset, count]`
//! ranges grouped by function. Istanbul reporters consume per-statement,
//! per-function, and per-branch hit counts keyed by (line, column). This crate
//! takes a pre-built `FileCoverage` (typically produced by an AST-traversal
//! pass in an instrumenter) and fills in its hit-count maps from V8 ranges.
//!
//! ## Position semantics
//!
//! Istanbul's `Position` is 1-based line + 0-based UTF-16 column. V8 ranges are
//! absolute UTF-16 code-unit offsets into the V8-visible source. Oxc branch
//! body spans use UTF-8 byte offsets, so this crate converts source-side
//! coordinates to absolute UTF-16 offsets before intersecting V8 ranges.
//!
//! ## Wrapper base
//!
//! Node wraps every CommonJS module in `(function(exports,require,module,...){`.
//! Some coverage producers report offsets relative to a wrapped source. Pass
//! their wrapper prefix length in UTF-16 code units so source-side coordinates
//! use the same base. Node inspector coverage is normally source-relative, so
//! its wrapper length is zero.
//!
//! ## Merging runs
//!
//! [`merge_script_functions`] adds up the coverage of several runs of one
//! script, as `@bcoe/v8-coverage` does, before the combined ranges are
//! converted.
//!
//! ## Companion helpers for inline / external source maps
//!
//! V8 coverage data does not carry source-map information; the source itself
//! does, via a `//# sourceMappingURL=` trailer. [`extract_inline_source_map`]
//! decodes the inline `data:application/json` form and
//! [`extract_external_source_mapping_url`] reports the trailer URL when it is
//! not a data URL. Callers can attach the result as `FileCoverage.input_source_map`
//! and chain through `oxc_coverage_source_maps::remap_coverage` to resolve
//! positions back to the original source.

mod merge;
mod range_index;
mod source_index;
mod source_map_url;

use std::cell::LazyCell;
use std::collections::BTreeMap;

use oxc_coverage_types::{FileCoverage, Location, Position};
use serde::{
    Deserialize, Serialize,
    de::{Error, Unexpected, Visitor},
};

use crate::range_index::RangeIndex;
use crate::source_index::SourceIndex;

pub use crate::merge::merge_script_functions;
pub use crate::source_map_url::{extract_external_source_mapping_url, extract_inline_source_map};

/// A function's coverage data as reported by the V8 inspector.
///
/// Serializes to / from the same JSON shape as the Chrome DevTools Protocol's
/// [`Profiler.FunctionCoverage`](https://chromedevtools.github.io/devtools-protocol/tot/Profiler/#type-FunctionCoverage)
/// so callers can hand the V8 inspector's output straight through.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V8FunctionCoverage {
    /// Function name as reported by V8 (may be empty for anonymous functions
    /// or the implicit top-level module function).
    #[serde(rename = "functionName")]
    pub function_name: String,
    /// One or more UTF-16 code-unit ranges. With `is_block_coverage = false` there is
    /// exactly one range (the whole function); with `is_block_coverage = true`
    /// the outermost range covers the function and inner ranges cover blocks.
    pub ranges: Vec<V8CoverageRange>,
    /// When true, `ranges` includes block-level subdivisions. When false, the
    /// only count is at function granularity.
    #[serde(rename = "isBlockCoverage")]
    pub is_block_coverage: bool,
}

/// A single V8 coverage range.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct V8CoverageRange {
    /// UTF-16 code-unit offset of the range start (inclusive).
    #[serde(rename = "startOffset")]
    pub start_offset: u32,
    /// UTF-16 code-unit offset of the range end (exclusive).
    #[serde(rename = "endOffset")]
    pub end_offset: u32,
    /// Hit count. Zero means the range was reachable but never executed.
    /// A merge of several runs can give a larger count, which becomes
    /// `u32::MAX`.
    #[serde(deserialize_with = "deserialize_saturating_count")]
    pub count: u32,
}

fn deserialize_saturating_count<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct CountVisitor;

    impl Visitor<'_> for CountVisitor {
        type Value = u32;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an integer")
        }

        fn visit_u64<E: Error>(self, value: u64) -> Result<Self::Value, E> {
            Ok(u32::try_from(value).unwrap_or(u32::MAX))
        }

        // `serde_json` reads an integer above `u64::MAX` as a float.
        fn visit_f64<E: Error>(self, value: f64) -> Result<Self::Value, E> {
            if value > f64::from(u32::MAX) && value.fract() == 0.0 {
                Ok(u32::MAX)
            } else {
                Err(E::invalid_type(Unexpected::Float(value), &self))
            }
        }
    }

    deserializer.deserialize_u32(CountVisitor)
}

/// The distance in UTF-16 code units within which a V8 range end can still
/// match a branch arm end.
const ARM_TOLERANCE: u32 = 4;

/// The V8 function name of the code that runs the static fields and the
/// static blocks of a class.
const STATIC_INITIALIZER_NAME: &str = "<static_initializer>";

/// The V8 function name of the code that runs the instance fields of a class.
const INSTANCE_INITIALIZER_NAME: &str = "<instance_members_initializer>";

/// The byte spans of the class member code that V8 runs in a class
/// initializer.
///
/// Build it with [`ClassMemberSpans::new`] and pass it to
/// [`apply_v8_coverage_with_class_members`]. Each span is a `(start, end)`
/// UTF-8 byte range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClassMemberSpans {
    /// The value of each static field and static accessor, and each static
    /// block. V8 runs this code in `<static_initializer>`.
    pub static_members: Vec<(u32, u32)>,
    /// The value of each instance field and instance accessor. V8 runs this
    /// code in `<instance_members_initializer>`.
    pub instance_members: Vec<(u32, u32)>,
    /// Each computed member key. V8 runs this code with the class definition,
    /// not in an initializer.
    pub computed_keys: Vec<(u32, u32)>,
}

impl ClassMemberSpans {
    /// Spans from the static member code, the instance member code, and the
    /// computed keys.
    #[must_use]
    pub const fn new(
        static_members: Vec<(u32, u32)>,
        instance_members: Vec<(u32, u32)>,
        computed_keys: Vec<(u32, u32)>,
    ) -> Self {
        Self { static_members, instance_members, computed_keys }
    }
}

/// The class initializer that runs a range.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Initializer {
    Static,
    Instance,
}

/// When V8 runs the code of a class member.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberCode {
    /// In an initializer.
    Initializer(Initializer),
    /// With the class definition.
    Definition,
}

/// A class member span in UTF-16 code units.
#[derive(Clone, Copy)]
struct MemberSpan {
    start: u32,
    end: u32,
    code: MemberCode,
}

/// How a branch arm finds its own V8 range.
#[derive(Clone, Copy)]
enum ArmMatch {
    /// Both range ends sit within [`ARM_TOLERANCE`] of the arm body span.
    Near,
    /// V8 has no range for the arm, as for a default value or the `optional-chain`
    /// arm for `null` or `undefined`. A range near the arm is one of its parts.
    NoRange,
    /// As `Near` for an operand of `&&`, `||` or `??`, except that the range
    /// does not start inside the operand: V8 starts it at or before the
    /// operand, and a range that starts later belongs to a part of it, such as
    /// an optional chain.
    Operand,
    /// As `Operand` for an `if` arm. The body span of an `else` starts at the end
    /// of the `if` body, so the arm [`Location`] comes second. The location of
    /// the first arm can be the whole statement. A range near that location is
    /// the block around the `if`, not the arm.
    IfArm,
    /// The arm of an `optional-chain` that runs. V8 starts the range at the
    /// `?.` token and ends it at the end of the link, so the smallest range
    /// around the last code unit of the link gives the count.
    LinkEnd,
    /// A `cond-expr` arm. V8 starts the arm range at the `?` or `:` token, and
    /// a comment or a line break can come before or after that token. The
    /// body span runs from the end of the previous operand to the end of the
    /// arm, so the range must start in the gap before the arm.
    Window,
}

#[derive(Clone, Copy)]
struct CoverageRangeWithMode {
    range: V8CoverageRange,
    is_block_coverage: bool,
    /// The outer range of a record, which is the function itself.
    is_function: bool,
    /// The initializer for the outer range of an initializer record.
    initializer: Option<Initializer>,
}

struct CoverageContext<'a> {
    source_index: &'a SourceIndex,
    arm_ranges: &'a [V8CoverageRange],
    /// Every V8 range, in the order of the records.
    container_ranges: &'a [CoverageRangeWithMode],
    container_index: &'a RangeIndex,
    /// Class member code.
    member_spans: &'a [MemberSpan],
    wrapper_length_utf16: u32,
    /// The code units at the start of the source that V8 did not get. See
    /// [`removed_bom_length`].
    removed_length_utf16: u32,
    /// The end offset of the source, in the coordinates of the V8 ranges.
    script_end: u32,
}

impl CoverageContext<'_> {
    /// The range that counts the runs of the statement or expression at
    /// `[start, end)`: the smallest range that contains its start.
    ///
    /// After a `throw`, `return`, `break` or `continue` in a nested block, V8
    /// starts a new range that ends before the end of the function. It can end
    /// inside the statement, for example before the last arm of
    /// `return a ? b : c`, so no range has to contain the whole statement.
    ///
    /// A function that starts with the code and ends in it is a value, as in
    /// `const f = () => 1` or `function () {} || g`. Its count is the number of
    /// calls, not the number of times that the code ran.
    ///
    /// The range of the script is not a value: a script can be one statement.
    /// V8 leaves out the script record when the script did not run after the
    /// last reset of the counters. Code with no other range then has no range.
    fn container_at_start(&self, start: u32, end: u32) -> Option<CoverageRangeWithMode> {
        // An empty span is in a range that ends at the span.
        let head_end = end.min(start.saturating_add(1));
        self.narrowest_container(start, |entry| {
            let range = entry.range;
            let is_script = range.start_offset <= self.wrapper_length_utf16
                && range.end_offset >= self.script_end;
            let is_value = entry.is_function
                && !is_script
                && range.start_offset == start
                && range.end_offset <= end;
            range.start_offset <= start
                && range.end_offset >= head_end
                && !is_value
                && entry
                    .initializer
                    .is_none_or(|initializer| self.initializer_runs(initializer, range, start, end))
        })
    }

    /// The count of the function with the given body.
    ///
    /// V8 gives a function a range from its parameters, so its range is larger
    /// than the body. A range equal to the body is another function: the value
    /// of an arrow, as in `(a) => (b) => a + b`.
    fn count_for_function(&self, body: &Location) -> u32 {
        let (start, end) = self.location_utf16_span(body);
        self.smallest_container(start, end, true).map_or(0, |entry| entry.range.count)
    }

    /// The smallest range that contains `offset`, or ends there, and passes
    /// `test`.
    fn narrowest_container(
        &self,
        offset: u32,
        test: impl Fn(&CoverageRangeWithMode) -> bool,
    ) -> Option<CoverageRangeWithMode> {
        self.container_index
            .narrowest_containing(offset, |position| test(&self.container_ranges[position]))
            .map(|position| self.container_ranges[position])
    }

    /// The smallest range that contains `[start, end)`.
    ///
    /// With `strict`, a range equal to `[start, end)` does not count as a
    /// container. The ranges of the class initializers do not show which code
    /// each initializer runs. Some V8 versions give both initializers the same
    /// range, the class body, and a range can include a computed key. See
    /// [`Self::initializer_runs`].
    fn smallest_container(
        &self,
        start: u32,
        end: u32,
        strict: bool,
    ) -> Option<CoverageRangeWithMode> {
        self.narrowest_container(start, |entry| {
            let range = entry.range;
            range.start_offset <= start
                && range.end_offset >= end
                && (!strict || range.start_offset < start || range.end_offset > end)
                && entry
                    .initializer
                    .is_none_or(|initializer| self.initializer_runs(initializer, range, start, end))
        })
    }

    /// False when the class member code at `[start, end)` does not run in
    /// `initializer`, whose outer range is `range`.
    ///
    /// The member is the widest member span in `range` that contains the
    /// code. That is a member of the class that owns `range`, not of a class
    /// inside it. Code in no member is a method body. V8 normally reports a
    /// record for each method, but some coverage has no record for a method
    /// that never ran. That body keeps the instance initializer range,
    /// because the count of that range is 0 when the class has no instances.
    fn initializer_runs(
        &self,
        initializer: Initializer,
        range: V8CoverageRange,
        start: u32,
        end: u32,
    ) -> bool {
        // With no spans, as from `apply_v8_coverage`, every range counts.
        if self.member_spans.is_empty() {
            return true;
        }
        self.member_spans
            .iter()
            .filter(|member| {
                member.start <= start
                    && member.end >= end
                    && member.start >= range.start_offset
                    && member.end <= range.end_offset
            })
            .max_by_key(|member| member.end.saturating_sub(member.start))
            .map_or(initializer == Initializer::Instance, |member| {
                member.code == MemberCode::Initializer(initializer)
            })
    }

    /// The count of the V8 range that matches one branch arm, if any.
    ///
    /// An empty body span (a synthetic `else`) never matches. See [`ArmMatch`]
    /// for the match rules.
    fn tight_arm_count(
        &self,
        arm_loc: &Location,
        body_byte_span: Option<(u32, u32)>,
        mode: ArmMatch,
    ) -> Option<u32> {
        let (body_start, body_end) = self.arm_utf16_span(arm_loc, body_byte_span);
        if body_start >= body_end {
            return None;
        }
        match mode {
            ArmMatch::NoRange => None,
            ArmMatch::Near => self.best_arm_range_count(
                body_start,
                body_end,
                body_start.saturating_add(ARM_TOLERANCE),
            ),
            ArmMatch::LinkEnd => {
                Some(self.smallest_block_range_count(body_end - 1, body_end, false).unwrap_or(0))
            }
            ArmMatch::Window if body_byte_span.is_some() => {
                let (location_start, location_end) = self.location_utf16_span(arm_loc);
                self.window_arm_range_count(body_start, location_start, location_end, body_end)
            }
            ArmMatch::Window | ArmMatch::Operand => {
                self.best_arm_range_count(body_start, body_end, body_start)
            }
            ArmMatch::IfArm => {
                self.best_arm_range_count(body_start, body_end, body_start).or_else(|| {
                    let (start, end) = self.location_utf16_span(arm_loc);
                    if start > body_start {
                        self.best_arm_range_count(start, end, start)
                    } else {
                        None
                    }
                })
            }
        }
    }

    /// The count of the V8 range that starts in `[gap_start, arm_start]` and
    /// ends in `[arm_end, body_end + ARM_TOLERANCE]`.
    ///
    /// The range of the closest end wins. A range that starts before
    /// `gap_start` belongs to the test or to the previous arm, and a range that
    /// starts after `arm_start` lies inside the arm.
    fn window_arm_range_count(
        &self,
        gap_start: u32,
        arm_start: u32,
        arm_end: u32,
        body_end: u32,
    ) -> Option<u32> {
        let first = self.arm_ranges.partition_point(|r| r.start_offset < gap_start);
        self.arm_ranges[first..]
            .iter()
            .take_while(|r| r.start_offset <= arm_start)
            .filter(|r| {
                r.end_offset >= arm_end && r.end_offset <= body_end.saturating_add(ARM_TOLERANCE)
            })
            .min_by_key(|r| (r.end_offset - arm_end, r.start_offset))
            .map(|r| r.count)
    }

    /// The count of an arm with no matching V8 range, from the smallest range
    /// that strictly contains the arm.
    ///
    /// V8 removes a child range whose count equals the count of its parent
    /// range, so an arm with no range of its own runs as often as its parent.
    /// V8 also joins the ranges of two `cond-expr` arms or `if` arms that touch
    /// and have the same count. Each arm then gets the count of the joined range.
    /// Without `strict`, a function that is the whole arm gives its own count.
    fn inherited_arm_count(
        &self,
        arm_loc: &Location,
        body_byte_span: Option<(u32, u32)>,
        strict: bool,
    ) -> u32 {
        if body_byte_span.is_some_and(|(start, end)| start >= end) {
            return 0;
        }
        let (arm_start, arm_end) = self.arm_utf16_span(arm_loc, body_byte_span);
        self.smallest_block_range_count(arm_start, arm_end, strict).unwrap_or(0)
    }

    /// The count of the smallest range that contains `[start, end)`, when that
    /// range comes from a block-coverage function.
    ///
    /// With `strict`, a range equal to `[start, end)` does not count as a
    /// container. A function-only record gives no block counts, so a smallest
    /// container from such a record gives `None`.
    fn smallest_block_range_count(&self, start: u32, end: u32, strict: bool) -> Option<u32> {
        self.smallest_container(start, end, strict)
            .filter(|entry| entry.is_block_coverage)
            .map(|entry| entry.range.count)
    }

    fn arm_utf16_span(&self, arm_loc: &Location, body_byte_span: Option<(u32, u32)>) -> (u32, u32) {
        match body_byte_span {
            Some((start, end)) => (
                self.to_v8_offset(self.source_index.byte_to_utf16(start)),
                self.to_v8_offset(self.source_index.byte_to_utf16(end)),
            ),
            None => self.location_utf16_span(arm_loc),
        }
    }

    fn location_utf16_span(&self, loc: &Location) -> (u32, u32) {
        let offset = |position: &Position| {
            self.to_v8_offset(self.source_index.position_to_utf16(position.line, position.column))
        };
        (offset(&loc.start), offset(&loc.end))
    }

    /// The offset in the V8 ranges of a UTF-16 offset in the source.
    const fn to_v8_offset(&self, source_offset: u32) -> u32 {
        v8_offset(source_offset, self.removed_length_utf16, self.wrapper_length_utf16)
    }

    /// The count of the nearest V8 range that starts at most [`ARM_TOLERANCE`]
    /// code units before `arm_start` and not after `last_start`, and that ends
    /// within [`ARM_TOLERANCE`] of `arm_end`. A tie goes to the narrower range.
    ///
    /// A range that ends before the arm starts belongs to the code before the
    /// arm, as `||b` in `if(a||b)c()`.
    fn best_arm_range_count(&self, arm_start: u32, arm_end: u32, last_start: u32) -> Option<u32> {
        let mut best: Option<(V8CoverageRange, u32)> = None;
        let lower = arm_start.saturating_sub(ARM_TOLERANCE);
        let start = self.arm_ranges.partition_point(|r| r.start_offset < lower);
        for r in &self.arm_ranges[start..] {
            if r.start_offset > last_start {
                break;
            }
            let dist_start = r.start_offset.abs_diff(arm_start);
            let dist_end = r.end_offset.abs_diff(arm_end);
            if dist_end > ARM_TOLERANCE || r.end_offset <= arm_start {
                continue;
            }
            let distance = dist_start + dist_end;
            match best {
                None => best = Some((*r, distance)),
                Some((prev, prev_distance)) => {
                    let prev_width = prev.end_offset.saturating_sub(prev.start_offset);
                    let this_width = r.end_offset.saturating_sub(r.start_offset);
                    if distance < prev_distance
                        || (distance == prev_distance && this_width < prev_width)
                    {
                        best = Some((*r, distance));
                    }
                }
            }
        }
        best.map(|(r, _)| r.count)
    }
}

const fn v8_offset(source_offset: u32, removed_length: u32, wrapper_length: u32) -> u32 {
    source_offset.saturating_sub(removed_length).saturating_add(wrapper_length)
}

/// The UTF-16 length of the byte order mark at the start of `source`, when V8
/// did not get it.
///
/// The ES module loader of Node.js removes the mark before V8 compiles the
/// file, so each V8 offset is one less than the offset in `source`. The CommonJS
/// loader keeps the mark. The record of the script shows the difference: it
/// starts at `wrapper_length` and ends one code unit before `source_end`, the end
/// of `source` in V8 coordinates. A partial report can have no such record. The
/// offsets then stay as they are.
fn removed_bom_length(
    source: &str,
    functions: &[V8FunctionCoverage],
    wrapper_length: u32,
    source_end: u32,
) -> u32 {
    let has_short_script_record = || {
        functions
            .iter()
            .filter_map(|function| function.ranges.first())
            .any(|range| range.start_offset == wrapper_length && range.end_offset == source_end - 1)
    };
    u32::from(source.starts_with('\u{feff}') && has_short_script_record())
}

/// Fill in the statement, function and branch hit counts of a pre-built
/// [`FileCoverage`] from V8's coverage ranges.
///
/// The caller builds `file_coverage`, typically from an instrumenter's
/// AST-traversal pass, and supplies `arm_body_byte_spans`:
/// `arm_body_byte_spans["<branch_id>"][<arm_idx>]` is the `(start, end)` UTF-8
/// byte range of that arm's body. An empty entry marks a synthetic body, such
/// as the implicit `else` of an `if`. A non-empty body span is matched against
/// V8's block ranges before falling back to the arm's [`Location`].
///
/// A branch arm with its own V8 range gets the count of that range. V8
/// removes a range whose count equals the count of its parent range, so an arm
/// with no range gets a count from its parent:
///
/// - The implicit `else` of an `if`, and the `optional-chain` arm for a value
///   that is `null` or `undefined`, get the count of the smallest range that
///   contains the start of the branch, minus the count of the other arm.
/// - The first operand of a `binary-expr` runs each time the expression does. It
///   gets the count of the smallest range that contains the start of the
///   operand, and 0 in a statement that never ran. A function that is the
///   operand does not count, and neither does a statement around the function
///   that contains the expression.
/// - Each other arm gets the count of the smallest range that contains the arm.
///   For the `optional-chain` arm that runs, that is the smallest range that
///   contains the end of the link.
///
/// V8 has no range for a default value, so a `default-arg` arm gets the call
/// count of its function, not the number of calls that used the default. The
/// first operand of a `binary-expr` in a default value has the same limit, and
/// so has the `optional-chain` arm for `null` or `undefined`. When
/// the default value is itself a function, the arm gets the number of calls of
/// that function.
///
/// V8 also has no range for the test and the update of a loop. A branch there
/// gets its parent count from the code around the loop, not from the number of
/// iterations.
///
/// V8 has no range for the right side of a logical assignment (`||=`, `&&=`,
/// `??=`), so that arm gets 0. When a pragma removes the body of an `if`, the
/// count of that body is unknown, so an implicit `else` gets 0.
///
/// A count comes only from a block-coverage record. When the smallest
/// container is a function-only range (`isBlockCoverage: false`), the arm
/// gets 0.
///
/// `wrapper_length_utf16` is the UTF-16 code-unit base for producers that report
/// wrapper-shifted ranges. Pass 0 for source-relative inspector output.
///
/// `source` can start with a byte order mark that V8 did not get, as for an ES
/// module that Node.js loads. When the record of the script shows this, the
/// function corrects the offsets for the mark.
///
/// This function has no class member spans. Code in a static field or a
/// static block can get the count of the instance initializer. Use
/// [`apply_v8_coverage_with_class_members`] to prevent this.
pub fn apply_v8_coverage(
    file_coverage: &mut FileCoverage,
    source: &str,
    functions: &[V8FunctionCoverage],
    wrapper_length_utf16: u32,
    arm_body_byte_spans: &BTreeMap<String, Vec<(u32, u32)>>,
) {
    apply_v8_coverage_with_class_members(
        file_coverage,
        source,
        functions,
        wrapper_length_utf16,
        arm_body_byte_spans,
        &ClassMemberSpans::default(),
    );
}

/// As [`apply_v8_coverage`], with the class member code that V8 runs in the
/// class initializers.
///
/// Some V8 versions (for example the V8 in Node.js 22) give
/// `<instance_members_initializer>` and `<static_initializer>` the same outer
/// range, the class body. Other versions give each initializer the span from
/// its first member to its last member, and that span can include a computed
/// key. With `class_members`, code in a static member gets the count of
/// `<static_initializer>`, and code in an instance member gets the count of
/// `<instance_members_initializer>`. A computed key runs with the class
/// definition, so it gets the count of the code around the class.
pub fn apply_v8_coverage_with_class_members(
    file_coverage: &mut FileCoverage,
    source: &str,
    functions: &[V8FunctionCoverage],
    wrapper_length_utf16: u32,
    arm_body_byte_spans: &BTreeMap<String, Vec<(u32, u32)>>,
    class_members: &ClassMemberSpans,
) {
    let source_index = SourceIndex::new(source);
    let source_end = source_index.byte_to_utf16(u32::try_from(source.len()).unwrap_or(u32::MAX));
    let removed_length_utf16 = removed_bom_length(
        source,
        functions,
        wrapper_length_utf16,
        source_end.saturating_add(wrapper_length_utf16),
    );
    let to_v8_offset =
        |source_offset| v8_offset(source_offset, removed_length_utf16, wrapper_length_utf16);
    // The first range in every FunctionCoverage record is that function's outer
    // range, not a branch range. A nested function declaration can sit inside an
    // if arm, so only child ranges from block-coverage records are eligible for
    // tight arm matching.
    let mut arm_ranges: Vec<V8CoverageRange> = functions
        .iter()
        .filter(|function| function.is_block_coverage)
        .flat_map(|function| function.ranges.iter().skip(1).copied())
        .collect();
    arm_ranges.sort_by_key(|r| r.start_offset);
    let container_ranges: Vec<CoverageRangeWithMode> = functions
        .iter()
        .flat_map(|function| {
            let initializer = match function.function_name.as_str() {
                STATIC_INITIALIZER_NAME => Some(Initializer::Static),
                INSTANCE_INITIALIZER_NAME => Some(Initializer::Instance),
                _ => None,
            };
            function.ranges.iter().enumerate().map(move |(idx, range)| CoverageRangeWithMode {
                range: *range,
                is_block_coverage: function.is_block_coverage,
                is_function: idx == 0,
                initializer: initializer.filter(|_| idx == 0),
            })
        })
        .collect();
    let container_index = RangeIndex::new(container_ranges.iter().map(|entry| entry.range));
    let to_members = |spans: &[(u32, u32)], code| {
        spans
            .iter()
            .map(|(start, end)| MemberSpan {
                start: to_v8_offset(source_index.byte_to_utf16(*start)),
                end: to_v8_offset(source_index.byte_to_utf16(*end)),
                code,
            })
            .collect::<Vec<_>>()
    };
    let member_spans: Vec<MemberSpan> = [
        to_members(&class_members.static_members, MemberCode::Initializer(Initializer::Static)),
        to_members(&class_members.instance_members, MemberCode::Initializer(Initializer::Instance)),
        to_members(&class_members.computed_keys, MemberCode::Definition),
    ]
    .concat();
    let context = CoverageContext {
        source_index: &source_index,
        arm_ranges: &arm_ranges,
        container_ranges: &container_ranges,
        container_index: &container_index,
        member_spans: &member_spans,
        wrapper_length_utf16,
        removed_length_utf16,
        script_end: to_v8_offset(source_end),
    };

    let statements = apply_statement_counts(file_coverage, &context);
    apply_function_counts(file_coverage, &context);
    apply_branch_counts(file_coverage, arm_body_byte_spans, &statements, &context);
}

/// Fills in the statement counts and returns the statements with them.
fn apply_statement_counts(
    file_coverage: &mut FileCoverage,
    context: &CoverageContext<'_>,
) -> Vec<V8CoverageRange> {
    let mut statements = Vec::with_capacity(file_coverage.statement_map.len());
    for (id, loc) in &file_coverage.statement_map {
        let (start_offset, end_offset) = context.location_utf16_span(loc);
        let count = context
            .container_at_start(start_offset, end_offset)
            .map_or(0, |entry| entry.range.count);
        if let Some(slot) = file_coverage.s.get_mut(id) {
            *slot = count;
        }
        statements.push(V8CoverageRange { start_offset, end_offset, count });
    }
    statements
}

fn apply_function_counts(file_coverage: &mut FileCoverage, context: &CoverageContext<'_>) {
    for (id, fn_entry) in &file_coverage.fn_map {
        let count = context.count_for_function(&fn_entry.loc);
        if let Some(slot) = file_coverage.f.get_mut(id) {
            *slot = count;
        }
    }
}

/// How a branch type resolves an arm that has no V8 range of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MissingArmRule {
    /// The arm gets the count of the smallest range that contains it.
    Inherit,
    /// As `Inherit` for a `cond-expr` arm, with the arm [`Location`]. The body
    /// span also has the gap before the arm, and V8 can start the range in that
    /// gap: in `x ? 1:2`, the range starts at the `?`.
    InheritLocation,
    /// As `Inherit`, but the arm can be a function. The function then gives
    /// the count.
    InheritOrCalls,
    /// The arm has no source text. It gets the count of the branch parent
    /// minus the other arm.
    Remainder,
    /// No V8 range gives the arm a count.
    Zero,
}

impl MissingArmRule {
    /// `complete` is false when a pragma removed an arm of an `if`. The count
    /// of a removed arm is unknown, so the other arm cannot take the remainder.
    fn for_arm(
        branch_type: &str,
        arm_idx: usize,
        body_byte_span: Option<(u32, u32)>,
        complete: bool,
    ) -> Self {
        let empty_body = body_byte_span.is_some_and(|(start, end)| start >= end);
        match branch_type {
            // A synthetic `else` has no source text, so it cannot inherit.
            "if" if empty_body && complete => Self::Remainder,
            // The arm for a value that is `null` or `undefined`.
            "optional-chain" if arm_idx == 0 => Self::Remainder,
            // The `if` arm location is the whole statement, so only a body
            // span gives a range to inherit from.
            "if" if body_byte_span.is_some() && !empty_body => Self::Inherit,
            "default-arg" if !empty_body => Self::InheritOrCalls,
            "cond-expr" if !empty_body => Self::InheritLocation,
            "binary-expr" | "switch" if !empty_body => Self::Inherit,
            _ => Self::Zero,
        }
    }
}

fn apply_branch_counts(
    file_coverage: &mut FileCoverage,
    arm_body_byte_spans: &BTreeMap<String, Vec<(u32, u32)>>,
    statements: &[V8CoverageRange],
    context: &CoverageContext<'_>,
) {
    // Only the first operand of a logical expression looks up the statement
    // around it, and only when some statement never ran.
    let statement_index = LazyCell::new(|| {
        let some_never_ran = statements.iter().any(|statement| statement.count == 0);
        some_never_ran.then(|| RangeIndex::new(statements.iter().copied()))
    });
    for (id, branch_entry) in &file_coverage.branch_map {
        let Some(slot) = file_coverage.b.get_mut(id) else {
            continue;
        };
        let body_spans = arm_body_byte_spans.get(id);
        let body_span = |arm_idx: usize| body_spans.and_then(|spans| spans.get(arm_idx).copied());
        let complete = branch_entry.locations.len() == 2;
        let mode = |arm_idx: usize| match branch_entry.branch_type.as_str() {
            "if" => ArmMatch::IfArm,
            "binary-expr" => ArmMatch::Operand,
            "cond-expr" => ArmMatch::Window,
            "default-arg" => ArmMatch::NoRange,
            // The location of the first arm is the observed value.
            "optional-chain" if arm_idx == 0 => ArmMatch::NoRange,
            "optional-chain" => ArmMatch::LinkEnd,
            _ => ArmMatch::Near,
        };

        // First pass: each arm with its own V8 range, or with an enclosing
        // range to inherit from. A `Remainder` arm stays `None`.
        let mut counts: Vec<Option<u32>> = Vec::with_capacity(branch_entry.locations.len());
        let mut has_remainder_arm = false;
        for (arm_idx, loc) in branch_entry.locations.iter().enumerate() {
            let body = body_span(arm_idx);
            // The first operand of a logical expression runs each time the
            // expression does, so V8 has no range for it: a range there is one
            // of its parts, such as an optional chain.
            if arm_idx == 0 && branch_entry.branch_type == "binary-expr" {
                // A pragma can remove the first operand. This arm is then a later
                // operand, and its own range contains its start.
                let (start, end) = context.location_utf16_span(loc);
                let container =
                    context.container_at_start(start, end).filter(|entry| entry.is_block_coverage);
                // The expression does not run more often than a statement
                // around it that never ran. A range that starts in the
                // statement is an exception: it can be a function that runs
                // after a reset of the counters, when the statement does not.
                let ran = container.map(|entry| entry.range).filter(|range| {
                    range.count > 0
                        && !statement_index.as_ref().is_some_and(|index| {
                            // Not a statement that ends there, as in `if (a)b();c||d`.
                            index
                                .narrowest_containing(start, |id| statements[id].end_offset > start)
                                .is_some_and(|id| {
                                    statements[id].count == 0
                                        && range.start_offset < statements[id].start_offset
                                })
                        })
                });
                counts.push(Some(ran.map_or(0, |range| range.count)));
                continue;
            }
            let count = context.tight_arm_count(loc, body, mode(arm_idx)).or_else(|| {
                match MissingArmRule::for_arm(&branch_entry.branch_type, arm_idx, body, complete) {
                    MissingArmRule::Inherit => Some(context.inherited_arm_count(loc, body, true)),
                    MissingArmRule::InheritLocation => {
                        Some(context.inherited_arm_count(loc, None, true))
                    }
                    MissingArmRule::InheritOrCalls => {
                        Some(context.inherited_arm_count(loc, body, false))
                    }
                    MissingArmRule::Remainder => {
                        has_remainder_arm = true;
                        None
                    }
                    MissingArmRule::Zero => Some(0),
                }
            });
            counts.push(count);
        }

        // Second pass: a `Remainder` arm gets the parent count minus the other
        // arm, as each evaluation of the branch takes one arm.
        let remainder = if has_remainder_arm {
            // The parent is the range that is active when the branch starts.
            // After an early `return`, `break` or `continue`, V8 can split the
            // range around the branch, so the whole branch span can sit in a
            // larger range than its test does.
            let (start, end) = context.location_utf16_span(&branch_entry.loc);
            let known = counts.iter().flatten().fold(0u32, |sum, count| sum.saturating_add(*count));
            context
                .container_at_start(start, end)
                .filter(|entry| entry.is_block_coverage)
                .map_or(0, |parent| parent.range.count.saturating_sub(known))
        } else {
            0
        };
        slot.clear();
        slot.extend(counts.into_iter().map(|count| count.unwrap_or(remainder)));
    }
}
