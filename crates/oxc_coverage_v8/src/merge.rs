//! Merging V8 script coverage of the same script, with the semantics of
//! `@bcoe/v8-coverage` 1.0.2 `mergeScriptCovs`.
//!
//! Functions match by their root range; block coverage replaces function
//! coverage; matched functions merge as range trees whose counts add up, and
//! the result is normalized (sorted, adjacent equal ranges joined, ranges equal
//! to their parent folded in).

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use crate::{V8CoverageRange, V8FunctionCoverage};

/// Merges the function coverage of several runs of one script, in order.
///
/// Each element of `scripts` is the function list of one run, with its ranges
/// in V8 pre-order (parents before children, siblings by start). Unsorted
/// ranges are sorted into pre-order before merging.
///
/// Functions match by their root range:
///
/// - When both block coverage (`is_block_coverage: true`) and function-only
///   coverage (`is_block_coverage: false`) exist for the same root range, block
///   coverage replaces the function-only records and discards their counts.
/// - Matched functions take the `function_name` of the first winning record.
///   Their counts add up, and counts above `u32::MAX` saturate at `u32::MAX`.
///   The merged `is_block_coverage` flag is `!(ranges.len() == 1 && ranges[0].count == 0)`,
///   matching `@bcoe/v8-coverage` 1.0.2.
/// - A single script (`scripts.len() == 1`) returns each valid function
///   normalized while preserving its `is_block_coverage` flag and duplicate
///   root entries. An empty slice returns an empty `Vec`.
/// - The result is sorted by root range (start ascending, then end descending).
/// - A function without valid ranges (`start_offset <= end_offset`) has no root
///   range and is dropped. Invalid child ranges (zero-width, inverted, outside
///   the root, or overlapping an earlier sibling) are ignored.
///
/// Because functions match only by root range, two V8 records that share the
/// exact same span combine into one function. On Node.js 22,
/// `<static_initializer>` and `<instance_members_initializer>` can share the
/// class body span; convert each run separately before merging `FileCoverage`
/// when you need distinct counts for those initializers.
#[must_use]
pub fn merge_script_functions(scripts: &[&[V8FunctionCoverage]]) -> Vec<V8FunctionCoverage> {
    let mut functions: Vec<V8FunctionCoverage> = match scripts {
        [] => Vec::new(),
        [single] => {
            single.iter().filter_map(|function| normalize_function(function.clone())).collect()
        }
        _ => {
            let mut order: Vec<(u32, u32)> = Vec::new();
            let mut by_root: FxHashMap<(u32, u32), Vec<&V8FunctionCoverage>> = FxHashMap::default();
            for script in scripts {
                for function in *script {
                    let Some(root) = root_range(&function.ranges) else { continue };
                    let key = (root.start_offset, root.end_offset);
                    match by_root.get_mut(&key) {
                        None => {
                            order.push(key);
                            by_root.insert(key, vec![function]);
                        }
                        Some(list) if !list[0].is_block_coverage && function.is_block_coverage => {
                            *list = vec![function];
                        }
                        Some(list) if list[0].is_block_coverage && !function.is_block_coverage => {}
                        Some(list) => list.push(function),
                    }
                }
            }
            order.iter().filter_map(|key| merge_functions(&by_root[key])).collect()
        }
    };
    functions.sort_by_key(root_order);
    functions
}

fn compare_ranges(a: &V8CoverageRange, b: &V8CoverageRange) -> std::cmp::Ordering {
    a.start_offset.cmp(&b.start_offset).then(b.end_offset.cmp(&a.end_offset))
}

fn root_range(ranges: &[V8CoverageRange]) -> Option<V8CoverageRange> {
    ranges
        .iter()
        .copied()
        .filter(|range| range.start_offset <= range.end_offset)
        .min_by(compare_ranges)
}

fn sorted_ranges(ranges: &[V8CoverageRange]) -> Cow<'_, [V8CoverageRange]> {
    if ranges.windows(2).all(|pair| compare_ranges(&pair[0], &pair[1]).is_le()) {
        Cow::Borrowed(ranges)
    } else {
        let mut sorted = ranges.to_vec();
        sorted.sort_by(compare_ranges);
        Cow::Owned(sorted)
    }
}

