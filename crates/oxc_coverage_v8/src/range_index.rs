use crate::V8CoverageRange;

/// Finds the narrowest range that contains an offset and passes a test.
///
/// A script can have thousands of ranges, and each statement, function and
/// branch arm needs a lookup. The ranges are in order of their start, so a
/// lookup begins at the last range that starts at or before the offset, and
/// goes back from there.
pub struct RangeIndex {
    ranges: Vec<IndexedRange>,
}

struct IndexedRange {
    range: V8CoverageRange,
    /// The position in the list that the index was made from.
    position: usize,
    /// The number of ranges up to and including the last earlier range that
    /// ends after this one. The ranges between them end too early for each
    /// offset that this range ends too early for.
    skip_to: usize,
}

impl RangeIndex {
    pub fn new(ranges: impl Iterator<Item = V8CoverageRange>) -> Self {
        let mut ranges: Vec<IndexedRange> = ranges
            .enumerate()
            .map(|(position, range)| IndexedRange { range, position, skip_to: 0 })
            .collect();
        ranges.sort_by_key(|entry| entry.range.start_offset);
        for current in 0..ranges.len() {
            let mut earlier = current;
            while earlier > 0
                && ranges[earlier - 1].range.end_offset <= ranges[current].range.end_offset
            {
                earlier = ranges[earlier - 1].skip_to;
            }
            ranges[current].skip_to = earlier;
        }
        Self { ranges }
    }

    /// The position of the narrowest range that contains `offset` and passes
    /// `test`. The end of a range counts as a part of it here. Of two ranges
    /// with the same width, the first one in the original list wins.
    pub fn narrowest_containing(&self, offset: u32, test: impl Fn(usize) -> bool) -> Option<usize> {
        let mut best: Option<(u32, usize)> = None;
        let mut remaining = self.ranges.partition_point(|entry| entry.range.start_offset <= offset);
        while remaining > 0 {
            let IndexedRange { range, position, skip_to } = &self.ranges[remaining - 1];
            // Each range from here on contains `offset` only when it is at
            // least this wide.
            if best.is_some_and(|(width, _)| offset - range.start_offset > width) {
                break;
            }
            if range.end_offset < offset {
                remaining = *skip_to;
                continue;
            }
            let candidate = (range.end_offset - range.start_offset, *position);
            if best.is_none_or(|best| candidate < best) && test(*position) {
                best = Some(candidate);
            }
            remaining -= 1;
        }
        best.map(|(_, position)| position)
    }
}
