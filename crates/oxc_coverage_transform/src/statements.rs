//! Statement-counter placement: which statement kinds carry a counter, and
//! where a counter is emitted when it cannot wrap its own expression slot.

use std::collections::BTreeMap;
use std::mem;

use oxc_allocator::Vec as ArenaVec;
use oxc_ast::ast::*;
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeId;
use oxc_traverse::{Ancestor, TraverseCtx};

use super::counters::{
    CounterKind, PendingInsertion, WrapTime, build_counter_stmt, build_counter_stmt_in,
    prepend_counter, wrap_in_block_with_counters,
};
use super::coverage_map::is_synthetic_span;
use super::hooks::TransformHooks;
use super::{CoverageState, CoverageTransform};

impl<'arena, H: TransformHooks<'arena>> CoverageTransform<'arena, H> {
    /// Register the statement counter for `stmt`, or record that its subtree is
    /// suppressed by a pragma.
    pub(super) fn register_statement_counter(
        &mut self,
        stmt: &Statement<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        let span = stmt.span();
        let parent_ignored = self.in_ignored_subtree();
        let is_injected = is_synthetic_span(span);
        // Istanbul builds a new `return` for a concise arrow body, and that
        // statement has no comments. A pragma at the start of the body
        // belongs to the expression, so the wrapper statement never reads it.
        let is_unvisited = self.options.istanbul_compat && is_unvisited_statement(stmt);
        let has_pragma = !is_unvisited
            && !self.is_concise_arrow_body_statement(ctx)
            && ctx.state.pragmas.ignores_statement(span.start);
        let has_ignore_next = !is_injected && (has_pragma || self.is_in_ignored_if_arm(span));
        self.ignored_stmt_stack.push(has_ignore_next);
        if is_injected || is_container_statement(stmt) || parent_ignored {
            return;
        }
        // `skip_next` lets nested functions and arrows in the subtree skip
        // their own counters; `finish_statement` clears it so it cannot reach
        // the next sibling statement.
        if has_ignore_next {
            self.skip_next = true;
            return;
        }
        if self.skip_next {
            self.skip_next = false;
            return;
        }
        if let Some(stmt_id) = self.add_statement(span, &ctx.state.pragmas) {
            self.pending_insertions
                .push(PendingInsertion { target_start: span.start, statement_id: stmt_id });
        }
    }

    /// Whether the statement being entered is the one that wraps the
    /// expression of a concise arrow body.
    fn is_concise_arrow_body_statement(&self, ctx: &TraverseCtx<'arena, CoverageState>) -> bool {
        self.arrow_expression_bodies.last() == Some(&true)
            && matches!(ctx.parent(), Ancestor::FunctionBodyStatements(_))
            && matches!(ctx.ancestor(1), Ancestor::ArrowFunctionExpressionBody(_))
    }

    pub(super) fn finish_statement(&mut self) {
        // Nested enter hooks consume `skip_next` when they fire. When none
        // fires (`/* istanbul ignore next */ return 1;`) it would otherwise
        // reach the next sibling statement.
        self.skip_next = false;
        self.ignored_stmt_stack.pop();
    }

    /// Rebuild `stmts` with every pending counter whose target statement is in
    /// this list emitted immediately before it. Counters whose target is not
    /// here stay pending for an enclosing list.
    pub(super) fn insert_pending_statement_counters(
        &mut self,
        stmts: &mut ArenaVec<'arena, Statement<'arena>>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.pending_insertions.is_empty() {
            return;
        }

        let cov_fn = self.cov_fn;
        let mut insertions_by_target = BTreeMap::new();
        for stmt in stmts.iter() {
            let span = stmt.span();
            if is_synthetic_span(span) {
                continue;
            }
            insertions_by_target.entry(span.start).or_insert_with(Vec::new);
        }

        let mut unmatched = Vec::with_capacity(self.pending_insertions.len());
        let mut matched_count = 0;
        for pending in mem::take(&mut self.pending_insertions) {
            if let Some(target) = insertions_by_target.get_mut(&pending.target_start) {
                target.push(pending);
                matched_count += 1;
            } else {
                unmatched.push(pending);
            }
        }
        self.pending_insertions = unmatched;

        if matched_count == 0 {
            return;
        }

        let original = mem::replace(stmts, ArenaVec::new_in(ctx));
        let mut rebuilt = ArenaVec::with_capacity_in(original.len() + matched_count, ctx);
        for stmt in original {
            let span = stmt.span();
            if let Some(insertions) = insertions_by_target.remove(&span.start) {
                for pending in insertions {
                    let kind = CounterKind::stmt(cov_fn, pending.statement_id);
                    rebuilt.push(build_counter_stmt(kind, ctx));
                }
            }
            rebuilt.push(stmt);
        }
        *stmts = rebuilt;
    }

    /// Attach the per-declarator statement counter to a `VariableDeclarator`
    /// and carry the binding name into a function-valued initializer.
    pub(super) fn instrument_variable_declarator(
        &mut self,
        decl: &mut VariableDeclarator<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.in_ignored_subtree() {
            return;
        }
        if let Some(init) = &decl.init {
            let name = decl.id.get_binding_identifier().map(|id| id.name.to_string());
            let value = lowered_namespace_export_rhs(init).unwrap_or(init);
            self.infer_name_for_value(value, name);
        }

        // istanbul-lib-instrument's `coverVariableDeclarator` calls
        // `insertStatementCounter` on `path.get('init')`, so the counter wraps
        // the init as `(++cov.s[N], init)` and a declarator without an init
        // (`let x;`) gets no statement counter.
        let Some(init) = decl.init.as_mut() else { return };
        // The strip pass lowers `export const a = b` in a namespace to
        // `const a = _N.a = b`. The counter goes to `b`, which is in the
        // source. JavaScript gives no name to a function in a member
        // assignment, so the wrap cannot remove a name.
        if let Some(rhs) = lowered_namespace_export_rhs_mut(init) {
            let wrapper = self.pre_expanded_arrows.type_wrapper(rhs.without_parentheses().span());
            ctx.state.pragmas.consume_value(rhs, wrapper);
            let value_span = self.pre_expanded_arrows.source_span(rhs);
            if !is_synthetic_span(value_span)
                && let Some(stmt_id) = self.add_statement(value_span, &ctx.state.pragmas)
            {
                let kind = CounterKind::stmt(self.cov_fn, stmt_id);
                prepend_counter(rhs, kind, ctx);
            }
            return;
        }
        // The sequence-expression wrap `(++s, fn)` defeats NamedEvaluation, so
        // `const foo = function () {}` would produce an unnamed function. For
        // those initializers the counter is hoisted to a sibling statement
        // before the enclosing `VariableDeclaration` and the right-hand side
        // stays the direct init. A `for (var x = fn;;)` or for-in/for-of head
        // has no sibling slot, so it falls back to the wrap.
        let is_named_initializer = matches!(
            init.without_parentheses(),
            Expression::FunctionExpression(_)
                | Expression::ArrowFunctionExpression(_)
                | Expression::ClassExpression(_)
        );
        let hoist_target_start =
            if is_named_initializer { enclosing_var_decl_hoist_target(ctx) } else { None };
        // Istanbul wraps the init with `replaceWith`, which moves its comments
        // to the wrapper. Only the hoisted counter leaves the init in place.
        if hoist_target_start.is_none() {
            let wrapper = self.pre_expanded_arrows.type_wrapper(init.without_parentheses().span());
            ctx.state.pragmas.consume_value(init, wrapper);
        }
        // Babel drops parentheses from the AST, so istanbul records `x = (a, b)`
        // as `a, b`. Oxc keeps them as a node; every location strips them.
        // A TypeScript wrapper such as `x as T` is part of the location.
        let init_span = self.pre_expanded_arrows.source_span(init);
        if is_synthetic_span(init_span) {
            return;
        }

        if let Some(hoist_target_start) = hoist_target_start {
            if let Some(stmt_id) = self.add_statement(init_span, &ctx.state.pragmas) {
                self.pending_insertions.push(PendingInsertion {
                    target_start: hoist_target_start,
                    statement_id: stmt_id,
                });
            }
            return;
        }

        if let Some(stmt_id) = self.add_statement(init_span, &ctx.state.pragmas) {
            prepend_counter(init, CounterKind::stmt(self.cov_fn, stmt_id), ctx);
        }
    }

    pub(super) fn retarget_pending_insertions(&mut self, from_start: u32, to_start: u32) {
        for pending in &mut self.pending_insertions {
            if pending.target_start == from_start {
                pending.target_start = to_start;
            }
        }
    }

    /// Wrap a loop body, a `with` body or an `if` arm that is not a block in a
    /// block that holds its pending counters. `parent` is the scope of the loop
    /// or `with` statement when it has one. `None` is the current scope of the
    /// traversal.
    ///
    /// `owner_start` is the start of the statement that holds `body`. A host
    /// can give both the same start. The pending counter at that start can
    /// then be the one of the owner, so it stays before the owner.
    pub(super) fn inject_pending_counters_into_statement_child(
        &mut self,
        body: &mut Statement<'arena>,
        owner_start: u32,
        parent: Option<ScopeId>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if matches!(body, Statement::BlockStatement(_)) {
            return;
        }

        let span = body.span();
        if is_synthetic_span(span) || span.start == owner_start {
            return;
        }

        let pending: Vec<_> =
            self.pending_insertions.extract_if(.., |p| p.target_start == span.start).collect();
        if pending.is_empty() {
            return;
        }

        let cov_fn = self.cov_fn;
        let parent = parent.unwrap_or_else(|| ctx.current_scope_id());
        wrap_in_block_with_counters(
            body,
            parent,
            WrapTime::AfterTraversal,
            ctx,
            |scope, stmts, ctx| {
                for insertion in pending {
                    let kind = CounterKind::stmt(cov_fn, insertion.statement_id);
                    stmts.push(build_counter_stmt_in(kind, scope, ctx));
                }
            },
        );
    }
}