fn root_order(function: &V8FunctionCoverage) -> Option<(u32, Reverse<u32>)> {
    function.ranges.first().map(|root| (root.start_offset, Reverse(root.end_offset)))
}

fn normalize_function(mut function: V8FunctionCoverage) -> Option<V8FunctionCoverage> {
    function.ranges.sort_by(compare_ranges);
    let mut arena = Arena::default();
    let root = arena.build_from_sorted_ranges(&function.ranges)?;
    arena.normalize(root);
    function.ranges = arena.to_ranges(root);
    Some(function)
}

fn merge_functions(functions: &[&V8FunctionCoverage]) -> Option<V8FunctionCoverage> {
    if let [single] = functions {
        return normalize_function((*single).clone());
    }
    let mut arena = Arena::default();
    let trees: Vec<usize> = functions
        .iter()
        .filter_map(|function| {
            let ranges = sorted_ranges(&function.ranges);
            arena.build_from_sorted_ranges(&ranges)
        })
        .collect();
    let root = arena.merge_trees(&trees)?;
    arena.normalize(root);
    let ranges = arena.to_ranges(root);
    let is_block_coverage = !(ranges.len() == 1 && ranges[0].count == 0);
    Some(V8FunctionCoverage {
        function_name: functions[0].function_name.clone(),
        ranges,
        is_block_coverage,
    })
}

#[derive(Debug, Clone)]
struct Tree {
    start: u32,
    end: u32,
    delta: i64,
    children: Vec<usize>,
}

enum NormalizeStep {
    Enter(usize),
    Finish(usize),
}

#[derive(Default)]
struct Arena {
    trees: Vec<Tree>,
}

impl Arena {
    fn add(&mut self, start: u32, end: u32, delta: i64, children: Vec<usize>) -> usize {
        self.trees.push(Tree { start, end, delta, children });
        self.trees.len() - 1
    }

    /// `RangeTree.fromSortedRanges`.
    ///
    /// Keeps a root with `start <= end`. Drops child ranges that are empty,
    /// inverted, outside the root, or cross an earlier sibling so every tree
    /// node has strictly nested, non-overlapping positive-width children.
    fn build_from_sorted_ranges(&mut self, ranges: &[V8CoverageRange]) -> Option<usize> {
        let mut root: Option<(usize, u32, u32)> = None;
        let mut stack: Vec<(usize, i64)> = Vec::new();
        for range in ranges {
            if range.start_offset > range.end_offset {
                continue;
            }
            let count = i64::from(range.count);
            let Some((_, root_start, root_end)) = root else {
                let node = self.add(range.start_offset, range.end_offset, count, Vec::new());
                root = Some((node, range.start_offset, range.end_offset));
                stack.push((node, count));
                continue;
            };
            if range.start_offset >= range.end_offset
                || range.start_offset < root_start
                || range.end_offset > root_end
            {
                continue;
            }
            while stack.len() > 1 {
                let (top, _) = *stack.last().expect("stack holds the open ranges");
                if range.end_offset <= self.trees[top].end {
                    break;
                }
                stack.pop();
            }
            let (parent, parent_count) = *stack.last().expect("stack holds the root range");
            if let Some(&prev_child) = self.trees[parent].children.last()
                && self.trees[prev_child].end > range.start_offset
            {
                continue;
            }
            let node =
                self.add(range.start_offset, range.end_offset, count - parent_count, Vec::new());
            self.trees[parent].children.push(node);
            stack.push((node, count));
        }
        root.map(|(node, _, _)| node)
    }

