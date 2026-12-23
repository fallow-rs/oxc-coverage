//! Concise arrow body expansion.
//!
//! A concise arrow (`(x) => x * 2`) has no block for a coverage counter to
//! live in. Up to oxc 0.142 the parser produced one anyway, a `FunctionBody`
//! holding a single `ExpressionStatement`, both spanning the expression;
//! 0.143 models the body as a bare `Expression` instead, which traverse walks
//! as an expression, so `enter_function_body`, `enter_statement` and
//! `exit_statements` never fire for it. Coverage needs the 0.142 shape back:
//! the block is where `++cov.f[N]` goes, and the `ExpressionStatement` is what
//! earns the arrow's `statementMap` entry.
//!
//! [`wrap_concise_arrow_body`] rebuilds that shape. It runs from two places:
//!
//! - during the coverage traverse, from `enter_arrow_function_body`, on any
//!   body still concise when the arrow is entered;
//! - before the TypeScript strip pass, from
//!   [`pre_expand_concise_arrow_bodies`].
//!
//! The early pass exists because the strip pass rewrites the body of
//! `(x: number) => x as unknown as string` down to `x`, keeping only the
//! inner expression's span. Wrapping after that would record the stripped
//! span as the arrow's `fnMap` `loc` and as its statement entry, shrinking
//! both. Wrapping before it puts the span in a block the strip pass does not
//! touch, exactly as the 0.142 parser did.
//!
//! Wrapping is only half of the shape change. The block holds an
//! `ExpressionStatement`, and the `return` that keeps the arrow yielding its
//! value is formed on the way out of the coverage traverse. So the early pass
//! may only run when that traverse will follow: wrapped without it,
//! `(x) => x * 2` is emitted as `(x) => { x * 2; }` and returns `undefined`.
//!
//! The early pass also records the span of each TypeScript wrapper expression,
//! such as `x as T` and `x!`. The strip pass replaces the wrapper by its inner
//! expression, but istanbul records the wrapper as the location.

use std::collections::{BTreeMap, BTreeSet};

use oxc_allocator::{Allocator, ReplaceWith};
use oxc_ast::{
    ast::{
        ArrowFunctionBody, ArrowFunctionExpression, Expression, LogicalExpression, Program,
        SimpleAssignmentTarget, Statement, TSEnumDeclaration,
    },
    builder::{AstBuilder, GetAstBuilder},
};
use oxc_ast_visit::{
    VisitMut,
    walk_mut::{
        walk_arrow_function_expression, walk_expression, walk_logical_expression,
        walk_simple_assignment_target, walk_ts_enum_declaration,
    },
};
use oxc_span::{GetSpan, Span};

use super::coverage_map::is_synthetic_span;

/// Give a concise arrow body the block wrapper the 0.142 parser produced: a
/// `FunctionBody` holding one `ExpressionStatement`, both carrying the
/// expression's own span, so `statementMap` and the source map are unchanged.
/// Parentheses around the expression are left out of that span: Babel drops
/// them from its AST, so istanbul records `() => (a, b)` as `a, b`.
///
/// Returns whether the body was concise, and so was wrapped. The wrapper must
/// stay an `ExpressionStatement`: the `return` that keeps the arrow yielding
/// its value is only formed on the way out of the traverse, with a synthetic
/// span that `is_synthetic_span` keeps out of the coverage map.
pub fn wrap_concise_arrow_body<'arena>(
    body: &mut ArrowFunctionBody<'arena>,
    builder: &impl GetAstBuilder<'arena>,
) -> bool {
    let Some(expr) = body.as_expression() else {
        return false;
    };
    let span = expr.without_parentheses().span();
    body.replace_with(|expr| {
        let stmt = Statement::new_expression_statement(span, expr.into_expression(), builder);
        ArrowFunctionBody::new_function_body(span, [], [stmt], builder)
    });
    true
}

/// What [`pre_expand_concise_arrow_bodies`] records before a span-rewriting
/// pass: the arrows that it wrapped, identified by
/// `ArrowFunctionExpression::span.start`, and the TypeScript wrapper
/// expressions.
///
/// The transform cannot re-derive this: once wrapped, a concise body is
/// indistinguishable from a block the source wrote, and 0.143 has no
/// `ArrowFunctionExpression::expression` flag left to consult. It still has to
/// know, because only a wrapped body gets its expression turned back into a
/// `return` on the way out.
///
/// Empty for every path that does not pre-expand, where the traverse hook
/// still sees a bare expression and answers the question itself.
#[derive(Debug, Default)]
pub struct PreExpandedArrows {
    arrows: BTreeSet<u32>,
    /// The span of the outermost TypeScript wrapper, by the start and the end
    /// of the expression in it.
    type_wrappers: BTreeMap<(u32, u32), Span>,
    /// Original `(left, right)` operand spans of each `LogicalExpression`
    /// inside a `TSEnumDeclaration`, keyed by the logical expression's span.
    /// Oxc rewrites enum member references such as `A` to `E.A` with an empty
    /// span; keeping the source spans recovers those operands for branch maps.
    enum_logical_operands: BTreeMap<(u32, u32), (Span, Span)>,
}

