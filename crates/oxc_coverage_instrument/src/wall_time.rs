//! Opt-in per-function wall-time instrumentation keyed by `fnMap` id.
//!
//! Each wrapped synchronous function body becomes:
//!
//! ```js
//! function f() {
//!   ++cov_x().f[0];
//!   let cov_x_t = cov_x_cd ? (--cov_x_cd[0] > 0 ? -1 : cov_x_ts(0)) : -1;
//!   try { /* original statements */ } finally { cov_x_t < 0 || cov_x_te(0, cov_x_t); }
//! }
//! ```
//!
//! Unsampled calls take the inline countdown fast path with no clock read, no
//! helper call, and no closure or object allocation. Checking `cov_x_cd` keeps
//! hoisted functions safe when an ES module import cycle invokes them before
//! the module body initializes the timing state.
//!
//! Sampled synchronous calls push onto a shared per-realm active-frame stack on
//! `globalThis.__fallow_wall_time__` so nested instrumented calls (within the
//! same file or across files) subtract child time from the parent's `selfMs`.
//!
//! Wrapped `async` functions use a per-call state object (allocated only on
//! sampled calls) and pause/resume around every `await` so awaited idle time
//! leaves the sync stack clean and does not pollute `selfMs` or interfere with
//! concurrent async calls. Returns of a Promise or thenable outside a user
//! `try` are awaited when sampled so total wall time covers settlement without
//! altering resolution values, rejection reasons, or unhandled-rejection
//! tracking. Inside a user `try`, or in a non-async function returning a
//! `Promise`, a settlement listener records total wall time without entering
//! the user's `catch` or delaying the user's `finally`.
//!
//! Generators (`function*`, `async function*`) are never wrapped because their
//! bodies suspend at `yield` and may never reach `finally`. Bodies with
//! top-level function declarations that collide with a parameter, a `var`, or
//! another function declaration are also skipped because moving them into the
//! `try` block would change their scoping semantics.

use std::fmt::Write;
use std::mem;

use oxc_allocator::{Allocator, CloneIn, Vec as ArenaVec};
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, VisitMut, walk_mut};
use oxc_coverage_transform::CoverageState;
use oxc_parser::Parser;
use oxc_span::{SPAN, SourceType, Span};
use oxc_syntax::number::NumberBase;
use oxc_syntax::operator::{
    AssignmentOperator, BinaryOperator, LogicalOperator, UnaryOperator, UpdateOperator,
};
use oxc_syntax::scope::ScopeFlags;
use oxc_traverse::{Ancestor, TraverseCtx};

use crate::instrument::{InstrumentError, InstrumentOptions};

/// Global variable name used to store per-file wall-time aggregates.
pub const WALL_TIME_VARIABLE: &str = "__fallow_wall_time__";

/// Options for opt-in per-function wall-time instrumentation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallTimeOptions {
    /// Fraction of calls sampled per function, in `(0.0, 1.0]`.
    ///
    /// Defaults to `0.01` (1 in 100 calls). Set to `1.0` to sample every call.
    pub sample_rate: f64,
}

impl WallTimeOptions {
    /// Default sampling rate (1 in 100 calls).
    pub const DEFAULT_SAMPLE_RATE: f64 = 0.01;

    /// Create wall-time options with an explicit per-call sample rate.
    #[must_use]
    pub const fn new(sample_rate: f64) -> Self {
        Self { sample_rate }
    }

    /// Validate `sample_rate` and convert it to an integer stride in
    /// `1..=i32::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`InstrumentError::InvalidWallTimeSampleRate`] when
    /// `sample_rate` is not finite, outside `(0.0, 1.0]`, or smaller than
    /// `1 / i32::MAX`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "stride is validated finite and within 1.0..=f64::from(i32::MAX)"
    )]
    fn validated_sample_every(self) -> Result<u32, InstrumentError> {
        let rate = self.sample_rate;
        if !rate.is_finite() || rate <= 0.0 || rate > 1.0 {
            return Err(InstrumentError::InvalidWallTimeSampleRate(rate));
        }
        let max_stride = f64::from(i32::MAX);
        let stride = (1.0 / rate).round();
        if !stride.is_finite() || stride < 1.0 || stride > max_stride {
            return Err(InstrumentError::InvalidWallTimeSampleRate(rate));
        }
        Ok(stride as u32)
    }
}

impl Default for WallTimeOptions {
    fn default() -> Self {
        Self { sample_rate: Self::DEFAULT_SAMPLE_RATE }
    }
}

/// Binding suffixes appended to `cov_fn_name` by the wall-time helpers.
const WALL_TIME_BINDING_SUFFIXES: [&str; 22] = [
    "_wt", "_st", "_now", "_P", "_push", "_pop", "_clz", "_rec", "_ts", "_te", "_tr", "_as", "_ap",
    "_ar", "_ac", "_ae", "_atr", "_isp", "_cd", "_i", "_t", "_r",
];

/// The wall-time part of the transform hooks: it wraps each eligible function
/// body once the kernel has placed the function counter.
///
/// `wall_time_disabled.rs` defines the same type with empty methods for a
/// build without the `wall-time` feature.
pub struct WallTimePass<'a> {
    /// The helper names. `None` when the caller did not ask for wall-time
    /// wrappers.
    names: Option<WallTimeNames<'a>>,
    /// The function id of each function body the traverse is in. `None` for a
    /// function with no counter.
    frames: Vec<Option<usize>>,
    /// The function id of each arrow whose body the traverse left but whose
    /// concise body is not yet a `return`.
    pending_arrows: Vec<Option<usize>>,
}

impl<'a> WallTimePass<'a> {
    pub fn new(allocator: &'a Allocator, cov_fn_name: &str, enabled: bool) -> Self {
        Self {
            names: enabled.then(|| WallTimeNames::new(allocator, cov_fn_name)),
            frames: Vec::new(),
            pending_arrows: Vec::new(),
        }
    }

    pub fn enter_function_body(&mut self, function_id: Option<usize>) {
        if self.names.is_some() {
            self.frames.push(function_id);
        }
    }

    pub fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let Some(names) = self.names else { return };
        let fn_id = self.frames.pop().flatten();
        match ctx.parent() {
            // The wrap of an arrow waits until the kernel has turned a
            // concise body into a `return`. The push is unconditional, so it
            // stays balanced with the pop on the way out of the arrow.
            Ancestor::ArrowFunctionExpressionBody(_) => self.pending_arrows.push(fn_id),
            Ancestor::FunctionBody(func) if !*func.generator() => {
                if let Some(fn_id) = fn_id
                    && can_wrap_body(func.params(), body)
                {
                    let timed = TimedBody { fn_id, leading: 1, is_async: *func.r#async() };
                    wrap_body_with_wall_time(body, timed, names, ctx);
                }
            }
            _ => {}
        }
    }

