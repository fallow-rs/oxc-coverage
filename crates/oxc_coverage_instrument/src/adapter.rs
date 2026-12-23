//! The bridge between the transform kernel and the Istanbul data model: the
//! host hooks this crate gives to the kernel, and the conversion of the
//! kernel records to a `FileCoverage`.

use std::collections::BTreeMap;

use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody};
use oxc_coverage_source_maps::PositionRemapper;
use oxc_coverage_transform::{
    Admission, BranchKind, CoverageMetadata, CoverageState, FunctionRecord, TransformHooks,
};
use oxc_coverage_types::{BranchEntry, FileCoverage, FnEntry, Location, Position};
use oxc_span::Span;
use oxc_traverse::TraverseCtx;

use crate::coverage_builder::{build_file_coverage, keyed_by_id};
use crate::source_text::LineIndex;
use crate::wall_time::WallTimePass;

/// The hooks of this crate. One type serves every entry point, so the
/// transform is compiled once. Each part is absent unless its option is set.
pub struct SatelliteHooks<'a, 's> {
    /// Present when the input source map is composed during instrumentation.
    pub eager: Option<EagerGate<'s>>,
    /// The wall-time wrapper state. Zero-sized without the `wall-time`
    /// feature.
    pub wall_time: WallTimePass<'a>,
}

impl<'a> TransformHooks<'a> for SatelliteHooks<'a, '_> {
    #[inline]
    fn statement(&mut self, span: Span, next_id: usize) -> Admission {
        match &mut self.eager {
            Some(eager) => eager.statement(span, next_id),
            None => Admission::New,
        }
    }

    #[inline]
    fn function(
        &mut self,
        candidate: &FunctionRecord,
        next_id: usize,
        registered: &[FunctionRecord],
    ) -> Admission {
        match &mut self.eager {
            Some(eager) => eager.function(candidate, next_id, registered),
            None => Admission::New,
        }
    }

    #[inline]
    fn gates_branches(&self) -> bool {
        self.eager.is_some()
    }

    #[inline]
    fn admits_branch_span(&self, span: Span) -> bool {
        self.eager.as_ref().is_none_or(|eager| eager.maps(span))
    }

    #[inline]
    fn branch_alias(&mut self, arms: &[Option<Span>], next_id: usize) -> Option<usize> {
        self.eager.as_mut()?.branch_alias(arms, next_id)
    }

    #[inline]
    fn enter_function_body(&mut self, function_id: Option<usize>) {
        self.wall_time.enter_function_body(function_id);
    }

    #[inline]
    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.wall_time.exit_function_body(body, ctx);
    }

    #[inline]
    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.wall_time.exit_arrow_function_expression(arrow, ctx);
    }
}

/// Identity of a coverage point after eager-compose resolution: the resolved
/// source index plus the remapped original endpoints. Two generated spans with
/// the same key fold into one entry when the canonicalizing remap merges by
/// location, so the eager gate hands them one shared counter id up front.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct EagerMergeKey {
    source: u32,
    location: (u32, u32, u32, u32),
}

/// Fold key for a branch after eager-compose resolution: the resolved source
/// plus the remapped surviving-arm location vector. Mirrors `merge_branches`,
/// which keys a fold on the arm `locations` vector alone: the umbrella `loc`
/// and the branch type are excluded so two branches that widen to one
/// original arm vector share a counter even when their umbrella or type
/// differ, exactly as the canonicalizing merge folds them.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct BranchKey {
    source: u32,
    arms: Vec<(u32, u32, u32, u32)>,
}

const fn location_parts(loc: &Location) -> (u32, u32, u32, u32) {
    (loc.start.line, loc.start.column, loc.end.line, loc.end.column)
}

/// Istanbul's location of an arm that has no source location.
const fn empty_location() -> Location {
    Location { start: Position { line: 0, column: 0 }, end: Position { line: 0, column: 0 } }
}

/// The eager-compose gate. It decides for each coverage point whether the
/// point survives the remap through the input source map, and which earlier
/// point it folds onto. The decisions are those of the deferred remap with
/// `drop_unmapped`, so both paths give the same coverage map.
pub struct EagerGate<'s> {
    remapper: &'s PositionRemapper,
    lines: &'s LineIndex,
    statement_ids: BTreeMap<EagerMergeKey, usize>,
    function_ids: BTreeMap<EagerMergeKey, usize>,
    branch_ids: BTreeMap<BranchKey, usize>,
    /// Set when two functions with different identities fold onto one
    /// declaration. The deferred merge then drops the whole
    /// `x_fallow_functionMap` overlay, and so does the caller of this gate.
    #[cfg(feature = "function-identity")]
    pub function_overlay_conflict: bool,
}

impl<'s> EagerGate<'s> {
    pub const fn new(remapper: &'s PositionRemapper, lines: &'s LineIndex) -> Self {
        Self {
            remapper,
            lines,
            statement_ids: BTreeMap::new(),
            function_ids: BTreeMap::new(),
            branch_ids: BTreeMap::new(),
            #[cfg(feature = "function-identity")]
            function_overlay_conflict: false,
        }
    }

    /// Whether `span` survives `getMapping` resolution through the input
    /// source map, which is the decision the deferred `drop_unmapped` prune
    /// makes. Resolution is per span through `getMapping`, not per endpoint
    /// through a greatest-lower-bound lookup, so the two paths agree by
    /// construction.
    fn maps(&self, span: Span) -> bool {
        self.remapper.location_maps(&self.lines.location(span))
    }

    fn merge_key(&self, loc: &Location) -> Option<EagerMergeKey> {
        self.remapper
            .remap_location(loc)
            .map(|(source, mapped)| EagerMergeKey { source, location: location_parts(&mapped) })
    }

