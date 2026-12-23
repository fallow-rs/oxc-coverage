//! Branch instrumentation for `if` arms, ternary arms, logical assignment
//! and optional-chain links.

use std::mem;

use oxc_allocator::Vec as ArenaVec;
use oxc_ast::ast::*;
use oxc_span::{GetSpan, SPAN, Span};
use oxc_traverse::{Ancestor, TraverseCtx};

use super::pragma::IgnoreType;

use super::counters::{
    CounterKind, build_counter_stmt_in, dummy_expr, index_literal,
    inject_branch_counter_into_statement, prepend_counter, prepend_named_counter,
};
use super::coverage_map::{PendingArm, PendingBranch, is_synthetic_span};
use super::hooks::TransformHooks;
use super::ignore::{enclosing_destructure_property_pragma, is_ignored_case};
use super::metadata::BranchKind;
use super::names::simple_target_name;
use super::{CoverageState, CoverageTransform};

impl<'arena, H: TransformHooks<'arena>> CoverageTransform<'arena, H> {
    /// Register the `if` branch and inject the counter for each arm the
    /// pragmas leave in place, synthesizing a missing `else` where needed.
    pub(super) fn instrument_if_branches(
        &mut self,
        stmt: &mut IfStatement<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.in_ignored_subtree() {
            self.ignored_if_arm_push_counts.push(0);
            return;
        }
        let pragma = ctx.state.pragmas.get(stmt.span.start);
        self.record_ignored_if_arm(stmt, pragma);

        // istanbul-lib-instrument's `coverIfBranches` passes `n.loc`, the whole
        // `IfStatement` span, as the consequent location rather than the
        // narrower consequent block:
        // `insertBranchCounter(path.get('consequent'), branch, n.loc)` in
        // `istanbul-lib-instrument/src/visitor.js`. Reporters highlight that
        // range, so it is reproduced here. The consequent body span goes into
        // the side-table instead, because `v8_to_istanbul` has to resolve
        // arm[0] against V8's `BlockStatement` range and V8 emits no range
        // matching the whole-IfStatement convention.
        // `if_consequent_location` opts out of that convention and reports the
        // consequent itself, so a consumer can tell which source lines arm 0
        // covers without walking the statement map.
        let consequent_body_span = stmt.consequent.span();
        let consequent_location_span =
            if self.options.if_consequent_location { consequent_body_span } else { stmt.span };
        let synthetic_anchor = consequent_body_span.end;

        // Every arm span is a pure pre-mutation read, so the whole arm vector
        // is known before the umbrella id is chosen. The else arm resolves to
        // its own span, or a zero-width anchor at the consequent's end when the
        // `if` has no (or an already-synthetic) `else`; its V8 body span begins
        // at the consequent's end and includes the `else` transition.
        let mut arms = Vec::with_capacity(2);
        let mut consequent_arm = None;
        if pragma != Some(IgnoreType::If) {
            consequent_arm = Some(arms.len());
            arms.push(PendingArm::with_body(consequent_location_span, consequent_body_span));
        }
        let mut else_arm = None;
        if pragma != Some(IgnoreType::Else) {
            let real_alternate =
                stmt.alternate.as_ref().map(GetSpan::span).filter(|span| !is_synthetic_span(*span));
            let arm_span =
                real_alternate.unwrap_or_else(|| Span::new(synthetic_anchor, synthetic_anchor));
            let v8_body_span = Span::new(synthetic_anchor, arm_span.end);
            else_arm = Some(arms.len());
            if self.options.istanbul_compat && real_alternate.is_none() {
                arms.push(PendingArm::empty_with_body(v8_body_span));
            } else {
                arms.push(PendingArm::with_body(arm_span, v8_body_span));
            }
        }

        // Skipping the umbrella skips every counter under this branch, but the
        // traversal still recurses; the pragma-arm bookkeeping above and
        // `pop_ignored_if_arms`'s pop stay balanced either way.
        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::If,
            umbrella_span: stmt.span,
            gate_arms: true,
            arms,
        }) else {
            return;
        };
        let cov_fn = self.cov_fn;

        // The synthesized `else {}` must land after the consequent counter.
        if let Some(arm) = consequent_arm
            && let Some(path_idx) = reg.slot(arm)
        {
            inject_branch_counter_into_statement(
                &mut stmt.consequent,
                CounterKind::branch(cov_fn, reg.branch_id, path_idx),
                ctx,
            );
        }
        if let Some(arm) = else_arm
            && let Some(path_idx) = reg.slot(arm)
        {
            self.synthesize_else_arm_and_inject(stmt, reg.branch_id, path_idx, ctx);
        }
    }

    /// Drop the ignored-arm spans pushed by the `if` being left.
    pub(super) fn pop_ignored_if_arms(&mut self) {
        if let Some(count) = self.ignored_if_arm_push_counts.pop() {
            for _ in 0..count {
                self.ignored_if_arm_spans.pop();
            }
        }
    }

    /// Register the `cond-expr` branch for a ternary and inject a counter into
    /// each arm the pragmas leave in place.
    pub(super) fn instrument_conditional_branches(
        &mut self,
        expr: &mut ConditionalExpression<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.in_ignored_subtree()
            || ctx.state.pragmas.get_for_node(expr.span.start) == Some(IgnoreType::Next)
            || is_synthetic_span(expr.span)
        {
            return;
        }
        // Babel attaches a comment inside the parentheses of an arm to the arm
        // itself, and `PragmaMap` copies a comment before them to the same place.
        let ignore_consequent =
            ctx.state.pragmas.get(self.pre_expanded_arrows.source_span(&expr.consequent).start)
                == Some(IgnoreType::Next);
        let ignore_alternate =
            ctx.state.pragmas.get(self.pre_expanded_arrows.source_span(&expr.alternate).start)
                == Some(IgnoreType::Next);

        // V8 starts an arm range at the `?` or `:` token, not at the arm
        // expression. A comment or a line break between the token and the arm
        // moves the arm start out of the match tolerance, so the V8 body span
        // of each arm starts where the previous operand ends.
        let consequent_body = Span::new(expr.test.span().end, expr.consequent.span().end);
        let alternate_body = Span::new(expr.consequent.span().end, expr.alternate.span().end);

        // istanbul drops only the pragma'd arm's location from the branch map,
        // so the entry survives with the one remaining arm still counted. With
        // both arms ignored, the empty record keeps the id that istanbul gives
        // to the pruned branch.
        let mut arms = Vec::new();
        let mut consequent_arm = None;
        if !ignore_consequent {
            consequent_arm = Some(arms.len());
            arms.push(PendingArm::with_body(
                self.pre_expanded_arrows.source_span(&expr.consequent),
                consequent_body,
            ));
        }
        let mut alternate_arm = None;
        if !ignore_alternate {
            alternate_arm = Some(arms.len());
            arms.push(PendingArm::with_body(
                self.pre_expanded_arrows.source_span(&expr.alternate),
                alternate_body,
            ));
        }

        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::Conditional,
            umbrella_span: expr.span,
            gate_arms: true,
            arms,
        }) else {
            return;
        };

        if let Some(arm) = consequent_arm
            && let Some(path_idx) = reg.slot(arm)
        {
            prepend_counter(
                &mut expr.consequent,
                CounterKind::branch(self.cov_fn, reg.branch_id, path_idx),
                ctx,
            );
        }
        if let Some(arm) = alternate_arm
            && let Some(path_idx) = reg.slot(arm)
        {
            prepend_counter(
                &mut expr.alternate,
                CounterKind::branch(self.cov_fn, reg.branch_id, path_idx),
                ctx,
            );
        }
    }

    /// Register the `switch` branch and prepend a counter to each case body
    /// the pragmas leave in place.
    pub(super) fn instrument_switch_cases(
        &mut self,
        stmt: &mut SwitchStatement<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.in_ignored_subtree() {
            return;
        }
        // Pass A: collect non-ignored case spans in case order. The `&mut`
        // injection below re-walks the same cases, so the arm index the k-th
        // surviving case gets here is the slot it reads back through `reg`.
        let mut arms = Vec::new();
        for case in &stmt.cases {
            if !is_ignored_case(case, &ctx.state.pragmas, self.options.istanbul_compat) {
                arms.push(PendingArm::new(case.span));
            }
        }
        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::Switch,
            umbrella_span: stmt.span,
            gate_arms: true,
            arms,
        }) else {
            return;
        };

        let cov_fn = self.cov_fn;
        // The cases are in the scope of the `switch`, which the traversal
        // enters after this hook.
        let scope = stmt.scope_id();
        let mut arm = 0;
        for case in &mut stmt.cases {
            if is_ignored_case(case, &ctx.state.pragmas, self.options.istanbul_compat) {
                continue;
            }
            if let Some(path_idx) = reg.slot(arm) {
                let kind = CounterKind::branch(cov_fn, reg.branch_id, path_idx);
                case.consequent.insert(0, build_counter_stmt_in(kind, scope, ctx));
            }
            arm += 1;
        }
    }

    /// Register the `default-arg` branch for a parameter default and carry the
    /// parameter name into a function-valued default. Open the ignore frame of
    /// the default.
    pub(super) fn instrument_parameter_default(
        &mut self,
        param: &mut FormalParameter<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        let parent_ignored = self.in_ignored_subtree();
        let Some(init) = &mut param.initializer else {
            self.ignored_expr_stack.push(false);
            return;
        };
        let name = param.pattern.get_binding_identifier().map(|id| id.name.to_string());
        // Babel gives a parameter with a default an `AssignmentPattern`. It
        // starts at the binding, after any decorator or TypeScript modifier.
        let pattern_span = Span::new(param.pattern.span().start, param.span.end);
        let ignored = ctx.state.pragmas.get(pattern_span.start) == Some(IgnoreType::Next)
            || (!self.options.istanbul_compat
                && ctx.state.pragmas.get(param.span.start) == Some(IgnoreType::Next));
        self.ignored_expr_stack.push(ignored);
        if parent_ignored || ignored {
            return;
        }
        // Istanbul gives `function f(x = 1) {}` a `default-arg` branch with one
        // location, the default expression.
        self.instrument_default_value(pattern_span, init, name, ctx);
    }

    /// Register the `default-arg` branch for a destructuring default and carry
    /// the binding name into a function-valued default. Open the ignore frame
    /// of the default.
    pub(super) fn instrument_destructuring_default(
        &mut self,
        pattern: &mut AssignmentPattern<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        let parent_ignored = self.in_ignored_subtree();
        let ignored = if self.options.istanbul_compat {
            // Babel attaches a pragma before a shorthand property such as
            // `{ a = 1 }` to the property, which istanbul does not visit.
            let shorthand = matches!(
                ctx.parent(),
                Ancestor::BindingPropertyValue(prop) if *prop.shorthand()
            );
            !shorthand && ctx.state.pragmas.get(pattern.span.start) == Some(IgnoreType::Next)
        } else {
            // The default profile also reads a pragma at the enclosing
            // `BindingProperty`.
            ctx.state.pragmas.get(pattern.span.start) == Some(IgnoreType::Next)
                || enclosing_destructure_property_pragma(ctx)
        };
        self.ignored_expr_stack.push(ignored);
        if parent_ignored || ignored {
            return;
        }
        // Istanbul types destructuring defaults (`const { x = 1 } = obj`) as
        // `default-arg` too.
        let name = pattern.left.get_binding_identifier().map(|id| id.name.to_string());
        self.instrument_default_value(pattern.span, &mut pattern.right, name, ctx);
    }

    /// Register the `default-arg` branch for a default in an assignment
    /// target, such as `[a = 1] = []` or `({ k: a = 1 } = o)`. Open the ignore
    /// frame of the default.
    ///
    /// Babel gives these an `AssignmentPattern` too, so istanbul instruments
    /// them as a destructuring default.
    pub(super) fn instrument_assignment_target_default(
        &mut self,
        target: &mut AssignmentTargetWithDefault<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        let parent_ignored = self.in_ignored_subtree();
        let ignored = ctx.state.pragmas.get(target.span.start) == Some(IgnoreType::Next);
        self.ignored_expr_stack.push(ignored);
        if parent_ignored || ignored {
            return;
        }
        let name = simple_target_name(&target.binding);
        self.instrument_default_value(target.span, &mut target.init, name, ctx);
    }

    /// Register the `default-arg` branch for a shorthand default in an
    /// assignment target, such as `({ a = 1 } = o)`.
    ///
    /// Babel attaches a pragma before `a` to the property, not to the pattern,
    /// so istanbul keeps the branch. This hook does the same.
    pub(super) fn instrument_shorthand_target_default(
        &mut self,
        target: &mut AssignmentTargetPropertyIdentifier<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if self.in_ignored_subtree() {
            return;
        }
        if let Some(init) = &mut target.init {
            let name = Some(target.binding.name.to_string());
            if ctx.state.pragmas.in_ignored_range(target.span.start) {
                // The default can start after the range, and then it counts.
                self.infer_name_for_value(init, name);
            } else {
                self.instrument_default_value(target.span, init, name, ctx);
            }
        }
    }

    /// Carry `name` into a function-valued default, then register the
    /// `default-arg` branch of the default and wrap it in the branch counter.
    fn instrument_default_value(
        &mut self,
        umbrella_span: Span,
        value: &mut Expression<'arena>,
        name: Option<String>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        // Istanbul wraps the default with `replaceWith`, which moves its
        // comments to the wrapper, so a pragma before the default is lost.
        let wrapper = self.pre_expanded_arrows.type_wrapper(value.without_parentheses().span());
        ctx.state.pragmas.consume_value(value, wrapper);
        // `function f(cb = () => 1)` -> `fnMap[N].name = "cb"`: the function
        // is the direct default of the binding, so it takes the binding name.
        self.infer_name_for_value(value, name);
        let value_span = self.pre_expanded_arrows.source_span(value);
        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::DefaultArgument,
            umbrella_span,
            gate_arms: true,
            arms: vec![PendingArm::new(value_span)],
        }) else {
            return;
        };
        if let Some(path_idx) = reg.slot(0) {
            prepend_counter(value, CounterKind::branch(self.cov_fn, reg.branch_id, path_idx), ctx);
        }
    }

    pub(super) fn try_instrument_logical_assignment(
        &mut self,
        expr: &mut AssignmentExpression<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if !self.options.track_logical_assignment
            || !is_logical_assignment_operator(expr.operator)
            || ctx.state.pragmas.in_ignored_range(expr.span.start)
        {
            return;
        }
        let left_raw = expr.left.span();
        let left_span = self.pre_expanded_arrows.type_wrapper(left_raw).unwrap_or(left_raw);
        let right_span = self.pre_expanded_arrows.source_span(&expr.right);
        // `gate_arms: false`: the left counter is hard-wired to slot 0 and the
        // right counter to slot 1, so both arms must be registered together or
        // not at all.
        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::Logical,
            umbrella_span: expr.span,
            gate_arms: false,
            // V8 gives no range for the right side of a logical assignment.
            // An empty V8 body span keeps that arm from inheriting a count.
            arms: vec![
                PendingArm::new(left_span),
                PendingArm::with_body(right_span, Span::new(right_span.start, right_span.start)),
            ],
        }) else {
            return;
        };
        self.logical_assignments.push((expr.span.start, reg.branch_id));
        let kind = CounterKind::branch(self.cov_fn, reg.branch_id, 1);
        if let AssignmentTarget::AssignmentTargetIdentifier(id) = &expr.left
            && expr.span.start == id.span.start
            && is_anonymous_function_definition(&expr.right)
        {
            prepend_named_counter(&mut expr.right, kind, id.name, ctx);
        } else {
            prepend_counter(&mut expr.right, kind, ctx);
        }
    }

    /// Wrap the logical assignment that starts at `start` in its left counter:
    /// `(++b[N][0], a ??= (++b[N][1], b))`. The left side is evaluated each
    /// time that the assignment runs.
    pub(super) fn count_logical_assignment_left(
        &mut self,
        expr: &mut Expression<'arena>,
        start: u32,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if let Some((_, branch_id)) =
            self.logical_assignments.pop_if(|(assignment, _)| *assignment == start)
        {
            prepend_counter(expr, CounterKind::branch(self.cov_fn, branch_id, 0), ctx);
        }
    }

    /// Record which arm spans of an `if` are pragma-ignored, so statements
    /// nested inside an ignored arm register no counters of their own.
    pub(super) fn record_ignored_if_arm(
        &mut self,
        stmt: &IfStatement<'arena>,
        pragma: Option<IgnoreType>,
    ) {
        let mut ignored_arm_count = 0_usize;
        if pragma == Some(IgnoreType::If) {
            self.ignored_if_arm_spans.push(stmt.consequent.span());
            ignored_arm_count += 1;
        } else if pragma == Some(IgnoreType::Else)
            && let Some(alt) = &stmt.alternate
        {
            self.ignored_if_arm_spans.push(alt.span());
            ignored_arm_count += 1;
        }
        self.ignored_if_arm_push_counts.push(ignored_arm_count);
    }

    /// Synthesize a missing else-arm block where needed and inject its branch
    /// counter, as istanbul-lib-instrument's `coverIfBranches` does. The arm
    /// span is resolved in `instrument_if_branches` before any mutation; the
    /// block is created here only once the arm is known to survive the gate, so
    /// a rejected else arm leaves no spurious `else {}` in the output.
    fn synthesize_else_arm_and_inject(
        &self,
        stmt: &mut IfStatement<'arena>,
        branch_id: usize,
        path_idx: usize,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if stmt.alternate.is_none() {
            let scope_id =
                ctx.create_child_scope_of_current(oxc_syntax::scope::ScopeFlags::empty());
            stmt.alternate = Some(Statement::new_block_statement_with_scope_id(
                SPAN,
                ArenaVec::new_in(ctx),
                scope_id,
                ctx,
            ));
        }
        if let Some(alt) = &mut stmt.alternate {
            inject_branch_counter_into_statement(
                alt,
                CounterKind::branch(self.cov_fn, branch_id, path_idx),
                ctx,
            );
        }
    }

    /// Wrap an optional-chain link's `object`/`callee` with the
    /// `cov_fn_oc(...)` helper so each `?.` site records whether the
    /// observed value was nullish (arm 0) or continued (arm 1). The
    /// branch entry is typed `optional-chain` with two locations: the
    /// span of the `object`/`callee` and the link's full span.
    ///
    /// `istanbul-lib-coverage` keys a branch by the location of its first arm.
    /// The links of `a?.b?.c` all start at `a`, so an empty span at that start
    /// would make the merge of two reports drop all but one link. A source map
    /// remap can also invert an empty span. The object is different for each
    /// link and is not empty.
    pub(super) fn wrap_optional_chain_link(
        &mut self,
        object: &mut Expression<'arena>,
        link_span: Span,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        if ctx.state.pragmas.in_ignored_range(link_span.start) {
            return;
        }
        // `gate_arms: false`: the `cov_fn_oc` helper references fixed arm
        // indices 0 and 1, so either both arms are registered or the link is
        // left unwrapped. The clamp covers a host AST with an empty object span.
        let object_span = object.span();
        let nullish_arm = Span::new(
            object_span.start.clamp(link_span.start, link_span.end),
            object_span.end.clamp(link_span.start, link_span.end),
        );
        let Some(reg) = self.register_branch(PendingBranch {
            kind: BranchKind::OptionalChain,
            umbrella_span: link_span,
            gate_arms: false,
            arms: vec![PendingArm::new(nullish_arm), PendingArm::new(link_span)],
        }) else {
            return;
        };
        let branch_id = reg.branch_id;

        // `cov_fn_oc(<original>, <branch_id>)` observes the value, increments
        // `b[id][0]` or `b[id][1]` on nullishness, and returns the value
        // unchanged so native `?.` semantics still fire. The three dispatch
        // points all gate on `track_optional_chain`, which is what makes the
        // helper available.
        let helper = self
            .bindings
            .optional_chain_helper(ctx)
            .expect("wrap_optional_chain_link runs only when track_optional_chain is on");
        let callee = helper.read(ctx);
        let original = mem::replace(object, dummy_expr(ctx));
        let mut args = ArenaVec::new_in(ctx);
        args.push(Argument::from(original));
        args.push(Argument::from(index_literal(ctx, branch_id)));
        *object = Expression::new_call_expression(SPAN, callee, None, args, false, ctx);
    }
}

fn is_logical_assignment_operator(operator: oxc_syntax::operator::AssignmentOperator) -> bool {
    use oxc_syntax::operator::AssignmentOperator;

    matches!(
        operator,
        AssignmentOperator::LogicalOr
            | AssignmentOperator::LogicalAnd
            | AssignmentOperator::LogicalNullish
    )
}

fn is_anonymous_function_definition(expr: &Expression<'_>) -> bool {
    match expr.without_parentheses() {
        Expression::FunctionExpression(func) => func.id.is_none(),
        Expression::ArrowFunctionExpression(_) => true,
        Expression::ClassExpression(class) => class.id.is_none(),
        _ => false,
    }
}