    pub fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if let Some(names) = self.names
            && let Some(fn_id) = self.pending_arrows.pop().flatten()
            && let Some(body) = arrow.body.as_function_body_mut()
            && can_wrap_body(&arrow.params, body)
        {
            let timed = TimedBody { fn_id, leading: 1, is_async: arrow.r#async };
            wrap_body_with_wall_time(body, timed, names, ctx);
        }
    }
}

/// The values of the coverage setup that the wall-time helpers name.
#[derive(Clone, Copy)]
pub struct HelperSite<'s> {
    /// The file path, matching `globalThis.__coverage__[path].path`.
    pub path: &'s str,
    /// The coverage map hash, matching `globalThis.__coverage__[path].hash`.
    pub coverage_hash: &'s str,
    /// Per-file coverage function name; wall-time helper names derive from it.
    pub cov_fn_name: &'s str,
    /// Number of `fnMap` entries (size of the countdown array).
    pub function_count: usize,
}

/// The wall-time entry points of `instrument.rs`. `wall_time_disabled.rs` has
/// a no-op counterpart of each.
pub mod hooks {
    use oxc_allocator::Allocator;
    use oxc_ast::ast::Program;

    use super::{
        HelperSite, InstrumentError, InstrumentOptions, WALL_TIME_BINDING_SUFFIXES,
        WallTimeHelperInputs, insert_wall_time_helpers,
    };

    /// Reject an invalid [`InstrumentOptions::wall_time`] sample rate.
    pub fn validate_options(options: &InstrumentOptions) -> Result<(), InstrumentError> {
        if let Some(wall_time) = options.wall_time {
            let _ = wall_time.validated_sample_every()?;
        }
        Ok(())
    }

    /// Whether the transform wraps function bodies.
    pub const fn is_enabled(options: &InstrumentOptions) -> bool {
        options.wall_time.is_some()
    }

    /// Helper suffixes that the coverage function name must not collide with.
    pub const fn reserved_binding_suffixes(options: &InstrumentOptions) -> &'static [&'static str] {
        if options.wall_time.is_some() { &WALL_TIME_BINDING_SUFFIXES } else { &[] }
    }

    /// Insert the wall-time helpers into `program.body` at `index` when
    /// [`InstrumentOptions::wall_time`] is set.
    ///
    /// Returns `true` when the option is set. The caller then has a program
    /// whose semantic data does not describe the wrappers and the helpers.
    pub fn insert_helpers<'a>(
        allocator: &'a Allocator,
        program: &mut Program<'a>,
        index: usize,
        options: &InstrumentOptions,
        site: &HelperSite<'_>,
    ) -> Result<bool, InstrumentError> {
        let Some(wall_time) = options.wall_time else { return Ok(false) };
        let sample_every = wall_time.validated_sample_every()?;
        insert_wall_time_helpers(
            allocator,
            program,
            index,
            &WallTimeHelperInputs { site: *site, sample_every },
        );
        Ok(true)
    }
}

/// Numeric literal for a function id. Ids are bounded by the number of AST
/// nodes in one file, so the saturating narrowing is unreachable.
fn index_literal<'a>(ctx: &TraverseCtx<'a, CoverageState>, index: usize) -> Expression<'a> {
    let index = f64::from(u32::try_from(index).unwrap_or(u32::MAX));
    Expression::new_numeric_literal(SPAN, index, None, NumberBase::Decimal, ctx)
}

/// Placeholder expression for `mem::replace`, never reachable in the output.
fn dummy_expr<'a>(ctx: &TraverseCtx<'a, CoverageState>) -> Expression<'a> {
    Expression::new_numeric_literal(SPAN, 0.0, None, NumberBase::Decimal, ctx)
}

/// Arena-interned names of the wall-time helpers of one file.
#[derive(Clone, Copy)]
struct WallTimeNames<'a> {
    /// `${cov_fn_name}_cd`: per-function `Int32Array` countdown.
    countdown: &'a str,
    /// `${cov_fn_name}_ts`: sync sample entry.
    sync_start: &'a str,
    /// `${cov_fn_name}_te`: sync sample exit.
    sync_end: &'a str,
    /// `${cov_fn_name}_tr`: sync return of a `Promise`.
    sync_settle: &'a str,
    /// `${cov_fn_name}_as`: async sample entry.
    async_start: &'a str,
    /// `${cov_fn_name}_ap`: async pause before `await`.
    async_pause: &'a str,
    /// `${cov_fn_name}_ar`: async resume after `await`.
    async_resume: &'a str,
    /// `${cov_fn_name}_ac`: async resume in `catch` / `finally`.
    async_catch_resume: &'a str,
    /// `${cov_fn_name}_ae`: async sample exit.
    async_end: &'a str,
    /// `${cov_fn_name}_atr`: async return inside a user `try`.
    async_try_settle: &'a str,
    /// `${cov_fn_name}_isp`: thenable predicate for async returns.
    is_thenable: &'a str,
    /// `${cov_fn_name}_t`: per-call timing local.
    local: &'a str,
    /// `${cov_fn_name}_r`: block-scoped return-value local.
    ret_local: &'a str,
}

impl<'a> WallTimeNames<'a> {
    fn new(allocator: &'a Allocator, cov_fn_name: &str) -> Self {
        Self {
            countdown: allocator.alloc_str(&format!("{cov_fn_name}_cd")),
            sync_start: allocator.alloc_str(&format!("{cov_fn_name}_ts")),
            sync_end: allocator.alloc_str(&format!("{cov_fn_name}_te")),
            sync_settle: allocator.alloc_str(&format!("{cov_fn_name}_tr")),
            async_start: allocator.alloc_str(&format!("{cov_fn_name}_as")),
            async_pause: allocator.alloc_str(&format!("{cov_fn_name}_ap")),
            async_resume: allocator.alloc_str(&format!("{cov_fn_name}_ar")),
            async_catch_resume: allocator.alloc_str(&format!("{cov_fn_name}_ac")),
            async_end: allocator.alloc_str(&format!("{cov_fn_name}_ae")),
            async_try_settle: allocator.alloc_str(&format!("{cov_fn_name}_atr")),
            is_thenable: allocator.alloc_str(&format!("{cov_fn_name}_isp")),
            local: allocator.alloc_str(&format!("{cov_fn_name}_t")),
            ret_local: allocator.alloc_str(&format!("{cov_fn_name}_r")),
        }
    }
}