    /// `RangeTree.prototype.normalize` (iterative post-order traversal).
    fn normalize(&mut self, root: usize) {
        let mut stack = vec![NormalizeStep::Enter(root)];
        while let Some(step) = stack.pop() {
            match step {
                NormalizeStep::Enter(id) => {
                    let children = std::mem::take(&mut self.trees[id].children);
                    let mut heads: Vec<usize> = Vec::new();
                    let mut head: Option<usize> = None;
                    let mut tail: Vec<usize> = Vec::new();
                    let mut current_end = 0u32;
                    for child in children {
                        match head {
                            None => head = Some(child),
                            Some(h)
                                if self.trees[child].delta == self.trees[h].delta
                                    && self.trees[child].start == current_end =>
                            {
                                tail.push(child);
                            }
                            Some(h) => {
                                self.merge_chain(h, &mut tail);
                                heads.push(h);
                                head = Some(child);
                            }
                        }
                        current_end = self.trees[child].end;
                    }
                    if let Some(h) = head {
                        self.merge_chain(h, &mut tail);
                        heads.push(h);
                    }
                    self.trees[id].children = heads;
                    stack.push(NormalizeStep::Finish(id));
                    for &h in self.trees[id].children.iter().rev() {
                        stack.push(NormalizeStep::Enter(h));
                    }
                }
                NormalizeStep::Finish(id) => {
                    if let [only] = self.trees[id].children[..] {
                        let (start, end) = (self.trees[id].start, self.trees[id].end);
                        if self.trees[only].start == start && self.trees[only].end == end {
                            self.trees[id].delta += self.trees[only].delta;
                            self.trees[id].children =
                                std::mem::take(&mut self.trees[only].children);
                        }
                    }
                }
            }
        }
    }

    fn merge_chain(&mut self, head: usize, tail: &mut Vec<usize>) {
        if let Some(&last) = tail.last() {
            self.trees[head].end = self.trees[last].end;
            for tail_tree in tail.drain(..) {
                let shift = self.trees[tail_tree].delta - self.trees[head].delta;
                let sub_children = std::mem::take(&mut self.trees[tail_tree].children);
                for sub_child in sub_children {
                    self.trees[sub_child].delta += shift;
                    self.trees[head].children.push(sub_child);
                }
            }
        }
    }

    /// `RangeTree.prototype.split`: keeps `[start, value)` in `root` and
    /// returns `[value, end)`.
    fn split(&mut self, root: usize, value: u32) -> usize {
        let mut path: Vec<(usize, usize)> = Vec::new();
        let mut current = root;
        loop {
            let children = &self.trees[current].children;
            let mut left_len = children.len();
            let mut descend = None;
            for (index, &child) in children.iter().enumerate() {
                let child_tree = &self.trees[child];
                if child_tree.start < value && value < child_tree.end {
                    left_len = index + 1;
                    descend = Some(child);
                    break;
                }
                if child_tree.start >= value {
                    left_len = index;
                    break;
                }
            }
            path.push((current, left_len));
            match descend {
                Some(child) => current = child,
                None => break,
            }
        }
        let mut mid: Option<usize> = None;
        while let Some((id, left_len)) = path.pop() {
            let tail_len = self.trees[id].children.len() - left_len;
            let mut right = Vec::with_capacity(tail_len + usize::from(mid.is_some()));
            if let Some(mid_node) = mid {
                right.push(mid_node);
            }
            right.extend(self.trees[id].children.drain(left_len..));
            let (end, delta) = (self.trees[id].end, self.trees[id].delta);
            let right_node = self.add(value, end, delta, right);
            self.trees[id].end = value;
            mid = Some(right_node);
        }
        mid.expect("path contains at least root")
    }

    fn to_ranges(&self, root: usize) -> Vec<V8CoverageRange> {
        let mut ranges = Vec::new();
        let mut stack = vec![(root, 0i64)];
        while let Some((id, parent_count)) = stack.pop() {
            let tree = &self.trees[id];
            let count = parent_count + tree.delta;
            let clamped = u32::try_from(count.clamp(0, i64::from(u32::MAX))).unwrap_or(0);
            ranges.push(V8CoverageRange {
                start_offset: tree.start,
                end_offset: tree.end,
                count: clamped,
            });
            for &child in tree.children.iter().rev() {
                stack.push((child, count));
            }
        }
        ranges
    }

    fn alloc_merged_node(&mut self, trees: &[usize]) -> usize {
        let first = trees[0];
        let delta = trees.iter().map(|&tree| self.trees[tree].delta).sum();
        let (start, end) = (self.trees[first].start, self.trees[first].end);
        self.add(start, end, delta, Vec::new())
    }

    /// `mergeRangeTrees` (iterative top-down merge).
    fn merge_trees(&mut self, trees: &[usize]) -> Option<usize> {
        match trees {
            [] => None,
            [single] => Some(*single),
            _ => {
                let root = self.alloc_merged_node(trees);
                let mut work: Vec<(usize, Vec<usize>)> = vec![(root, trees.to_vec())];
                while let Some((target, parents)) = work.pop() {
                    let children = self.merge_children(&parents, &mut work);
                    self.trees[target].children = children;
                }
                Some(root)
            }
        }
    }

