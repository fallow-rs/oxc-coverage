//! Host hooks into the coverage traverse.
//!
//! The transform is generic over [`TransformHooks`], so a host that needs no
//! hook passes `()` and the compiler removes every call. A host uses the
//! hooks for policy that does not belong in the transform: which counters to
//! keep, and what else to do with a function body while the traverse is there.

use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody};
use oxc_span::Span;
use oxc_traverse::TraverseCtx;

use super::{CoverageState, FunctionRecord};

/// What the host decides for one counter the transform is about to register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Register a new record and emit a counter with the next id.
    New,
    /// Register no record. Emit a counter that shares the id of an earlier
    /// record.
    Existing(usize),
    /// Register no record and emit no counter.
    Skip,
}

/// Host policy the transform consults during the traverse.
///
/// Every method has a default that changes nothing. `()` implements the trait
/// with those defaults.
pub trait TransformHooks<'a> {
    /// Decide the statement counter for `span`. `next_id` is the id a new
    /// record gets.
    #[inline]
    fn statement(&mut self, span: Span, next_id: usize) -> Admission {
        let _ = (span, next_id);
        Admission::New
    }

    /// Decide the function counter for `candidate`. `next_id` is the id a new
    /// record gets, and `registered` holds the records so far.
    #[inline]
    fn function(
        &mut self,
        candidate: &FunctionRecord,
        next_id: usize,
        registered: &[FunctionRecord],
    ) -> Admission {
        let _ = (candidate, next_id, registered);
        Admission::New
    }

    /// Whether [`Self::admits_branch_span`] can return `false`. When it can,
    /// the transform drops a branch that has no admitted arm, and an arm with
    /// no span stays only after an admitted arm.
    #[inline]
    fn gates_branches(&self) -> bool {
        false
    }

    /// Whether a branch arm, or the span of a whole branch, keeps its place in
    /// the records.
    #[inline]
    fn admits_branch_span(&self, span: Span) -> bool {
        let _ = span;
        true
    }

    /// The id of an earlier branch that the branch with these admitted `arms`
    /// shares its counters with, if any. `next_id` is the id a new record
    /// gets.
    #[inline]
    fn branch_alias(&mut self, arms: &[Option<Span>], next_id: usize) -> Option<usize> {
        let _ = (arms, next_id);
        None
    }

    /// Called after the transform decided the function counter of a body.
    /// `function_id` is `None` when the body has no counter.
    #[inline]
    fn enter_function_body(&mut self, function_id: Option<usize>) {
        let _ = function_id;
    }

    /// Called when the traverse leaves a function body, after every counter
    /// of the body is in place. Each call pairs with one
    /// [`Self::enter_function_body`] call.
    #[inline]
    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let _ = (body, ctx);
    }

    /// Called when the traverse leaves an arrow function, after a concise
    /// body became a block that returns the expression.
    #[inline]
    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let _ = (arrow, ctx);
    }
}

impl TransformHooks<'_> for () {}