/// The body to wrap with wall-time instrumentation.
#[derive(Clone, Copy)]
struct TimedBody {
    /// The `fnMap` id of the function.
    fn_id: usize,
    /// Number of leading statements to keep outside the `try` (the function counter).
    leading: usize,
    /// Whether the function is `async`.
    is_async: bool,
}

/// Wrap `body` in `try { .. } finally { .. }` with inline sampling and
/// self/total wall-time tracking.
fn wrap_body_with_wall_time<'a>(
    body: &mut FunctionBody<'a>,
    timed: TimedBody,
    names: WallTimeNames<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) {
    let TimedBody { fn_id, leading, is_async } = timed;
    let leading = leading.min(body.statements.len());

    let track_self =
        if is_async { !has_implicit_async_suspension(&body.statements[leading..]) } else { true };

    if is_async {
        let mut rewriter =
            AsyncBodyRewriter { fn_id, track_self, try_depth: 0, finally_depth: 0, names, ctx };
        for stmt in body.statements.iter_mut().skip(leading) {
            rewriter.visit_statement(stmt);
        }
    } else {
        let mut rewriter = SyncBodyRewriter { fn_id, finally_depth: 0, names, ctx };
        for stmt in body.statements.iter_mut().skip(leading) {
            rewriter.visit_statement(stmt);
        }
    }

    let mut outer = ArenaVec::new_in(ctx);
    let mut inner = ArenaVec::new_in(ctx);
    for (index, stmt) in body.statements.drain(..).enumerate() {
        if index < leading {
            outer.push(stmt);
        } else {
            inner.push(stmt);
        }
    }

    let start_expr = if is_async {
        async_start_expression(fn_id, track_self, names, ctx)
    } else {
        sync_start_expression(fn_id, names, ctx)
    };
    let declarator = VariableDeclarator::new(
        SPAN,
        BindingPattern::new_binding_identifier(SPAN, names.local, ctx),
        None,
        Some(start_expr),
        false,
        ctx,
    );
    outer.push(Statement::new_variable_declaration(
        SPAN,
        VariableDeclarationKind::Let,
        vec_of(ctx, [declarator]),
        false,
        ctx,
    ));

    let end_expr = if is_async {
        async_end_expression(fn_id, names, ctx)
    } else {
        sync_end_expression(fn_id, names, ctx)
    };
    let end_stmt = Statement::new_expression_statement(SPAN, end_expr, ctx);

    let try_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    let finally_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    let block = BlockStatement::boxed_with_scope_id(SPAN, inner, try_scope, ctx);
    let finalizer =
        BlockStatement::boxed_with_scope_id(SPAN, vec_of(ctx, [end_stmt]), finally_scope, ctx);
    outer.push(Statement::new_try_statement(SPAN, block, None, Some(finalizer), ctx));
    body.statements = outer;
}

/// Whether [`wrap_body_with_wall_time`] preserves the scoping semantics of `body`.
///
/// Returns `false` when a top-level function declaration in `body` shares a
/// name with a parameter, a `var` binding in the body, another top-level
/// function declaration, or a nested block function declaration (sloppy Annex B
/// hoisting), or when the body also contains a direct `eval(...)` call. Inside
/// a `try` block those declarations become block-scoped and would change
/// runtime bindings or fail strict-mode parsing.
fn can_wrap_body<'a>(params: &FormalParameters<'a>, body: &FunctionBody<'a>) -> bool {
    let functions = body_function_names(&body.statements);
    if functions.is_empty() {
        return true;
    }
    let mut scanner = BodyScopeScanner::default();
    for pattern in params.iter_bindings() {
        scanner.add_binding(pattern);
    }
    scanner.scan_top_level(&body.statements);
    if scanner.has_direct_eval {
        return false;
    }
    let mut seen: Vec<Ident<'a>> = Vec::with_capacity(functions.len());
    for name in functions {
        if seen.contains(&name)
            || scanner.var_and_param_names.contains(&name)
            || scanner.nested_block_fn_names.contains(&name)
        {
            return false;
        }
        seen.push(name);
    }
    true
}

/// Names of top-level function declarations in `statements`.
fn body_function_names<'a>(statements: &[Statement<'a>]) -> Vec<Ident<'a>> {
    let mut names = Vec::new();
    for stmt in statements {
        let mut stmt = stmt;
        while let Statement::LabeledStatement(labeled) = stmt {
            stmt = &labeled.body;
        }
        if let Statement::FunctionDeclaration(func) = stmt
            && func.body.is_some()
            && let Some(id) = &func.id
        {
            names.push(id.name);
        }
    }
    names
}

/// Scans one function body (ignoring nested functions and classes) for `var`
/// bindings, nested block-scoped function declarations, and direct `eval` calls.
#[derive(Default)]
struct BodyScopeScanner<'a> {
    var_and_param_names: Vec<Ident<'a>>,
    nested_block_fn_names: Vec<Ident<'a>>,
    has_direct_eval: bool,
    depth: usize,
}

impl<'a> BodyScopeScanner<'a> {
    fn add_binding(&mut self, pattern: &BindingPattern<'a>) {
        self.var_and_param_names
            .extend(pattern.get_binding_identifiers().into_iter().map(|id| id.name));
    }

    fn scan_top_level(&mut self, statements: &[Statement<'a>]) {
        for stmt in statements {
            self.visit_statement(stmt);
        }
    }
}

impl<'a> Visit<'a> for BodyScopeScanner<'a> {
    fn visit_function(&mut self, it: &Function<'a>, _flags: ScopeFlags) {
        if self.depth > 0
            && it.r#type == FunctionType::FunctionDeclaration
            && it.body.is_some()
            && let Some(id) = &it.id
        {
            self.nested_block_fn_names.push(id.name);
        }
    }

    fn visit_arrow_function_expression(&mut self, _it: &ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, _it: &Class<'a>) {}

    fn visit_block_statement(&mut self, it: &BlockStatement<'a>) {
        self.depth += 1;
        oxc_ast_visit::walk::walk_block_statement(self, it);
        self.depth -= 1;
    }

    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        self.depth += 1;
        oxc_ast_visit::walk::walk_switch_statement(self, it);
        self.depth -= 1;
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Expression::Identifier(ident) = it.callee.without_parentheses()
            && ident.name == "eval"
        {
            self.has_direct_eval = true;
        }
        oxc_ast_visit::walk::walk_call_expression(self, it);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        if it.kind == VariableDeclarationKind::Var {
            for declarator in &it.declarations {
                self.add_binding(&declarator.id);
            }
        }
        oxc_ast_visit::walk::walk_variable_declaration(self, it);
    }
}