/// Whether istanbul-lib-instrument's `visitor.js` treats the statement as a
/// container rather than a counted statement:
///
/// - `FunctionDeclaration` / `ClassDeclaration`: covered by function counters
/// - `VariableDeclaration`: covered per declarator, see
///   `enter_variable_declarator`
/// - imports, exports and type-only declarations: skipped entirely
/// - `BlockStatement` / `EmptyStatement`: never counted
pub fn is_container_statement(stmt: &Statement<'_>) -> bool {
    matches!(
        stmt,
        Statement::BlockStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ClassDeclaration(_)
            | Statement::VariableDeclaration(_)
            | Statement::ImportDeclaration(_)
            // Oxc 0.143 split the old combined `ExportNamedDeclaration` into
            // `ExportDeclaration` (`export const x = 1`),
            // `ExportNamedDeclaration` (`export { x }`) and
            // `ExportFromDeclaration` (`export { x } from 'm'`). All three stay
            // containers, as the single node was.
            | Statement::ExportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            // Oxc 0.146 split the old combined `TSModuleDeclaration` into
            // `TSExternalModuleDeclaration` (`declare module 'foo' {}`) and
            // `TSNamespaceDeclaration` (`namespace Foo {}` / `module Foo {}`).
            // Both stay containers, as the single node was.
            | Statement::TSExternalModuleDeclaration(_)
            | Statement::TSNamespaceDeclaration(_)
            | Statement::TSGlobalDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::TSExportAssignment(_)
            | Statement::TSNamespaceExportDeclaration(_)
    )
}

