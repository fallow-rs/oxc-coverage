//! Counter slot identity, and the AST builders that emit counter increments.

use std::mem;

use oxc_allocator::Vec as ArenaVec;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::Scoping;
use oxc_span::SPAN;
use oxc_syntax::operator::UpdateOperator;
use oxc_syntax::reference::Reference;
use oxc_syntax::scope::{ScopeFlags, ScopeId};
use oxc_traverse::TraverseCtx;

use super::CoverageState;
use super::bindings::Binding;

/// A statement counter that has to be emitted as a sibling statement rather
/// than wrapped around its own expression slot.
pub struct PendingInsertion {
    /// `span.start` of the statement the counter is emitted in front of.
    pub(super) target_start: u32,
    /// The id of the statement record.
    pub(super) statement_id: usize,
}

/// A counter slot in the coverage map. Bundles the coverage function binding
/// with the per-slot indices so the AST builders take one value instead of
/// threading three or four primitives through every call site.
#[derive(Clone, Copy)]
pub enum CounterKind<'a> {
    /// `cov_fn().s[id]` or `cov_fn().f[id]` slot, `kind` being `"s"` or `"f"`.
    Slot { cov_fn: Binding<'a>, kind: &'static str, id: usize },
    /// `cov_fn().b[branch_id][path_idx]` slot.
    Branch { cov_fn: Binding<'a>, branch_id: usize, path_idx: usize },
}

impl<'a> CounterKind<'a> {
    pub(super) const fn stmt(cov_fn: Binding<'a>, id: usize) -> Self {
        Self::Slot { cov_fn, kind: "s", id }
    }
    pub(super) const fn func(cov_fn: Binding<'a>, id: usize) -> Self {
        Self::Slot { cov_fn, kind: "f", id }
    }
    pub(super) const fn branch(cov_fn: Binding<'a>, branch_id: usize, path_idx: usize) -> Self {
        Self::Branch { cov_fn, branch_id, path_idx }
    }
}

/// Build a `base.field` static member access.
fn static_field<'a>(
    base: Expression<'a>,
    field: &'a str,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> MemberExpression<'a> {
    MemberExpression::new_static_member_expression(
        SPAN,
        base,
        IdentifierName::new(SPAN, field, ctx),
        false,
        ctx,
    )
}

/// Build a `base[idx]` computed (numeric-index) member access.
fn computed_index<'a>(
    base: MemberExpression<'a>,
    idx: usize,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> MemberExpression<'a> {
    MemberExpression::new_computed_member_expression(
        SPAN,
        Expression::from(base),
        index_literal(ctx, idx),
        false,
        ctx,
    )
}

/// Build the `cov_fn()` call that returns the coverage object. A call, not a
/// plain identifier, keeps a counter safe in a hoisted function that runs
/// before the coverage setup initializes the coverage object.
fn coverage_call<'a>(
    cov_fn: Binding<'a>,
    scope: Option<ScopeId>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let callee = match scope {
        Some(scope) => cov_fn.read_in(scope, ctx),
        None => cov_fn.read(ctx),
    };
    Expression::new_call_expression(SPAN, callee, None, ArenaVec::new_in(ctx), false, ctx)
}

/// Build a counter increment expression: `cov_fn().s[id]++`, `cov_fn().f[id]++`,
/// or `cov_fn().b[branch_id][path_idx]++` depending on the kind.
fn build_counter_expr<'a>(
    kind: CounterKind<'a>,
    scope: Option<ScopeId>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let target = match kind {
        CounterKind::Slot { cov_fn, kind, id } => {
            let coverage = coverage_call(cov_fn, scope, ctx);
            let field = static_field(coverage, kind, ctx);
            computed_index(field, id, ctx)
        }
        CounterKind::Branch { cov_fn, branch_id, path_idx } => {
            let coverage = coverage_call(cov_fn, scope, ctx);
            let b = static_field(coverage, "b", ctx);
            let outer = computed_index(b, branch_id, ctx);
            computed_index(outer, path_idx, ctx)
        }
    };
    Expression::new_update_expression(
        SPAN,
        UpdateOperator::Increment,
        true,
        SimpleAssignmentTarget::from(target),
        ctx,
    )
}