/// Whether `statements` contain `for await` or `await using` at the current
/// function level (excluding nested functions and classes).
fn has_implicit_async_suspension(statements: &[Statement<'_>]) -> bool {
    let mut finder = ImplicitAsyncSuspensionFinder { found: false };
    for stmt in statements {
        finder.visit_statement(stmt);
        if finder.found {
            break;
        }
    }
    finder.found
}

struct ImplicitAsyncSuspensionFinder {
    found: bool,
}

impl<'a> Visit<'a> for ImplicitAsyncSuspensionFinder {
    fn visit_function(&mut self, _it: &Function<'a>, _flags: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _it: &ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, _it: &Class<'a>) {}

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        if it.r#await {
            self.found = true;
            return;
        }
        oxc_ast_visit::walk::walk_for_of_statement(self, it);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        if it.kind == VariableDeclarationKind::AwaitUsing {
            self.found = true;
            return;
        }
        oxc_ast_visit::walk::walk_variable_declaration(self, it);
    }
}

/// True when `expr` statically cannot evaluate to a `Promise` (or, when
/// `is_async` is true, a thenable).
fn cannot_be_promise(expr: &Expression<'_>, is_async: bool) -> bool {
    match expr.without_parentheses() {
        Expression::NumericLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::TemplateLiteral(_)
        | Expression::BinaryExpression(_)
        | Expression::UnaryExpression(_)
        | Expression::UpdateExpression(_)
        | Expression::ArrayExpression(_)
        | Expression::ArrowFunctionExpression(_)
        | Expression::FunctionExpression(_)
        | Expression::ClassExpression(_) => true,
        // A plain object literal is never `instanceof Promise`, though it can
        // define a `then` method and act as a thenable in an `async` function.
        Expression::ObjectExpression(_) => !is_async,
        // `await` unwraps any Promise or thenable.
        Expression::AwaitExpression(_) => is_async,
        _ => false,
    }
}

/// `cd ? (--cd[id] > 0 ? -1 : ts(id)) : -1`.
fn sync_start_expression<'a>(
    fn_id: usize,
    names: WallTimeNames<'a>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let slot = MemberExpression::new_computed_member_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.countdown, ctx),
        index_literal(ctx, fn_id),
        false,
        ctx,
    );
    let decrement = Expression::new_update_expression(
        SPAN,
        UpdateOperator::Decrement,
        true,
        SimpleAssignmentTarget::from(slot),
        ctx,
    );
    let test = Expression::new_binary_expression(
        SPAN,
        decrement,
        BinaryOperator::GreaterThan,
        index_literal(ctx, 0),
        ctx,
    );
    let start = call(names.sync_start, vec_of(ctx, [index_literal(ctx, fn_id)]), ctx);
    let inner = Expression::new_conditional_expression(SPAN, test, minus_one(ctx), start, ctx);
    Expression::new_conditional_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.countdown, ctx),
        inner,
        minus_one(ctx),
        ctx,
    )
}

/// `t < 0 || te(id, t)`.
fn sync_end_expression<'a>(
    fn_id: usize,
    names: WallTimeNames<'a>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let test = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::LessThan,
        index_literal(ctx, 0),
        ctx,
    );
    let end = call(
        names.sync_end,
        vec_of(
            ctx,
            [index_literal(ctx, fn_id), Expression::new_identifier(SPAN, names.local, ctx)],
        ),
        ctx,
    );
    Expression::new_logical_expression(SPAN, test, LogicalOperator::Or, end, ctx)
}

/// `cd ? (--cd[id] > 0 ? null : as(id, trackSelf)) : null`.
fn async_start_expression<'a>(
    fn_id: usize,
    track_self: bool,
    names: WallTimeNames<'a>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let slot = MemberExpression::new_computed_member_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.countdown, ctx),
        index_literal(ctx, fn_id),
        false,
        ctx,
    );
    let decrement = Expression::new_update_expression(
        SPAN,
        UpdateOperator::Decrement,
        true,
        SimpleAssignmentTarget::from(slot),
        ctx,
    );
    let test = Expression::new_binary_expression(
        SPAN,
        decrement,
        BinaryOperator::GreaterThan,
        index_literal(ctx, 0),
        ctx,
    );
    let start = call(
        names.async_start,
        vec_of(ctx, [index_literal(ctx, fn_id), index_literal(ctx, usize::from(track_self))]),
        ctx,
    );
    let inner = Expression::new_conditional_expression(
        SPAN,
        test,
        Expression::new_null_literal(SPAN, ctx),
        start,
        ctx,
    );
    Expression::new_conditional_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.countdown, ctx),
        inner,
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    )
}

/// `t === null || ae(id, t)`.
fn async_end_expression<'a>(
    fn_id: usize,
    names: WallTimeNames<'a>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let test = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::StrictEquality,
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    );
    let end = call(
        names.async_end,
        vec_of(
            ctx,
            [index_literal(ctx, fn_id), Expression::new_identifier(SPAN, names.local, ctx)],
        ),
        ctx,
    );
    Expression::new_logical_expression(SPAN, test, LogicalOperator::Or, end, ctx)
}

/// Rewrite `return expr` statements in a synchronous function body (outside any
/// user `try ... finally`) that might return a native `Promise`, so sampled
/// calls measure until settlement without altering unhandled-rejection behavior.
struct SyncBodyRewriter<'c, 'a> {
    fn_id: usize,
    finally_depth: usize,
    names: WallTimeNames<'a>,
    ctx: &'c mut TraverseCtx<'a, CoverageState>,
}

impl<'a> VisitMut<'a> for SyncBodyRewriter<'_, 'a> {
    fn visit_function(&mut self, _it: &mut Function<'a>, _flags: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _it: &mut ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, _it: &mut Class<'a>) {}