    /// A statement whose location fails to remap gets no counter, as in the
    /// statement prune of the deferred path. A statement whose remapped
    /// location collides with an earlier one takes the id of that statement,
    /// so the shared counter sums the hits the deferred merge would add.
    fn statement(&mut self, span: Span, next_id: usize) -> Admission {
        let loc = self.lines.location(span);
        if !self.remapper.location_maps(&loc) {
            return Admission::Skip;
        }
        let Some(key) = self.merge_key(&loc) else { return Admission::New };
        if let Some(&id) = self.statement_ids.get(&key) {
            return Admission::Existing(id);
        }
        self.statement_ids.insert(key, next_id);
        Admission::New
    }

    /// A function with a `decl` or `loc` that fails to remap gets no counter,
    /// as in the function prune of the deferred path. A function whose
    /// remapped `decl` collides with an earlier one takes the id of that
    /// function, as in the decl-keyed fold of `merge_file_coverage`.
    fn function(
        &mut self,
        candidate: &FunctionRecord,
        next_id: usize,
        registered: &[FunctionRecord],
    ) -> Admission {
        let decl = self.lines.location(candidate.decl);
        if !self.remapper.location_maps(&decl) || !self.maps(candidate.body) {
            return Admission::Skip;
        }
        let Some(key) = self.merge_key(&decl) else { return Admission::New };
        if let Some(&id) = self.function_ids.get(&key) {
            self.record_function_fold(registered.get(id), candidate);
            return Admission::Existing(id);
        }
        self.function_ids.insert(key, next_id);
        Admission::New
    }

    /// Record a fold of `candidate` onto `existing` when their identities
    /// differ.
    ///
    /// The deferred merge drops the whole `x_fallow_functionMap` overlay when
    /// two functions fold onto one decl with differing identities
    /// (`merge_functions` via `function_identities_equal`). Two spans are
    /// equal exactly when their locations are, so the comparison reads the
    /// same fields as the deferred one.
    #[cfg(feature = "function-identity")]
    fn record_function_fold(
        &mut self,
        existing: Option<&FunctionRecord>,
        candidate: &FunctionRecord,
    ) {
        if let Some(existing) = existing
            && (existing.name != candidate.name
                || existing.decl != candidate.decl
                || existing.body != candidate.body)
        {
            self.function_overlay_conflict = true;
        }
    }

    /// A build without the `function-identity` feature has no overlay to
    /// drop.
    #[cfg(not(feature = "function-identity"))]
    #[inline]
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "keeps the signature of its counterpart"
    )]
    const fn record_function_fold(
        &mut self,
        _existing: Option<&FunctionRecord>,
        _candidate: &FunctionRecord,
    ) {
    }

    /// The id of an earlier branch whose remapped arm vector equals the one
    /// of `arms`, so both branches count on the slots `merge_branches` would
    /// sum. A fold needs every arm to remap to one shared source, which is
    /// the single-source arm vector `merge_branches` folds on. Without that,
    /// the branch keeps its own id, which never folds more than the deferred
    /// path does.
    fn branch_alias(&mut self, arms: &[Option<Span>], next_id: usize) -> Option<usize> {
        let mut source = None;
        let mut key_arms = Vec::with_capacity(arms.len());
        for arm in arms {
            // An implicit `else` without a location matches only another one.
            let Some(span) = *arm else {
                key_arms.push(location_parts(&empty_location()));
                continue;
            };
            let (arm_source, mapped) = self.remapper.remap_location(&self.lines.location(span))?;
            if *source.get_or_insert(arm_source) != arm_source {
                return None;
            }
            key_arms.push(location_parts(&mapped));
        }
        let key = BranchKey { source: source?, arms: key_arms };
        if let Some(&id) = self.branch_ids.get(&key) {
            return Some(id);
        }
        self.branch_ids.insert(key, next_id);
        None
    }
}

const fn branch_type(kind: BranchKind) -> &'static str {
    match kind {
        BranchKind::If => "if",
        BranchKind::Switch => "switch",
        BranchKind::Conditional => "cond-expr",
        BranchKind::Logical => "binary-expr",
        BranchKind::DefaultArgument => "default-arg",
        BranchKind::OptionalChain => "optional-chain",
    }
}

/// Convert the kernel records to the Istanbul coverage map of `path`.
pub fn file_coverage(path: &str, metadata: CoverageMetadata, lines: &LineIndex) -> FileCoverage {
    let CoverageMetadata { statements, mut functions, branches, logical_branch_ids, .. } = metadata;
    let statement_map = keyed_by_id(statements.len(), |id| Some(lines.location(statements[id])));
    let fn_map = keyed_by_id(functions.len(), |id| {
        let function = &mut functions[id];
        let loc = lines.location(function.body);
        Some(FnEntry {
            name: std::mem::take(&mut function.name),
            // istanbul-lib-instrument takes the deprecated `line` from the
            // body, not the declaration, so a multi-line parameter list moves
            // it down.
            line: loc.start.line,
            decl: lines.location(function.decl),
            loc,
        })
    });
    let branch_map = keyed_by_id(branches.len(), |id| {
        let branch = &branches[id];
        // A branch has no arm when pragmas suppress every arm.
        if branch.arms.is_empty() {
            return None;
        }
        let loc = lines.location(branch.span);
        Some(BranchEntry {
            line: loc.start.line,
            loc,
            branch_type: branch_type(branch.kind).to_string(),
            locations: branch
                .arms
                .iter()
                .map(|arm| arm.map_or_else(empty_location, |span| lines.location(span)))
                .collect(),
        })
    });
    build_file_coverage(path.to_string(), statement_map, fn_map, branch_map, &logical_branch_ids)
}