/// Build a counter increment statement for the current scope of the
/// traversal.
pub fn build_counter_stmt<'a>(
    kind: CounterKind<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let expr = build_counter_expr(kind, None, ctx);
    Statement::new_expression_statement(SPAN, expr, ctx)
}

/// Build a counter increment statement that goes into `scope`, which is not
/// the current scope of the traversal.
pub fn build_counter_stmt_in<'a>(
    kind: CounterKind<'a>,
    scope: ScopeId,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let expr = build_counter_expr(kind, Some(scope), ctx);
    Statement::new_expression_statement(SPAN, expr, ctx)
}

/// Whether the traversal still has to enter a statement, or has left it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WrapTime {
    BeforeTraversal,
    AfterTraversal,
}

/// Move `stmt`, which is not a block, into a new block that starts with
/// `counters`. The block gets its own scope below `parent`, and each scope in
/// `stmt` becomes a child of that scope. `parent` is the scope that holds
/// `stmt`. `counters` builds the counter statements for the scope of the block.
pub fn wrap_in_block_with_counters<'a>(
    stmt: &mut Statement<'a>,
    parent: ScopeId,
    time: WrapTime,
    ctx: &mut TraverseCtx<'a, CoverageState>,
    counters: impl FnOnce(
        ScopeId,
        &mut ArenaVec<'a, Statement<'a>>,
        &mut TraverseCtx<'a, CoverageState>,
    ),
) {
    let scope = ctx.insert_scope_below_statement_from_scope_id(stmt, parent, ScopeFlags::empty());
    // The traversal gives a generated reference the scope that is current at
    // that time. A later wrap has to move the references that are in `stmt`.
    let moved_from = (time == WrapTime::AfterTraversal).then_some(parent);
    // A scope has the `DirectEval` flag when it or a scope in it calls `eval`.
    // Without the flag on `parent`, `stmt` has no such call.
    if moved_from.is_some() || ctx.scoping().scope_flags(parent).contains_direct_eval() {
        ScopeEntry { scoping: ctx.scoping_mut(), moved_from, scope }.visit_statement(stmt);
    }
    let mut stmts = ArenaVec::new_in(ctx);
    counters(scope, &mut stmts, ctx);
    stmts.push(mem::replace(stmt, Statement::new_empty_statement(SPAN, ctx)));
    *stmt = Statement::new_block_statement_with_scope_id(SPAN, stmts, scope, ctx);
}

/// Gives `scope` the scoping data of a statement that moves into it, as the
/// semantic pass of Oxc does.
///
/// The visitor does not enter a nested block. The scope of that block has its
/// flags and its generated references already. A nest of loops then costs
/// linear time.
struct ScopeEntry<'s> {
    scoping: &'s mut Scoping,
    /// The scope that the references of the statement leave, if they move.
    moved_from: Option<ScopeId>,
    scope: ScopeId,
}

