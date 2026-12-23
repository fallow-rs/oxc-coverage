//! `fnMap` entry registration for functions, arrows, methods and class
//! members, plus name inheritance for function-valued properties.

use std::mem;

use oxc_ast::ast::*;
use oxc_span::{GetSpan, SPAN, Span};
use oxc_traverse::TraverseCtx;

use super::pragma::IgnoreType;

use super::counters::{CounterKind, build_counter_stmt, dummy_expr, prepend_counter};
use super::coverage_map::is_synthetic_span;
use super::hooks::TransformHooks;
use super::ignore::method_ignored_by_pragma;
use super::names::{callback_argument_name, method_label, property_key_to_name};
use super::{CoverageState, CoverageTransform};

impl<'arena, H: TransformHooks<'arena>> CoverageTransform<'arena, H> {
    /// Register the `fnMap` entry for a function and queue its counter for the
    /// body hook, or record that its subtree is suppressed.
    pub(super) fn register_function_entry(
        &mut self,
        func: &Function<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        if self.reserved_method_fns.last().is_some_and(|(start, _)| *start == func.span.start) {
            self.enter_reserved_method_function();
            return;
        }
        let has_pragma = ctx.state.pragmas.get_for_node(func.span.start) == Some(IgnoreType::Next);
        let ignored_named_function_expression = func.r#type == FunctionType::FunctionExpression
            && func
                .id
                .as_ref()
                .is_some_and(|id| self.options.ignore_class_methods.contains(&id.name.to_string()));
        // Istanbul cascades pragma and `ignoreClassMethods` skips into the body.
        let pragma_skip = has_pragma
            || self.skip_next
            || self.in_ignored_subtree()
            || ignored_named_function_expression;
        self.skip_next = false;
        self.ignored_fn_stack.push(pragma_skip);
        if pragma_skip {
            self.take_inferred_name(func.span.start);
            return;
        }

        // The strip pass lowers an enum or a namespace to an anonymous function
        // expression. The body of such a function has the span of the whole
        // enum or no span. The source has no such function: the body of a
        // source function starts after its parameters.
        if func.r#type == FunctionType::FunctionExpression
            && func.id.is_none()
            && func
                .body
                .as_ref()
                .is_some_and(|body| is_synthetic_span(body.span) || body.span == func.span)
        {
            self.pending_fn_counters.push(None);
            return;
        }

        let name = self.resolve_function_name(func, ctx);
        // istanbul-lib-instrument points `decl` at the identifier itself:
        // `function foo()` gives the `foo` identifier span, and an anonymous
        // `function ()` gives a one-character marker where the name would have
        // been. A method gets its `decl` in `reserve_method_function`.
        let decl_span = func
            .id
            .as_ref()
            .map_or_else(|| Span::new(func.span.start, func.span.start + 1), |id| id.span);
        if let Some(body) = &func.body {
            // Pushed for every function with a body so the stack stays balanced
            // with the body hook's pop; `None` emits no counter.
            let fn_id = self.add_function(name, decl_span, body.span);
            self.pending_fn_counters.push(fn_id);
        }
    }

    /// Enter the value function of a method whose `fnMap` id was reserved when
    /// the method was entered. The method gates (pragma, private key,
    /// `ignoreClassMethods`) already ran, so no gate of the function applies.
    fn enter_reserved_method_function(&mut self) {
        let Some((_, fn_id)) = self.reserved_method_fns.pop() else { return };
        self.skip_next = false;
        self.ignored_fn_stack.push(self.in_ignored_subtree());
        // Balanced with the body hook's pop; `None` emits no counter.
        self.pending_fn_counters.push(fn_id);
    }

    /// Reserve the `fnMap` id of a method or a method-like object property
    /// before the traverse visits its decorators and its key.
    ///
    /// istanbul-lib-instrument registers a `ClassMethod` or an `ObjectMethod`
    /// when Babel enters the method node, so a function in a decorator or in
    /// a computed key gets a higher id. Oxc keeps the function in a separate
    /// `Function` node, which the traverse enters after those children.
    /// `fn_id` is `None` when the method gets no counter.
    fn reserve_method_function(&mut self, value: &Function<'arena>, fn_id: Option<usize>) {
        if value.body.is_some() {
            self.reserved_method_fns.push((value.span.start, fn_id));
        }
    }

    /// Register the `fnMap` entry of a method or a method-like object property
    /// and reserve its id for the value function.
    fn register_method_function(
        &mut self,
        member: Span,
        key: &PropertyKey<'arena>,
        computed: bool,
        label: Option<String>,
        value: &Function<'arena>,
    ) {
        let Some(body) = &value.body else { return };
        let name = match label {
            Some(label) if !self.options.istanbul_compat => label,
            _ => format!("(anonymous_{})", self.function_count),
        };
        let decl = self.method_decl_span(member, key, computed);
        let fn_id = self.add_function(name, decl, body.span);
        self.reserve_method_function(value, fn_id);
    }

    /// Prepend the function counter to a body, if the function was registered.
    /// Returns the registered `fnMap` id when a counter was inserted.
    pub(super) fn insert_function_counter(
        &mut self,
        body: &mut FunctionBody<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) -> Option<usize> {
        if self.in_ignored_subtree() {
            return None;
        }
        // Popped unconditionally to stay balanced with `register_function_entry`;
        // only a registered function (`Some`) gets a counter.
        if let Some(Some(fn_id)) = self.pending_fn_counters.pop() {
            let cov_fn = self.cov_fn;
            let counter = build_counter_stmt(CounterKind::func(cov_fn, fn_id), ctx);
            body.statements.insert(0, counter);
            return Some(fn_id);
        }
        None
    }

    /// Register the `fnMap` entry for an arrow, or record that its subtree is
    /// suppressed.
    pub(super) fn register_arrow_entry(
        &mut self,
        arrow: &ArrowFunctionExpression<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        // Recorded before the pragma gate below, so the push stays balanced
        // with `convert_arrow_expression_body`'s unconditional pop, and for
        // every arrow: an ignored one still has its body wrapped, so it still
        // needs the `return` formed on the way out. A pre-expanded body no
        // longer reads as concise, hence the second half.
        let was_concise =
            arrow.body.is_expression() || self.pre_expanded_arrows.contains(arrow.span.start);
        self.arrow_expression_bodies.push(was_concise);

        let pragma_skip = ctx.state.pragmas.get_for_node(arrow.span.start)
            == Some(IgnoreType::Next)
            || self.skip_next
            || self.in_ignored_subtree();
        // Only pragma-driven skips suppress body statements.
        self.ignored_fn_stack.push(pragma_skip);
        let inferred_name = self.take_inferred_name(arrow.span.start);
        if pragma_skip {
            self.skip_next = false;
            return;
        }

        let name = if self.options.istanbul_compat {
            format!("(anonymous_{})", self.function_count)
        } else {
            inferred_name
                .or_else(|| {
                    self.options
                        .name_callback_arguments
                        .then(|| callback_argument_name(ctx))
                        .flatten()
                })
                .unwrap_or_else(|| format!("(anonymous_{})", self.function_count))
        };
        // `arrow.body.span()` dispatches to the block for `(a) => { .. }` and to
        // the bare expression for `(a) => a * 2`, which is the `loc` istanbul
        // records. A wrapper built by either expansion carries the expression's
        // own span, so it reads the same either way. Both leave out parentheses
        // around the expression, which Babel does not keep.
        let body_span = arrow
            .body
            .as_expression()
            .map_or_else(|| arrow.body.span(), |expr| expr.without_parentheses().span());
        let fn_id =
            self.add_function(name, Span::new(arrow.span.start, arrow.span.start + 1), body_span);

        // The counter needs a block to live in, which a concise arrow only gets
        // once its body is wrapped, so the body hook is what inserts it. Pushed
        // unconditionally to stay balanced with that hook's pop; `None` emits
        // no counter.
        self.pending_fn_counters.push(fn_id);
    }

    /// Turn the expression wrapped in a block by either expansion into a
    /// `return`, so the arrow keeps yielding its value now that its body is a
    /// block holding the coverage counters.
    pub(super) fn convert_arrow_expression_body(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        // Converting the wrapped expression into a `return` has to happen after
        // the body has been traversed: the `ExpressionStatement` is what earns
        // the statement counter, and the `return` replacing it is synthetic.
        let was_expression = self.arrow_expression_bodies.pop().unwrap_or(false);
        if was_expression
            && let Some(block) = arrow.body.as_function_body_mut()
            && !block.statements.is_empty()
        {
            // The wrapped expression is the last statement, not the first:
            // `insert_function_counter` has already prepended `++cov.f[N];`.
            if let Some(Statement::ExpressionStatement(expr_stmt)) = block.statements.last_mut() {
                let dummy = dummy_expr(ctx);
                let expr = mem::replace(&mut expr_stmt.expression, dummy);
                let last_idx = block.statements.len() - 1;
                block.statements[last_idx] = Statement::new_return_statement(SPAN, Some(expr), ctx);
            }
        }
        self.ignored_fn_stack.pop();
    }

    /// Name an anonymous default export `"default"`, per istanbul convention.
    pub(super) fn name_anonymous_default_export(
        &mut self,
        decl: &ExportDefaultDeclaration<'arena>,
    ) {
        // A named function export (`export default function foo`) keeps its
        // declared identifier, because an own name comes first. A class
        // export needs no name: its constructor (if any) takes the name of
        // its key, and a class without a constructor has no `fnMap` entry.
        if self.options.istanbul_compat {
            return;
        }
        match &decl.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(func) => {
                self.inferred_names.insert(func.span.start, "default".to_string());
            }
            kind => {
                if let Some(value) = kind.as_expression() {
                    self.infer_name_for_value(value, Some("default".to_string()));
                }
            }
        }
    }

    /// Register the `fnMap` entry of a method, or record that the method is
    /// suppressed.
    pub(super) fn register_method_definition(
        &mut self,
        method: &MethodDefinition<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        let parent_ignored = self.in_ignored_subtree();
        if method_ignored_by_pragma(
            method,
            &ctx.state.pragmas,
            self.skip_next,
            self.options.istanbul_compat,
        ) {
            self.ignored_prop_stack.push(true);
            self.skip_next = false;
            return;
        }
        self.ignored_prop_stack.push(false);
        if parent_ignored {
            return;
        }
        if matches!(method.key, PropertyKey::PrivateIdentifier(_))
            && !self.options.record_private_methods
        {
            // istanbul-lib-instrument instruments private method bodies for
            // statement coverage but does not surface them in `fnMap`. The V8
            // collect path records them, and continues below.
            self.reserve_method_function(&method.value, None);
            return;
        }
        let name = property_key_to_name(&method.key);
        if self.ignores_method_name(&method.key, name.as_deref()) {
            if let Some(ignored) = self.ignored_prop_stack.last_mut() {
                *ignored = true;
            }
            return;
        }
        let label = name.map(|name| method_label(method.kind, name));
        self.register_method_function(
            method.span,
            &method.key,
            method.computed,
            label,
            &method.value,
        );
    }

    /// Whether `ignore_class_methods` has the method with this key.
    ///
    /// Istanbul compares the `name` of the key node, also of a computed key. A
    /// string, number or template key has no such name. The default profile
    /// compares the static name of the key.
    fn ignores_method_name(&self, key: &PropertyKey<'arena>, static_name: Option<&str>) -> bool {
        let name = if self.options.istanbul_compat {
            match (key, key.as_expression().map(Expression::without_parentheses)) {
                (PropertyKey::StaticIdentifier(id), _) => Some(id.name.as_str()),
                (_, Some(Expression::Identifier(id))) => Some(id.name.as_str()),
                _ => None,
            }
        } else {
            static_name
        };
        name.is_some_and(|name| self.options.ignore_class_methods.iter().any(|it| it == name))
    }

    /// The `decl` of a method or a method-like object property.
    ///
    /// istanbul-lib-instrument has no identifier to point at, so it marks the
    /// first character of the method node, which includes decorators and
    /// modifiers such as `static`, `async`, `get` and `*`. The default profile
    /// uses the whole key instead when it is not computed (`bar` in
    /// `class C { static bar() {} }`).
    fn method_decl_span(&self, method: Span, key: &PropertyKey<'arena>, computed: bool) -> Span {
        if !self.options.istanbul_compat && !computed {
            return key.span();
        }
        Span::new(method.start, method.start.saturating_add(1))
    }

    /// Attach the statement counter for a class property initializer.
    pub(super) fn instrument_property_definition(
        &mut self,
        prop: &mut PropertyDefinition<'arena>,
        ctx: &mut TraverseCtx<'arena, CoverageState>,
    ) {
        let parent_ignored = self.in_ignored_subtree();
        let has_ignore_next =
            ctx.state.pragmas.get(prop.span.start) == Some(IgnoreType::Next) || self.skip_next;
        self.ignored_prop_stack.push(has_ignore_next);
        if has_ignore_next {
            self.skip_next = false;
            return;
        }
        if parent_ignored {
            return;
        }

        // Istanbul gives each class property initializer (`class Foo { x = expr }`)
        // a statement counter, but a `PropertyDefinition` is a class element
        // rather than a `Statement`, so the statement hook never sees it. The
        // initializer is wrapped in place: `x = (++cov.s[N], expr)`.
        let Some(value) = prop.value.as_mut() else { return };
        // Istanbul wraps the value with `replaceWith`, which moves its
        // comments to the wrapper, so a pragma before the value is lost.
        let wrapper = self.pre_expanded_arrows.type_wrapper(value.without_parentheses().span());
        ctx.state.pragmas.consume_value(value, wrapper);
        let span = self.pre_expanded_arrows.source_span(value);
        if is_synthetic_span(span) {
            return;
        }

        if let Some(stmt_id) = self.add_statement(span, &ctx.state.pragmas) {
            prepend_counter(value, CounterKind::stmt(self.cov_fn, stmt_id), ctx);
        }
    }

    /// Carry an object property's key name into its function-valued value, or
    /// record that the property is suppressed.
    pub(super) fn register_object_property(
        &mut self,
        prop: &ObjectProperty<'arena>,
        ctx: &TraverseCtx<'arena, CoverageState>,
    ) {
        if is_synthetic_span(prop.span) {
            self.push_prop_ignore_frame(false);
            return;
        }
        let is_method_like =
            prop.method || matches!(prop.kind, PropertyKind::Get | PropertyKind::Set);
        let is_function_valued = matches!(
            prop.value.get_inner_expression(),
            Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_)
        );
        let has_ignore_next = if self.options.istanbul_compat {
            // Istanbul visits an object method but not a data property, so a
            // pragma at the start of the property ignores only a method. Babel
            // attaches a pragma after a modifier or in a computed key to the
            // key, which istanbul does not visit.
            is_method_like
                && (ctx.state.pragmas.get(prop.span.start) == Some(IgnoreType::Next)
                    || self.skip_next)
        } else {
            // On a method-like property the pragma suppresses the method, on a
            // plain data property it suppresses the value. A function-valued
            // data property is left to the inner function/arrow hook, which
            // consumes `skip_next` itself.
            let key_has_ignore_next = ctx.state.pragmas.get(prop.span.start)
                == Some(IgnoreType::Next)
                || ctx.state.pragmas.get(prop.key.span().start) == Some(IgnoreType::Next)
                || self.skip_next;
            key_has_ignore_next && (is_method_like || !is_function_valued)
        };
        self.push_prop_ignore_frame(has_ignore_next);

        if has_ignore_next || self.in_ignored_subtree() || !(is_method_like || is_function_valued) {
            return;
        }
        // Name the function after the property key so `fnMap[N].name` reads
        // as the source does instead of `(anonymous_N)`. Covers shorthand
        // methods, accessors and function-valued properties.
        let label = property_key_to_name(&prop.key).map(|base| match prop.kind {
            PropertyKind::Get => format!("get {base}"),
            PropertyKind::Set => format!("set {base}"),
            PropertyKind::Init => base,
        });
        if is_method_like && let Expression::FunctionExpression(value) = &prop.value {
            self.register_method_function(prop.span, &prop.key, prop.computed, label, value);
        } else {
            self.infer_name_for_value(&prop.value, label);
        }
    }
}