    fn visit_try_statement(&mut self, it: &mut TryStatement<'a>) {
        let has_finalizer = it.finalizer.is_some();
        if has_finalizer {
            self.finally_depth += 1;
        }
        self.visit_block_statement(&mut it.block);
        if let Some(handler) = &mut it.handler {
            walk_mut::walk_catch_clause(self, handler);
        }
        if has_finalizer {
            self.finally_depth -= 1;
        }
        if let Some(finalizer) = &mut it.finalizer {
            self.visit_block_statement(finalizer);
        }
    }

    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if let Statement::ReturnStatement(ret) = it {
            if self.finally_depth > 0
                || ret.argument.as_ref().is_none_or(|arg| cannot_be_promise(arg, false))
            {
                return;
            }
            if let Some(arg) = ret.argument.take() {
                *it = build_sync_promise_return_stmt(self.fn_id, arg, self.names, self.ctx);
            }
            return;
        }
        walk_mut::walk_statement(self, it);
    }
}

/// Build for `return expr` in a sync function (when `finally_depth == 0`):
/// - For `this` (always side-effect-free):
///   `return cov_t < 0 ? this : cov_tr(id, cov_t, this, cov_t = -1);`
/// - For any other expression (evaluated strictly once):
///   `{ let cov_r = expr; return cov_t < 0 ? cov_r : cov_tr(id, cov_t, cov_r, cov_t = -1); }`
fn build_sync_promise_return_stmt<'a>(
    fn_id: usize,
    arg: Expression<'a>,
    names: WallTimeNames<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let unsampled = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::LessThan,
        index_literal(ctx, 0),
        ctx,
    );
    let clear = Expression::new_assignment_expression(
        SPAN,
        AssignmentOperator::Assign,
        AssignmentTarget::new_assignment_target_identifier(SPAN, names.local, ctx),
        minus_one(ctx),
        ctx,
    );

    if matches!(arg, Expression::ThisExpression(_)) {
        let settle_call = call(
            names.sync_settle,
            vec_of(
                ctx,
                [
                    index_literal(ctx, fn_id),
                    Expression::new_identifier(SPAN, names.local, ctx),
                    Expression::new_this_expression(SPAN, ctx),
                    clear,
                ],
            ),
            ctx,
        );
        let cond = Expression::new_conditional_expression(
            SPAN,
            unsampled,
            Expression::new_this_expression(SPAN, ctx),
            settle_call,
            ctx,
        );
        return Statement::new_return_statement(SPAN, Some(cond), ctx);
    }

    let decl = VariableDeclarator::new(
        SPAN,
        BindingPattern::new_binding_identifier(SPAN, names.ret_local, ctx),
        None,
        Some(arg),
        false,
        ctx,
    );
    let let_stmt = Statement::new_variable_declaration(
        SPAN,
        VariableDeclarationKind::Let,
        vec_of(ctx, [decl]),
        false,
        ctx,
    );
    let settle_call = call(
        names.sync_settle,
        vec_of(
            ctx,
            [
                index_literal(ctx, fn_id),
                Expression::new_identifier(SPAN, names.local, ctx),
                Expression::new_identifier(SPAN, names.ret_local, ctx),
                clear,
            ],
        ),
        ctx,
    );
    let cond = Expression::new_conditional_expression(
        SPAN,
        unsampled,
        Expression::new_identifier(SPAN, names.ret_local, ctx),
        settle_call,
        ctx,
    );
    let ret_stmt = Statement::new_return_statement(SPAN, Some(cond), ctx);
    let block_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    Statement::new_block_statement_with_scope_id(
        SPAN,
        vec_of(ctx, [let_stmt, ret_stmt]),
        block_scope,
        ctx,
    )
}

/// Rewrite `await`, `return`, `catch`, and `finally` inside an `async` body
/// (without descending into nested function bodies or class member bodies).
struct AsyncBodyRewriter<'c, 'a> {
    fn_id: usize,
    track_self: bool,
    try_depth: usize,
    finally_depth: usize,
    names: WallTimeNames<'a>,
    ctx: &'c mut TraverseCtx<'a, CoverageState>,
}

impl<'a> VisitMut<'a> for AsyncBodyRewriter<'_, 'a> {
    fn visit_function(&mut self, _it: &mut Function<'a>, _flags: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _it: &mut ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, it: &mut Class<'a>) {
        // Class decorators, `extends` heritage, member decorators, and computed
        // member keys evaluate in the enclosing async function, so any `await`
        // there must pause and resume this function's frame. Method bodies,
        // field initializers, and static blocks execute in their own scopes.
        for decorator in &mut it.decorators {
            self.visit_expression(&mut decorator.expression);
        }
        if let Some(heritage) = &mut it.heritage {
            self.visit_class_heritage(heritage);
        }
        for element in &mut it.body.body {
            match element {
                ClassElement::MethodDefinition(method) => {
                    for decorator in &mut method.decorators {
                        self.visit_expression(&mut decorator.expression);
                    }
                    if method.computed {
                        self.visit_property_key(&mut method.key);
                    }
                }
                ClassElement::PropertyDefinition(prop) => {
                    for decorator in &mut prop.decorators {
                        self.visit_expression(&mut decorator.expression);
                    }
                    if prop.computed {
                        self.visit_property_key(&mut prop.key);
                    }
                }
                ClassElement::AccessorProperty(prop) => {
                    for decorator in &mut prop.decorators {
                        self.visit_expression(&mut decorator.expression);
                    }
                    if prop.computed {
                        self.visit_property_key(&mut prop.key);
                    }
                }
                ClassElement::StaticBlock(_) | ClassElement::TSIndexSignature(_) => {}
            }
        }
    }

    fn visit_try_statement(&mut self, it: &mut TryStatement<'a>) {
        let has_finalizer = it.finalizer.is_some();
        self.try_depth += 1;
        if has_finalizer {
            self.finally_depth += 1;
        }
        self.visit_block_statement(&mut it.block);
        self.try_depth -= 1;

        if let Some(handler) = &mut it.handler {
            if has_finalizer {
                self.try_depth += 1;
            }
            walk_mut::walk_catch_clause(self, handler);
            if has_finalizer {
                self.try_depth -= 1;
            }
            if self.track_self {
                let resume = build_async_catch_resume_stmt(self.names, self.ctx);
                handler.body.body.insert(0, resume);
            }
        }
        if has_finalizer {
            self.finally_depth -= 1;
        }

        if let Some(finalizer) = &mut it.finalizer {
            self.visit_block_statement(finalizer);
            if self.track_self {
                let resume = build_async_catch_resume_stmt(self.names, self.ctx);
                finalizer.body.insert(0, resume);
            }
        }
    }

