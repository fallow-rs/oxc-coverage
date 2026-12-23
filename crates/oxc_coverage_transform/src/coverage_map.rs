//! Registration of statement, function and branch records, and the host
//! admission decisions that apply to each.

use oxc_span::Span;

use super::CoverageTransform;
use super::hooks::{Admission, TransformHooks};
use super::metadata::{BranchKind, BranchRecord, FunctionRecord};
use super::pragma::PragmaMap;

/// One branch arm collected before the branch id is chosen. A missing
/// `location_span` is an arm with no source location. `body_span` is the code
/// the arm runs and can differ from the reported location.
pub struct PendingArm {
    pub(super) location_span: Option<Span>,
    pub(super) body_span: Span,
}

impl PendingArm {
    /// Arm whose reported location and body span coincide, the common case.
    pub(super) const fn new(span: Span) -> Self {
        Self { location_span: Some(span), body_span: span }
    }

    /// Arm whose reported location and body span differ (if-arm 0 and the
    /// else-arm).
    pub(super) const fn with_body(location_span: Span, body_span: Span) -> Self {
        Self { location_span: Some(location_span), body_span }
    }

    /// Synthetic arm with no reported location.
    pub(super) const fn empty_with_body(body_span: Span) -> Self {
        Self { location_span: None, body_span }
    }
}

/// A branch whose arms are collected but whose id is not yet assigned.
pub struct PendingBranch {
    pub(super) kind: BranchKind,
    pub(super) umbrella_span: Span,
    /// `false` for a logical expression, an optional-chain link and a logical
    /// assignment, whose arm vector must match the wrapped leaves or the fixed
    /// helper indices one for one, so the host never drops one arm alone.
    /// `true` elsewhere.
    pub(super) gate_arms: bool,
    pub(super) arms: Vec<PendingArm>,
}

/// The branch id and the surviving slot of each input arm, returned by
/// [`CoverageTransform::register_branch`].
pub struct BranchRegistration {
    pub(super) branch_id: usize,
    /// `path_indices[k]` is the slot for input arm `k`, or `None` when the
    /// host dropped the arm. Contiguous over surviving arms. For a shared id,
    /// the slots index the arms of the earlier record, which the host
    /// guarantees to coincide one for one.
    path_indices: Vec<Option<usize>>,
}

impl BranchRegistration {
    /// Slot for input arm `k`, if it survived.
    pub(super) fn slot(&self, arm: usize) -> Option<usize> {
        self.path_indices[arm]
    }
}

impl<'a, H: TransformHooks<'a>> CoverageTransform<'a, H> {
    /// Register a function record and return the id of its counter. `None`
    /// when the host skips the function: no record is pushed and the caller
    /// must emit no counter.
    pub(super) fn add_function(&mut self, name: String, decl: Span, body: Span) -> Option<usize> {
        self.function_count = self.function_count.saturating_add(1);
        let record = FunctionRecord { name, decl, body };
        let next_id = self.metadata.functions.len();
        match self.hooks.function(&record, next_id, &self.metadata.functions) {
            Admission::New => {
                self.metadata.functions.push(record);
                Some(next_id)
            }
            Admission::Existing(id) => Some(id),
            Admission::Skip => None,
        }
    }

    /// Register a statement span and return the id of its counter. `None`
    /// when the host skips the statement, or when the statement starts in an
    /// ignored range: no span is pushed and the caller must emit no counter.
    ///
    /// The statement of a declarator, a class field or a concise arrow body is
    /// the value. The node that has the value can start before the range.
    pub(super) fn add_statement(&mut self, span: Span, pragmas: &PragmaMap) -> Option<usize> {
        if pragmas.in_ignored_range(span.start) {
            return None;
        }
        let next_id = self.metadata.statements.len();
        match self.hooks.statement(span, next_id) {
            Admission::New => {
                self.metadata.statements.push(span);
                Some(next_id)
            }
            Admission::Existing(id) => Some(id),
            Admission::Skip => None,
        }
    }

    /// Register a branch whose arms are already collected, and return its id
    /// and the surviving slot of each input arm.
    ///
    /// Without host gating this always pushes one record with every arm,
    /// including the empty record of a `switch` with every case ignored, which
    /// keeps the ids of later branches stable.
    ///
    /// `None` when the branch gets no counter at all. That happens only when
    /// the host gates branches: no arm with a span is admitted, or neither the whole
    /// branch span nor any arm is admitted. When the whole span is rejected
    /// but an arm is admitted, the record takes the span of the first
    /// admitted arm.
    pub(super) fn register_branch(&mut self, pending: PendingBranch) -> Option<BranchRegistration> {
        let PendingBranch { kind, umbrella_span, gate_arms, arms } = pending;
        let mut path_indices = Vec::with_capacity(arms.len());
        let mut surviving = Vec::with_capacity(arms.len());
        let mut bodies = Vec::new();
        for arm in &arms {
            // An arm with no span is the implicit `else` of an `if`. When the
            // host gates branches, it stays only after an admitted arm.
            let survives = match arm.location_span {
                Some(span) => self.hooks.admits_branch_span(span),
                None => !self.hooks.gates_branches() || !surviving.is_empty(),
            };
            if gate_arms && !survives {
                path_indices.push(None);
                continue;
            }
            path_indices.push(Some(surviving.len()));
            surviving.push(arm.location_span);
            if self.options.record_arm_bodies {
                bodies.push(arm.body_span);
            }
        }
        // An arm with no span is an implicit `else`. The host has no span to
        // admit for it, so it cannot keep the branch alone.
        if self.hooks.gates_branches() && surviving.iter().all(Option::is_none) {
            return None;
        }
        let span = if self.hooks.admits_branch_span(umbrella_span) {
            umbrella_span
        } else {
            surviving.iter().flatten().copied().find(|arm| self.hooks.admits_branch_span(*arm))?
        };
        let next_id = self.metadata.branches.len();
        if let Some(branch_id) = self.hooks.branch_alias(&surviving, next_id) {
            return Some(BranchRegistration { branch_id, path_indices });
        }
        self.metadata.branches.push(BranchRecord { kind, span, arms: surviving });
        if self.options.record_arm_bodies {
            self.metadata.branch_arm_bodies.push(bodies);
        }
        Some(BranchRegistration { branch_id: next_id, path_indices })
    }
}

/// True for nodes whose byte span is `(0, 0)`: nodes synthesized during the
/// transform that have no anchor in the original source, such as the
/// `typeof X === "function" ? X : Object` guards the legacy decorator
/// metadata pass inserts. Registering a branch for one would inflate the
/// branch denominator with a location that maps back to L1:C0 and that the
/// user cannot act on.
pub fn is_synthetic_span(span: Span) -> bool {
    span.start == 0 && span.end == 0
}