impl PreExpandedArrows {
    /// Whether the arrow starting at `arrow_start` was wrapped by the
    /// pre-expansion pass.
    pub fn contains(&self, arrow_start: u32) -> bool {
        self.arrows.contains(&arrow_start)
    }

    /// The span of the TypeScript wrapper around the expression at `inner`, or
    /// `None` when the source has no wrapper there.
    pub(super) fn type_wrapper(&self, inner: Span) -> Option<Span> {
        if is_synthetic_span(inner) {
            return None;
        }
        self.type_wrappers.get(&(inner.start, inner.end)).copied()
    }

    /// Original `(left, right)` operand spans for a `LogicalExpression` inside
    /// a `TSEnumDeclaration`, if recorded before the TypeScript strip pass.
    pub(super) fn enum_logical_operands(&self, logical_span: Span) -> Option<(Span, Span)> {
        if is_synthetic_span(logical_span) {
            return None;
        }
        self.enum_logical_operands.get(&(logical_span.start, logical_span.end)).copied()
    }

    /// The span of `expr` in the source. It leaves out parentheses, which Babel
    /// does not keep, and includes a TypeScript wrapper that a pass removed.
    pub(super) fn source_span(&self, expr: &Expression) -> Span {
        let span = expr.without_parentheses().span();
        self.type_wrapper(span).unwrap_or(span)
    }

    /// Whether nothing was wrapped, which every path that skips pre-expansion
    /// reports. Callers that bypass the coverage traverse assert on it: a
    /// wrapped body with no traverse behind it never gets its `return`.
    pub fn is_empty(&self) -> bool {
        self.arrows.is_empty()
    }
}

/// Wrap every concise arrow body in `program` and record the TypeScript wrapper
/// expressions, before a pass that rewrites spans can reach them.
pub fn pre_expand_concise_arrow_bodies<'arena>(
    allocator: &'arena Allocator,
    program: &mut Program<'arena>,
) -> PreExpandedArrows {
    let mut expander = ConciseArrowBodyExpander {
        builder: AstBuilder::from_program(allocator, program),
        record: PreExpandedArrows::default(),
        enum_depth: 0,
    };
    expander.visit_program(program);
    expander.record
}

/// Visitor behind [`pre_expand_concise_arrow_bodies`].
struct ConciseArrowBodyExpander<'arena> {
    builder: AstBuilder<'arena>,
    record: PreExpandedArrows,
    enum_depth: usize,
}

impl<'arena> VisitMut<'arena> for ConciseArrowBodyExpander<'arena> {
    fn visit_expression(&mut self, expr: &mut Expression<'arena>) {
        let outer = expr.without_parentheses();
        let inner = outer.get_inner_expression().span();
        if inner != outer.span() && !is_synthetic_span(inner) && !is_synthetic_span(outer.span()) {
            // The walk enters the outermost wrapper of a chain such as
            // `x as unknown as T` first, and that one is the location.
            self.record.type_wrappers.entry((inner.start, inner.end)).or_insert(outer.span());
        }
        walk_expression(self, expr);
    }

    fn visit_simple_assignment_target(&mut self, target: &mut SimpleAssignmentTarget<'arena>) {
        let outer = target.span();
        if let Some(inner) = unwrap_assignment_target_type_wrappers(target)
            && inner != outer
            && !is_synthetic_span(inner)
            && !is_synthetic_span(outer)
        {
            self.record.type_wrappers.entry((inner.start, inner.end)).or_insert(outer);
        }
        walk_simple_assignment_target(self, target);
    }

    fn visit_ts_enum_declaration(&mut self, decl: &mut TSEnumDeclaration<'arena>) {
        self.enum_depth += 1;
        walk_ts_enum_declaration(self, decl);
        self.enum_depth -= 1;
    }

    fn visit_logical_expression(&mut self, expr: &mut LogicalExpression<'arena>) {
        if self.enum_depth > 0 && !is_synthetic_span(expr.span) {
            let left = expr.left.without_parentheses().span();
            let right = expr.right.without_parentheses().span();
            self.record
                .enum_logical_operands
                .insert((expr.span.start, expr.span.end), (left, right));
        }
        walk_logical_expression(self, expr);
    }

    fn visit_arrow_function_expression(&mut self, arrow: &mut ArrowFunctionExpression<'arena>) {
        if wrap_concise_arrow_body(&mut arrow.body, &self.builder) {
            self.record.arrows.insert(arrow.span.start);
        }
        // The walk re-reads `body` below, so a body wrapped here is descended
        // into as a block and any nested arrow is wrapped in turn.
        walk_arrow_function_expression(self, arrow);
    }
}

/// Return the inner expression span when `target` is a TypeScript wrapper
/// assignment target (`x!`, `x as T`, `<T>x`, `x satisfies T`).
fn unwrap_assignment_target_type_wrappers(target: &SimpleAssignmentTarget<'_>) -> Option<Span> {
    let inner = match target {
        SimpleAssignmentTarget::TSAsExpression(it) => &it.expression,
        SimpleAssignmentTarget::TSSatisfiesExpression(it) => &it.expression,
        SimpleAssignmentTarget::TSNonNullExpression(it) => &it.expression,
        SimpleAssignmentTarget::TSTypeAssertion(it) => &it.expression,
        _ => return None,
    };
    Some(inner.get_inner_expression().span())
}