    fn visit_expression(&mut self, it: &mut Expression<'a>) {
        if self.track_self && matches!(it, Expression::AwaitExpression(_)) {
            walk_mut::walk_expression(self, it);
            let orig = mem::replace(it, dummy_expr(self.ctx));
            if let Expression::AwaitExpression(mut await_expr) = orig {
                let arg = mem::replace(&mut await_expr.argument, dummy_expr(self.ctx));
                let paused = call(
                    self.names.async_pause,
                    vec_of(
                        self.ctx,
                        [Expression::new_identifier(SPAN, self.names.local, self.ctx), arg],
                    ),
                    self.ctx,
                );
                await_expr.argument = paused;
                *it = call(
                    self.names.async_resume,
                    vec_of(
                        self.ctx,
                        [
                            Expression::new_identifier(SPAN, self.names.local, self.ctx),
                            Expression::AwaitExpression(await_expr),
                        ],
                    ),
                    self.ctx,
                );
            }
            return;
        }
        walk_mut::walk_expression(self, it);
    }

    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if let Statement::ReturnStatement(ret) = it {
            let skip_wrap = self.finally_depth > 0
                || ret.argument.as_ref().is_none_or(|arg| cannot_be_promise(arg, true));
            if let Some(arg) = &mut ret.argument {
                self.visit_expression(arg);
            }
            if skip_wrap {
                return;
            }
            if let Some(arg) = ret.argument.take() {
                *it = if self.try_depth == 0 {
                    build_async_await_return_block(arg, self.names, self.ctx)
                } else {
                    build_async_try_return_block(self.fn_id, arg, self.names, self.ctx)
                };
            }
            return;
        }
        walk_mut::walk_statement(self, it);
    }
}

/// `if (cov_t !== null) cov_ac(cov_t);`
fn build_async_catch_resume_stmt<'a>(
    names: WallTimeNames<'a>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let cond = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::StrictInequality,
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    );
    let resume = Statement::new_expression_statement(
        SPAN,
        call(
            names.async_catch_resume,
            vec_of(ctx, [Expression::new_identifier(SPAN, names.local, ctx)]),
            ctx,
        ),
        ctx,
    );
    Statement::new_if_statement(SPAN, cond, resume, None, ctx)
}

/// Build for `return expr` outside a user `try` in an `async` function:
/// ```js
/// {
///   let cov_r = arg;
///   if (cov_t !== null && cov_isp(cov_r)) {
///     return await cov_ap(cov_t, cov_r);
///   }
///   return cov_r;
/// }
/// ```
fn build_async_await_return_block<'a>(
    arg: Expression<'a>,
    names: WallTimeNames<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let decl = VariableDeclarator::new(
        SPAN,
        BindingPattern::new_binding_identifier(SPAN, names.ret_local, ctx),
        None,
        Some(arg),
        false,
        ctx,
    );
    let let_stmt = Statement::new_variable_declaration(
        SPAN,
        VariableDeclarationKind::Let,
        vec_of(ctx, [decl]),
        false,
        ctx,
    );

    let is_sampled = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::StrictInequality,
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    );
    let is_thenable = call(
        names.is_thenable,
        vec_of(ctx, [Expression::new_identifier(SPAN, names.ret_local, ctx)]),
        ctx,
    );
    let cond = Expression::new_logical_expression(
        SPAN,
        is_sampled,
        LogicalOperator::And,
        is_thenable,
        ctx,
    );

    let paused = call(
        names.async_pause,
        vec_of(
            ctx,
            [
                Expression::new_identifier(SPAN, names.local, ctx),
                Expression::new_identifier(SPAN, names.ret_local, ctx),
            ],
        ),
        ctx,
    );
    let await_return = Statement::new_return_statement(
        SPAN,
        Some(Expression::new_await_expression(SPAN, paused, ctx)),
        ctx,
    );
    let if_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    let consequent = Statement::new_block_statement_with_scope_id(
        SPAN,
        vec_of(ctx, [await_return]),
        if_scope,
        ctx,
    );
    let if_stmt = Statement::new_if_statement(SPAN, cond, consequent, None, ctx);

    let return_stmt = Statement::new_return_statement(
        SPAN,
        Some(Expression::new_identifier(SPAN, names.ret_local, ctx)),
        ctx,
    );

    let block_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    Statement::new_block_statement_with_scope_id(
        SPAN,
        vec_of(ctx, [let_stmt, if_stmt, return_stmt]),
        block_scope,
        ctx,
    )
}

/// Build for `return expr` inside a user `try ... catch` (without `finally`)
/// in an `async` function:
/// ```js
/// {
///   let cov_r = arg;
///   return cov_t === null ? cov_r : cov_atr(id, cov_t, cov_r, cov_t = null);
/// }
/// ```
fn build_async_try_return_block<'a>(
    fn_id: usize,
    arg: Expression<'a>,
    names: WallTimeNames<'a>,
    ctx: &mut TraverseCtx<'a, CoverageState>,
) -> Statement<'a> {
    let decl = VariableDeclarator::new(
        SPAN,
        BindingPattern::new_binding_identifier(SPAN, names.ret_local, ctx),
        None,
        Some(arg),
        false,
        ctx,
    );
    let let_stmt = Statement::new_variable_declaration(
        SPAN,
        VariableDeclarationKind::Let,
        vec_of(ctx, [decl]),
        false,
        ctx,
    );

    let unsampled = Expression::new_binary_expression(
        SPAN,
        Expression::new_identifier(SPAN, names.local, ctx),
        BinaryOperator::StrictEquality,
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    );
    let clear = Expression::new_assignment_expression(
        SPAN,
        AssignmentOperator::Assign,
        AssignmentTarget::new_assignment_target_identifier(SPAN, names.local, ctx),
        Expression::new_null_literal(SPAN, ctx),
        ctx,
    );
    let settle_call = call(
        names.async_try_settle,
        vec_of(
            ctx,
            [
                index_literal(ctx, fn_id),
                Expression::new_identifier(SPAN, names.local, ctx),
                Expression::new_identifier(SPAN, names.ret_local, ctx),
                clear,
            ],
        ),
        ctx,
    );
    let cond = Expression::new_conditional_expression(
        SPAN,
        unsampled,
        Expression::new_identifier(SPAN, names.ret_local, ctx),
        settle_call,
        ctx,
    );
    let return_stmt = Statement::new_return_statement(SPAN, Some(cond), ctx);

    let block_scope = ctx.create_child_scope_of_current(ScopeFlags::empty());
    Statement::new_block_statement_with_scope_id(
        SPAN,
        vec_of(ctx, [let_stmt, return_stmt]),
        block_scope,
        ctx,
    )
}