impl<'a> Visit<'a> for ScopeEntry<'_> {
    fn visit_block_statement(&mut self, block: &BlockStatement<'a>) {
        if self.scoping.scope_flags(block.scope_id()).contains_direct_eval() {
            self.scoping.scope_flags_mut(self.scope).insert(ScopeFlags::DirectEval);
        }
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if !call.optional && call.callee.is_specific_id("eval") {
            self.scoping.scope_flags_mut(self.scope).insert(ScopeFlags::DirectEval);
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_identifier_reference(&mut self, ident: &IdentifierReference<'a>) {
        let Some(id) = ident.reference_id.get() else { return };
        let reference = self.scoping.get_reference_mut(id);
        if self.moved_from != Some(reference.scope_id()) {
            return;
        }
        let (node, flags) = (reference.node_id(), reference.flags());
        *reference = match reference.symbol_id() {
            Some(symbol) => Reference::new_with_symbol_id(node, symbol, self.scope, flags),
            None => Reference::new(node, self.scope, flags),
        };
    }
}

/// Replace `target` with the sequence expression `(counter, target)`, where
/// `counter` increments the `kind` slot. This is the shape istanbul uses to
/// attach a counter to an expression slot: statement init, ternary arm,
/// logical assignment and its right-hand side, branch leaf.
pub fn prepend_counter<'a>(
    target: &mut Expression<'a>,
    kind: CounterKind<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) {
    let counter = build_counter_expr(kind, None, ctx);
    let orig = mem::replace(target, dummy_expr(ctx));
    let mut items = ArenaVec::new_in(ctx);
    items.push(counter);
    items.push(orig);
    *target = Expression::new_sequence_expression(SPAN, items, ctx);
}

/// Replace an anonymous function or class expression `target` with
/// `({ [(counter, name)]: target })[name]`.
///
/// A computed property definition runs `NamedEvaluation` with `name` (also for
/// `"__proto__"`) before class static fields evaluate, and does not change
/// `this`, `super`, `arguments`, `new.target`, `await`, or `yield`.
pub fn prepend_named_counter<'a>(
    target: &mut Expression<'a>,
    kind: CounterKind<'a>,
    name: Ident<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) {
    let counter = build_counter_expr(kind, None, ctx);
    let orig = mem::replace(target, dummy_expr(ctx));
    let mut key_items = ArenaVec::with_capacity_in(2, ctx);
    key_items.push(counter);
    key_items.push(Expression::new_string_literal(SPAN, name.as_str(), None, ctx));
    let key = PropertyKey::from(Expression::new_sequence_expression(SPAN, key_items, ctx));
    let prop = ObjectPropertyKind::new_object_property(
        SPAN,
        PropertyKind::Init,
        key,
        orig,
        false,
        false,
        true,
        ctx,
    );
    let mut props = ArenaVec::with_capacity_in(1, ctx);
    props.push(prop);
    let object = Expression::new_object_expression(SPAN, props, ctx);
    let index = Expression::new_string_literal(SPAN, name.as_str(), None, ctx);
    let member = MemberExpression::new_computed_member_expression(SPAN, object, index, false, ctx);
    *target = Expression::from(member);
}

/// Numeric literal for a coverage-map index. Ids are bounded by the number of
/// AST nodes in one file, so the saturating narrowing is unreachable.
pub fn index_literal<'a>(ctx: &TraverseCtx<'a, CoverageState>, index: usize) -> Expression<'a> {
    let index = f64::from(u32::try_from(index).unwrap_or(u32::MAX));
    Expression::new_numeric_literal(SPAN, index, None, oxc_syntax::number::NumberBase::Decimal, ctx)
}

/// Placeholder expression for `mem::replace`, never reachable in the output.
pub fn dummy_expr<'a>(ctx: &TraverseCtx<'a, CoverageState>) -> Expression<'a> {
    Expression::new_numeric_literal(SPAN, 0.0, None, oxc_syntax::number::NumberBase::Decimal, ctx)
}

/// Inject a branch counter into a statement, wrapping in a block if necessary.
pub fn inject_branch_counter_into_statement<'a>(
    stmt: &mut Statement<'a>,
    kind: CounterKind<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) {
    if let Statement::BlockStatement(block) = stmt {
        let counter_stmt = build_counter_stmt_in(kind, block.scope_id(), ctx);
        block.body.insert(0, counter_stmt);
        return;
    }

    let parent = ctx.current_scope_id();
    wrap_in_block_with_counters(
        stmt,
        parent,
        WrapTime::BeforeTraversal,
        ctx,
        |scope, stmts, ctx| {
            stmts.push(build_counter_stmt_in(kind, scope, ctx));
        },
    );
}