    /// `mergeRangeTreeChildren`.
    fn merge_children(
        &mut self,
        parents: &[usize],
        work: &mut Vec<(usize, Vec<usize>)>,
    ) -> Vec<usize> {
        let mut result = Vec::new();
        let mut queue = StartQueue::new(self, parents);
        let mut nested = Nested::default();
        let mut open: Option<(u32, u32)> = None;
        while let Some((offset, events)) = queue.next() {
            if let Some((start, end)) = open
                && end <= offset
            {
                result.push(self.next_child(start, end, &mut nested, work));
                open = None;
            }
            match open {
                None => {
                    let mut open_end = offset;
                    for (parent, tree) in events {
                        open_end = open_end.max(self.trees[tree].end);
                        nested.insert(parent, tree);
                    }
                    queue.pending_offset = open_end;
                    open = Some((offset, open_end));
                }
                Some((_, end)) => {
                    for (parent, tree) in events {
                        if self.trees[tree].end > end {
                            let right = self.split(tree, end);
                            queue.pending.get_or_insert_with(Vec::new).push((parent, right));
                        }
                        nested.insert(parent, tree);
                    }
                }
            }
        }
        if let Some((start, end)) = open {
            result.push(self.next_child(start, end, &mut nested, work));
        }
        result
    }

    fn next_child(
        &mut self,
        start: u32,
        end: u32,
        nested: &mut Nested,
        work: &mut Vec<(usize, Vec<usize>)>,
    ) -> usize {
        let groups = std::mem::take(&mut nested.groups);
        nested.order.clear();
        let mut matching = Vec::with_capacity(groups.len());
        for trees in groups {
            if let [only] = trees[..]
                && self.trees[only].start == start
                && self.trees[only].end == end
            {
                matching.push(only);
            } else {
                matching.push(self.add(start, end, 0, trees));
            }
        }
        match matching.as_slice() {
            [] => unreachable!("an open range has trees"),
            [single] => *single,
            _ => {
                let id = self.alloc_merged_node(&matching);
                work.push((id, matching));
                id
            }
        }
    }
}

/// `parentToNested`: trees per parent index, in first-insertion order.
#[derive(Default)]
struct Nested {
    order: FxHashMap<usize, usize>,
    groups: Vec<Vec<usize>>,
}

impl Nested {
    fn insert(&mut self, parent: usize, tree: usize) {
        let slot = *self.order.entry(parent).or_insert_with(|| {
            self.groups.push(Vec::new());
            self.groups.len() - 1
        });
        self.groups[slot].push(tree);
    }
}

/// `StartEventQueue`.
struct StartQueue {
    queue: Vec<(u32, Vec<(usize, usize)>)>,
    next_index: usize,
    pending_offset: u32,
    pending: Option<Vec<(usize, usize)>>,
}

impl StartQueue {
    fn new(arena: &Arena, parents: &[usize]) -> Self {
        let mut by_start: BTreeMap<u32, Vec<(usize, usize)>> = BTreeMap::new();
        for (parent_index, &parent) in parents.iter().enumerate() {
            for &child in &arena.trees[parent].children {
                by_start.entry(arena.trees[child].start).or_default().push((parent_index, child));
            }
        }
        let queue = by_start.into_iter().collect();
        Self { queue, next_index: 0, pending_offset: 0, pending: None }
    }

    fn next(&mut self) -> Option<(u32, Vec<(usize, usize)>)> {
        let Some(pending) = self.pending.take() else {
            let event = self
                .queue
                .get_mut(self.next_index)
                .map(|(offset, trees)| (*offset, std::mem::take(trees)));
            self.next_index += 1;
            return event;
        };
        let Some((offset, _)) = self.queue.get(self.next_index) else {
            return Some((self.pending_offset, pending));
        };
        let offset = *offset;
        if self.pending_offset < offset {
            return Some((self.pending_offset, pending));
        }
        let (_, trees) = &mut self.queue[self.next_index];
        let mut trees = std::mem::take(trees);
        if self.pending_offset == offset {
            trees.extend(pending);
        } else {
            self.pending = Some(pending);
        }
        self.next_index += 1;
        Some((offset, trees))
    }
}
