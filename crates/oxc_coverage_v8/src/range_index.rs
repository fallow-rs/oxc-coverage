use crate::V8CoverageRange;

/// Finds the first range, in the given order, that contains a position and
/// passes a test.
///
/// A script can have thousands of ranges, and each statement, function and
/// branch arm needs a lookup. This is a segment tree over the range offsets. Each
/// range is in the lists of the few nodes that together cover it, and a lookup
/// reads the lists on the path from one leaf to the root.
pub struct RangeIndex {
    /// The start and end offsets of all ranges, sorted, without duplicates.
    boundaries: Vec<u32>,
    /// Two leaves per boundary: the offset itself, and the gap after it.
    leaves: usize,
    /// The list of node `n` is `ranks[list_starts[n]..list_starts[n + 1]]`.
    list_starts: Vec<usize>,
    /// Positions in the given order. Each list is in ascending order.
    ranks: Vec<usize>,
}

impl RangeIndex {
    pub fn new(ranges: &[V8CoverageRange]) -> Self {
        let mut boundaries: Vec<u32> =
            ranges.iter().flat_map(|range| [range.start_offset, range.end_offset]).collect();
        boundaries.sort_unstable();
        boundaries.dedup();
        let leaves = boundaries.len() * 2;

        let nodes_of = |range: &V8CoverageRange| {
            let leaf = |offset| leaves + 2 * boundaries.partition_point(|&other| other < offset);
            CoveringNodes { first: leaf(range.start_offset), end: leaf(range.end_offset) + 1 }
        };
        let mut list_starts = vec![0; leaves * 2 + 1];
        for node in ranges.iter().flat_map(nodes_of) {
            list_starts[node + 1] += 1;
        }
        for node in 1..list_starts.len() {
            list_starts[node] += list_starts[node - 1];
        }
        let mut next = list_starts.clone();
        let mut ranks = vec![0; list_starts.last().copied().unwrap_or(0)];
        for (rank, range) in ranges.iter().enumerate() {
            for node in nodes_of(range) {
                ranks[next[node]] = rank;
                next[node] += 1;
            }
        }
        Self { boundaries, leaves, list_starts, ranks }
    }

    /// The position of the first range that contains `offset` and passes
    /// `test`. The end of a range counts as a part of it here.
    pub fn first_containing(&self, offset: u32, test: impl Fn(usize) -> bool) -> Option<usize> {
        let leaf = match self.boundaries.binary_search(&offset) {
            Ok(boundary) => 2 * boundary,
            Err(next) if next == 0 || next == self.boundaries.len() => return None,
            Err(next) => 2 * next - 1,
        };
        let mut best: Option<usize> = None;
        let mut node = self.leaves + leaf;
        while node > 0 {
            let list = &self.ranks[self.list_starts[node]..self.list_starts[node + 1]];
            best = list
                .iter()
                .copied()
                .take_while(|&rank| best.is_none_or(|best| rank < best))
                .find(|&rank| test(rank))
                .or(best);
            node /= 2;
        }
        best
    }
}

/// The nodes that together cover the leaves from `first` to before `end`.
struct CoveringNodes {
    first: usize,
    end: usize,
}

impl Iterator for CoveringNodes {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        while self.first < self.end {
            if self.first % 2 == 1 {
                self.first += 1;
                return Some(self.first - 1);
            }
            if self.end % 2 == 1 {
                self.end -= 1;
                return Some(self.end);
            }
            self.first /= 2;
            self.end /= 2;
        }
        None
    }
}