fn minus_one<'a>(ctx: &TraverseCtx<'a, CoverageState>) -> Expression<'a> {
    Expression::new_unary_expression(SPAN, UnaryOperator::UnaryNegation, index_literal(ctx, 1), ctx)
}

fn call<'a>(
    callee: &'a str,
    args: ArenaVec<'a, Expression<'a>>,
    ctx: &TraverseCtx<'a, CoverageState>,
) -> Expression<'a> {
    let mut arguments = ArenaVec::new_in(ctx);
    arguments.extend(args.into_iter().map(Argument::from));
    Expression::new_call_expression(
        SPAN,
        Expression::new_identifier(SPAN, callee, ctx),
        None,
        arguments,
        false,
        ctx,
    )
}

fn vec_of<'a, T, const N: usize>(
    ctx: &TraverseCtx<'a, CoverageState>,
    items: [T; N],
) -> ArenaVec<'a, T> {
    let mut out = ArenaVec::with_capacity_in(N, ctx);
    out.extend(items);
    out
}

/// Inputs to [`insert_wall_time_helpers`].
#[derive(Clone, Copy)]
struct WallTimeHelperInputs<'a> {
    /// The values of the coverage setup that the helpers name.
    site: HelperSite<'a>,
    /// Integer sampling stride (`1` samples every call, `100` samples 1 in 100).
    sample_every: u32,
}

/// Insert the wall-time helpers into `program.body` at `index`, which is the
/// position after the coverage setup.
///
/// The helpers are fixed text apart from the interpolated names and values,
/// so the function parses that text into the arena of the program. It then
/// clears every span, because a helper node has no position in the source of
/// the program and must get no source-map segment.
///
/// The helpers find the global object with a copy of the expression that the
/// setup uses. That expression reads no name that the program makes unusable.
///
/// The function registers no scope, symbol or reference for the helpers. A
/// caller that returns semantic data rebuilds it after this call.
fn insert_wall_time_helpers<'a>(
    allocator: &'a Allocator,
    program: &mut Program<'a>,
    index: usize,
    inputs: &WallTimeHelperInputs<'_>,
) {
    if inputs.site.function_count == 0 {
        return;
    }
    let global = setup_global_object(program, inputs.site.cov_fn_name).clone_in(allocator);
    let clock = if program_declares_global_this(&global) {
        ClockSource::GlobalObject
    } else {
        ClockSource::GlobalThis
    };
    let source = allocator.alloc_str(&wall_time_helper_source(inputs, clock));
    let mut parsed = Parser::new(allocator, source, SourceType::cjs()).parse();
    debug_assert!(!parsed.diagnostics.has_errors(), "the wall-time helper text parses");
    SpanEraser.visit_program(&mut parsed.program);
    GlobalObjectWriter { allocator, global: &global }.visit_program(&mut parsed.program);
    let index = index.min(program.body.len());
    let mut rest = program.body.split_off(index);
    program.body.extend(parsed.program.body);
    program.body.append(&mut rest);
}

/// Sets every span to the empty span.
struct SpanEraser;

impl VisitMut<'_> for SpanEraser {
    fn visit_span(&mut self, it: &mut Span) {
        *it = SPAN;
    }
}

/// The name that the helper text uses for the global object.
/// [`GlobalObjectWriter`] replaces each identifier with this name.
const GLOBAL_OBJECT: &str = "__global_object__";

/// Replaces each [`GLOBAL_OBJECT`] identifier with a copy of `global`.
struct GlobalObjectWriter<'a, 'g> {
    allocator: &'a Allocator,
    global: &'g Expression<'a>,
}

impl<'a> VisitMut<'a> for GlobalObjectWriter<'a, '_> {
    fn visit_expression(&mut self, it: &mut Expression<'a>) {
        if it.is_specific_id(GLOBAL_OBJECT) {
            *it = self.global.clone_in(self.allocator);
        } else {
            walk_mut::walk_expression(self, it);
        }
    }
}

/// The initializer of `var coverage` in the coverage function: the expression
/// that gives the global object.
///
/// # Panics
///
/// Panics when `program` has no coverage setup.
fn setup_global_object<'p, 'a>(program: &'p Program<'a>, cov_fn_name: &str) -> &'p Expression<'a> {
    program
        .body
        .iter()
        .find_map(|statement| match statement {
            Statement::FunctionDeclaration(function)
                if function.id.as_ref().is_some_and(|id| id.name == cov_fn_name) =>
            {
                function.body.as_ref()
            }
            _ => None,
        })
        .and_then(|body| {
            body.statements.iter().find_map(|statement| match statement {
                Statement::VariableDeclaration(declaration) => declaration
                    .declarations
                    .iter()
                    .find(|declarator| {
                        declarator.id.get_identifier_name().is_some_and(|name| name == "coverage")
                    })
                    .and_then(|declarator| declarator.init.as_ref()),
                _ => None,
            })
        })
        .expect("the coverage setup declares `var coverage`")
}

/// True when the program declares `globalThis` at run time. Only then does the
/// setup read `this` before `global` and `self`, with a `||`.
fn program_declares_global_this(global: &Expression<'_>) -> bool {
    match global {
        Expression::LogicalExpression(_) => true,
        Expression::ConditionalExpression(chain) => {
            matches!(chain.alternate, Expression::LogicalExpression(_))
        }
        _ => false,
    }
}

/// Where the clock helper finds `performance`.
#[derive(Clone, Copy)]
enum ClockSource {
    /// `globalThis`, which is the global object for the complete run.
    GlobalThis,
    /// The global object that the helper finds before the program body runs.
    /// The program declares `globalThis`, so that name can get another value.
    GlobalObject,
}