/// Return the right-hand side of a synthetic member assignment generated when
/// the TypeScript strip pass lowers `export const a = b` inside a namespace to
/// `const a = _N.a = b`.
fn lowered_namespace_export_rhs<'a, 'b>(expr: &'b Expression<'a>) -> Option<&'b Expression<'a>> {
    match expr {
        Expression::AssignmentExpression(assignment)
            if is_synthetic_span(assignment.span)
                && assignment.operator == AssignmentOperator::Assign
                && matches!(
                    &assignment.left,
                    AssignmentTarget::StaticMemberExpression(member)
                        if is_synthetic_span(member.span)
                ) =>
        {
            Some(&assignment.right)
        }
        _ => None,
    }
}

/// Mutable variant of [`lowered_namespace_export_rhs`].
fn lowered_namespace_export_rhs_mut<'a, 'b>(
    expr: &'b mut Expression<'a>,
) -> Option<&'b mut Expression<'a>> {
    match expr {
        Expression::AssignmentExpression(assignment)
            if is_synthetic_span(assignment.span)
                && assignment.operator == AssignmentOperator::Assign
                && matches!(
                    &assignment.left,
                    AssignmentTarget::StaticMemberExpression(member)
                        if is_synthetic_span(member.span)
                ) =>
        {
            Some(&mut assignment.right)
        }
        _ => None,
    }
}

/// Whether the statement can hold counted code, but is a type that istanbul
/// does not visit. A pragma before it has no effect in istanbul.
const fn is_unvisited_statement(stmt: &Statement<'_>) -> bool {
    matches!(
        stmt,
        Statement::TSEnumDeclaration(_)
            | Statement::TSNamespaceDeclaration(_)
            | Statement::TSExportAssignment(_)
    )
}

/// Return the start offset of the enclosing `VariableDeclaration` if it
/// occupies a statement slot from which the per-declarator statement
/// counter can be hoisted out as a preceding sibling. Returns `None` when
/// the declaration is in a position with no sibling slot (`for (var x = ..;)`,
/// `for (var x of ..)`, `for (var x in ..)`), in which case callers must
/// keep the sequence-expression wrap.
pub fn enclosing_var_decl_hoist_target(ctx: &TraverseCtx<'_, CoverageState>) -> Option<u32> {
    let mut iter = ctx.ancestors();
    let var_decl_span = match iter.next()? {
        Ancestor::VariableDeclarationDeclarations(a) => *a.span(),
        _ => return None,
    };
    match iter.next()? {
        Ancestor::ForStatementInit(_)
        | Ancestor::ForInStatementLeft(_)
        | Ancestor::ForOfStatementLeft(_) => None,
        // `export const fn = () => {}` wraps the `VariableDeclaration` in an
        // `ExportDeclaration`, and the export node is what occupies the
        // statement slot. The counter has to target the export statement:
        // targeting the inner declaration's start never matches in
        // `exit_statements`, which would leave the counter at zero even though
        // the initializer runs at module evaluation.
        Ancestor::ExportDeclarationDeclaration(a) => Some(a.span().start),
        _ => Some(var_decl_span.start),
    }
}
