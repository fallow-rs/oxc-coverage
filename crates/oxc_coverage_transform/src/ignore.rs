//! Predicates deciding whether a node is suppressed by an istanbul ignore
//! pragma, by an enclosing ignored subtree, or by `ignoreClassMethods`.

use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};
use oxc_traverse::TraverseCtx;

use super::pragma::{IgnoreType, PragmaMap};

use super::hooks::TransformHooks;
use super::{CoverageState, CoverageTransform};

impl<'a, H: TransformHooks<'a>> CoverageTransform<'a, H> {
    pub(super) fn in_ignored_subtree(&self) -> bool {
        self.ignored_fn_stack.iter().any(|&ignored| ignored)
            || self.ignored_stmt_stack.iter().any(|&ignored| ignored)
            || self.ignored_prop_stack.iter().any(|&ignored| ignored)
            || self.ignored_switch_case_stack.iter().any(|&ignored| ignored)
            || self.ignored_expr_stack.iter().any(|&ignored| ignored)
            || self.ignored_node_stack.iter().any(|&ignored| ignored)
    }

    /// Open an ignore frame for a block, a declarator or a class that starts
    /// at `start`. `None` opens a frame that ignores nothing.
    pub(super) fn push_node_ignore_frame(&mut self, start: Option<u32>, pragmas: &PragmaMap) {
        let ignored = start.is_some_and(|start| pragmas.get(start) == Some(IgnoreType::Next));
        self.ignored_node_stack.push(ignored);
    }

    /// Open an ignore frame for a conditional or logical expression. Istanbul
    /// skips the whole subtree of a node that carries `ignore next`.
    pub(super) fn push_expr_ignore_frame(&mut self, start: u32, pragmas: &PragmaMap) {
        self.ignored_expr_stack.push(pragmas.get_for_node(start) == Some(IgnoreType::Next));
    }

    pub(super) fn is_in_ignored_if_arm(&self, span: Span) -> bool {
        self.ignored_if_arm_spans
            .iter()
            .any(|ignored| ignored.start <= span.start && span.end <= ignored.end)
    }

    /// Open an ignore frame for a class member, object property or JSX node.
    /// An ignored frame consumes `skip_next`: the pragma binds to this node and
    /// must not reach the next one.
    pub(super) fn push_prop_ignore_frame(&mut self, ignored: bool) {
        self.ignored_prop_stack.push(ignored);
        if ignored {
            self.skip_next = false;
        }
    }
}

/// Walk to the enclosing `BindingProperty` of an `AssignmentPattern` and
/// return true if it carries an `ignore next` pragma at its start. Handles
/// the common shape `function f({ /* istanbul ignore next */ key: x = 1 })`,
/// where the pragma anchors on the property's key, not on the
/// AssignmentPattern itself. Only the default profile reads this pragma:
/// Babel attaches it to the property, which istanbul does not visit.
pub fn enclosing_destructure_property_pragma(ctx: &TraverseCtx<'_, CoverageState>) -> bool {
    use oxc_traverse::Ancestor;
    for a in ctx.ancestors() {
        match a {
            Ancestor::AssignmentPatternLeft(_) | Ancestor::AssignmentPatternRight(_) => {}
            Ancestor::BindingPropertyValue(prop) => {
                return ctx.state.pragmas.get(prop.span().start) == Some(IgnoreType::Next);
            }
            Ancestor::BindingPropertyKey(prop) => {
                return ctx.state.pragmas.get(prop.span().start) == Some(IgnoreType::Next);
            }
            _ => return false,
        }
    }
    false
}

/// Under `istanbul_compat`, only a pragma before the `case` keyword ignores
/// the case. Babel attaches a pragma after `case x:` to the first consequent
/// statement. The default profile also ignores the case for that pragma.
///
/// An ignored range that starts after `case x:` ignores only the statements in
/// it. The case itself starts before the range.
pub fn is_ignored_case(case: &SwitchCase, pragmas: &PragmaMap, istanbul_compat: bool) -> bool {
    pragmas.get(case.span.start) == Some(IgnoreType::Next)
        || (!istanbul_compat
            && case.consequent.first().is_some_and(|stmt| pragmas.has_next_hint(stmt.span().start)))
}

pub fn jsx_attribute_ignored(attr: &JSXAttribute, pragmas: &PragmaMap, skip_next: bool) -> bool {
    pragmas.get(attr.span.start) == Some(IgnoreType::Next)
        || pragmas.get(attr.name.span().start) == Some(IgnoreType::Next)
        || skip_next
}

pub fn jsx_spread_attribute_ignored(
    attr: &JSXSpreadAttribute,
    pragmas: &PragmaMap,
    skip_next: bool,
) -> bool {
    pragmas.get(attr.span.start) == Some(IgnoreType::Next)
        || pragmas.get(attr.argument.span().start) == Some(IgnoreType::Next)
        || skip_next
}

pub fn jsx_child_ignored(child: &JSXChild, pragmas: &PragmaMap, skip_next: bool) -> bool {
    pragmas.get(child.span().start) == Some(IgnoreType::Next)
        || match child {
            JSXChild::ExpressionContainer(container) => {
                pragmas.get(container.expression.span().start) == Some(IgnoreType::Next)
            }
            JSXChild::Spread(spread) => {
                pragmas.get(spread.expression.span().start) == Some(IgnoreType::Next)
            }
            _ => false,
        }
        || skip_next
}

/// Under `istanbul_compat`, only a pragma at the start of the method ignores
/// it. Babel attaches a pragma after a modifier or a decorator, or in a
/// computed key, to the key, and istanbul does not visit the key. The default
/// profile also reads a pragma at the key. Istanbul does not visit a private
/// method, so only an ignored range applies to it.
pub fn method_ignored_by_pragma(
    method: &MethodDefinition<'_>,
    pragmas: &PragmaMap,
    skip_next: bool,
    istanbul_compat: bool,
) -> bool {
    if matches!(method.key, PropertyKey::PrivateIdentifier(_)) {
        return pragmas.in_ignored_range(method.span.start);
    }
    member_ignored_by_pragma(method.span, &method.key, pragmas, skip_next, istanbul_compat)
}

/// As [`method_ignored_by_pragma`], for a method, getter or setter of an object
/// literal.
pub fn object_method_ignored_by_pragma(
    method: &ObjectMethodProperty<'_>,
    pragmas: &PragmaMap,
    skip_next: bool,
    istanbul_compat: bool,
) -> bool {
    member_ignored_by_pragma(method.span, &method.key, pragmas, skip_next, istanbul_compat)
}

fn member_ignored_by_pragma(
    member: Span,
    key: &PropertyKey<'_>,
    pragmas: &PragmaMap,
    skip_next: bool,
    istanbul_compat: bool,
) -> bool {
    pragmas.get(member.start) == Some(IgnoreType::Next)
        || (!istanbul_compat && pragmas.get(key.span().start) == Some(IgnoreType::Next))
        || skip_next
}