/// The global wall-time store setup, the shared sync stack, and the timing
/// helpers, as source text.
///
/// The countdown array is initialized last so any hoisted function called
/// during an ES module import cycle sees `undefined` and skips timing cleanly.
/// Each countdown starts at a random value in `1..=sample_every` to avoid
/// phase-locking callers and callees or always sampling the cold first call.
fn wall_time_helper_source(inputs: &WallTimeHelperInputs<'_>, clock: ClockSource) -> String {
    let WallTimeHelperInputs {
        site: HelperSite { path, coverage_hash, cov_fn_name, function_count },
        sample_every,
    } = *inputs;
    let mut text = String::with_capacity(6144);
    let buf = &mut text;
    let path_json = serde_json::to_string(path).expect("serializing a &str to JSON is infallible");
    let hash_json =
        serde_json::to_string(coverage_hash).expect("serializing a &str to JSON is infallible");
    let n = function_count;
    let every = sample_every;
    let effective_rate = 1.0 / f64::from(every);
    let rate_json =
        serde_json::to_string(&effective_rate).expect("serializing a finite f64 is infallible");
    let var = WALL_TIME_VARIABLE;
    let p = cov_fn_name;

    let _ = writeln!(
        buf,
        "var {p}_wt = (function () {{ var g = {GLOBAL_OBJECT}; var store = g.{var}; if (!store) {{ store = g.{var} = Object.create(null); }} var path = {path_json}; var hash = {hash_json}; var e = store[path]; if (!e || e.hash !== hash) {{ e = {{ path: path, hash: hash, sampleRate: {rate_json}, sampleEvery: {every}, f: {{}} }}; store[path] = e; }} return e; }})();"
    );
    let _ = writeln!(
        buf,
        "var {p}_st = (function () {{ var g = {GLOBAL_OBJECT}; var store = g.{var}; var k = typeof Symbol === 'function' && typeof Symbol.for === 'function' ? Symbol.for('__fallow_wall_time_stack__') : '__fallow_wall_time_stack__'; var st = store[k]; if (!st) {{ st = {{ c: new Float64Array(256), d: 0 }}; if (typeof k === 'string') {{ Object.defineProperty(store, k, {{ value: st, enumerable: false, writable: true, configurable: true }}); }} else {{ store[k] = st; }} }} return st; }})();"
    );
    let _ = match clock {
        ClockSource::GlobalThis => writeln!(
            buf,
            "var {p}_now = typeof globalThis !== 'undefined' && globalThis.performance && typeof globalThis.performance.now === 'function' ? function () {{ return globalThis.performance.now(); }} : typeof performance !== 'undefined' && typeof performance.now === 'function' ? function () {{ return performance.now(); }} : Date.now;"
        ),
        ClockSource::GlobalObject => writeln!(
            buf,
            "var {p}_now = (function () {{ var g = {GLOBAL_OBJECT}; return g.performance && typeof g.performance.now === 'function' ? function () {{ return g.performance.now(); }} : Date.now; }})();"
        ),
    };
    let _ = writeln!(buf, "var {p}_P = typeof Promise === 'function' ? Promise : null;");
    let _ = writeln!(
        buf,
        "function {p}_push() {{ var st = {p}_st; var d = st.d; if (d === st.c.length) {{ var next = new Float64Array(d * 2); next.set(st.c); st.c = next; }} st.c[d] = 0; st.d = d + 1; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_pop(segStart, now) {{ var seg = now - segStart; if (!(seg >= 0)) {{ seg = 0; }} var st = {p}_st; var d = st.d - 1; if (d < 0) {{ return seg; }} st.d = d; var child = st.c[d]; if (d > 0) {{ st.c[d - 1] += seg; }} var self = seg - child; return self >= 0 ? self : 0; }}"
    );
    // A module binding named `Math` can shadow the global one, so `clz32` can be
    // absent. A throw in `_rec` replaces the result of the instrumented call.
    let _ = writeln!(
        buf,
        "var {p}_clz = typeof Math.clz32 === 'function' ? Math.clz32 : function (v) {{ var n = 32; while (v >= 1) {{ v /= 2; n--; }} return n; }};"
    );
    let _ = writeln!(
        buf,
        "function {p}_rec(id, total, self) {{ if (!(total >= 0)) {{ total = 0; }} if (!(self >= 0)) {{ self = 0; }} if (self > total) {{ self = total; }} var m = {p}_wt.f; var s = m[id]; if (!s) {{ s = m[id] = {{ samples: 0, totalMs: 0, selfMs: 0, maxTotalMs: 0 }}; }} s.samples++; s.totalMs += total; s.selfMs += self; if (total > s.maxTotalMs) {{ s.maxTotalMs = total; }} var h = s.histogram; if (!h) {{ h = s.histogram = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]; }} h[total < 0.25 ? 0 : total >= 4096 ? 15 : 32 - {p}_clz(total * 4)]++; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_ts(id) {{ {p}_cd[id] = {every}; {p}_push(); return {p}_now(); }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_te(id, t) {{ var now = {p}_now(); var total = now - t; var self = {p}_pop(t, now); {p}_rec(id, total, self); }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_tr(id, t, v) {{ if ({p}_P && v !== null && typeof v === 'object' && v.constructor === {p}_P) {{ var now = {p}_now(); var self = {p}_pop(t, now); return {p}_P.prototype.then.call(v, function (r) {{ {p}_rec(id, {p}_now() - t, self); return r; }}, function (e) {{ {p}_rec(id, {p}_now() - t, self); throw e; }}); }} {p}_te(id, t); return v; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_as(id, trackSelf) {{ {p}_cd[id] = {every}; if (trackSelf) {{ {p}_push(); }} var now = {p}_now(); return {{ s: now, g: now, f: 0, a: !!trackSelf }}; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_ap(s, v) {{ if (s !== null && s.a) {{ s.f += {p}_pop(s.g, {p}_now()); s.a = false; }} return v; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_ar(s, v) {{ if (s !== null && !s.a) {{ {p}_push(); s.g = {p}_now(); s.a = true; }} return v; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_ac(s) {{ if (s !== null && !s.a) {{ {p}_push(); s.g = {p}_now(); s.a = true; }} }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_ae(id, s) {{ var now = {p}_now(); if (s.a) {{ s.f += {p}_pop(s.g, now); s.a = false; }} {p}_rec(id, now - s.s, s.f); }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_atr(id, s, v) {{ var now = {p}_now(); if (s.a) {{ s.f += {p}_pop(s.g, now); s.a = false; }} if ({p}_P && v !== null && typeof v === 'object' && v.constructor === {p}_P) {{ return {p}_P.prototype.then.call(v, function (r) {{ {p}_rec(id, {p}_now() - s.s, s.f); return r; }}, function (e) {{ {p}_rec(id, {p}_now() - s.s, s.f); throw e; }}); }} {p}_rec(id, now - s.s, s.f); return v; }}"
    );
    let _ = writeln!(
        buf,
        "function {p}_isp(v) {{ return v !== null && (typeof v === 'object' || typeof v === 'function') && 'then' in v; }}"
    );
    let _ = writeln!(
        buf,
        "var {p}_cd = new Int32Array({n}); for (var {p}_i = 0; {p}_i < {n}; {p}_i++) {{ {p}_cd[{p}_i] = 1 + Math.floor(Math.random() * {every}); }}"
    );
    text
}
