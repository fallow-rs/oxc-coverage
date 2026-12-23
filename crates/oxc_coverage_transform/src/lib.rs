//! AST-level coverage instrumentation for a host that owns the parse, the
//! semantic data, later transforms and the printer, such as a bundler or a
//! test runner.
//!
//! [`instrument_counters`] adds the counter expressions (`++cov_fn().s[N]` and
//! friends) to a program and returns the statement, function and branch
//! records that describe them, as byte spans. [`insert_coverage_setup`] then
//! inserts the declarations of the bindings the counters call. Both keep the
//! scoping of the program valid, so the host needs no second semantic pass.
//!
//! The crate uses the Oxc AST, semantic and traverse crates only. It has no
//! parser, no printer, no source-map code and no coverage data model. For the
//! path from source text to instrumented code and an Istanbul coverage map,
//! use [`oxc_coverage_instrument`](https://docs.rs/oxc_coverage_instrument),
//! which is a host of this crate.
//!
//! ## Host contract
//!
//! 1. Parse the source and build the semantic data.
//! 2. Call [`PragmaMap::from_program`]. When [`PragmaMap::ignore_file`] is
//!    set, stop here and leave the program as it is.
//! 3. Call [`CoverageBindings::resolve`] for the names of the generated
//!    bindings.
//! 4. Call [`instrument_counters`]. Host policy enters through
//!    [`TransformHooks`], and `()` is the host with no policy.
//! 5. Convert the [`CoverageMetadata`] to the coverage format of the host and
//!    serialize it to JSON text. The text has a zero for each counter, in the
//!    maps `s`, `f` and `b`. With [`TransformOptions::report_logic`] it also
//!    has the map `bT`: see [`CoverageMetadata::logical_branch_ids`].
//! 6. Call [`insert_coverage_setup`] with that text as a [`CoverageJson`].
//!
//! The [README] has a complete host and the details of each step.
//!
//! [README]: https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/README.md
//!
//! ## Example
//!
//! Input:
//!
//! ```js
//! function f(x) {
//!   if (x) return 1;
//! }
//! ```
//!
//! Output, below the setup that declares `cov_1abc`:
//!
//! ```js
//! function f(x) {
//!   ++cov_1abc().f[0];
//!   ++cov_1abc().s[0];
//!   if (x) {
//!     ++cov_1abc().b[0][0];
//!     ++cov_1abc().s[1];
//!     return 1;
//!   } else {
//!     ++cov_1abc().b[0][1];
//!   }
//! }
//! ```
//!
//! ## Stability
//!
//! The version is `0.x`, and the API has no stability promise. The API takes
//! and returns Oxc types, so the host must use the same Oxc minor version.
//!
//! The option, input and record structs are `#[non_exhaustive]`, so a new
//! field does not break a host. [`BranchKind`] and [`IgnoreType`] are
//! exhaustive, so a new variant gives a compiler error at each `match` of a
//! host that must handle it.
#![cfg_attr(doctest, doc = include_str!("../README.md"))]

use std::collections::BTreeMap;

use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::ast::*;
use oxc_semantic::Scoping;
use oxc_span::{GetSpan, Span};
use oxc_traverse::{Ancestor, Traverse, TraverseCtx, traverse_mut};

// The concern of each file:
//
// - `lib.rs`: the host entry point, the transform state and the `Traverse`
//   impl that dispatches each visitor hook to the file owning that concern.
// - `arrow_body.rs`: the block that wraps a concise arrow body, so a counter
//   has a statement slot.
// - `bindings.rs`: the names and symbols of the generated root bindings.
// - `branches.rs`: `if`, ternary, `switch`, default-argument, logical
//   assignment and optional-chain branch instrumentation.
// - `counters.rs`: construction of the counter expressions and statements,
//   and the pending-insertion records that place them.
// - `coverage_map.rs`: registration of the statement, function and branch
//   records, and the host admission decisions for each.
// - `functions.rs`: function records for functions, arrows, methods and class
//   members, and class-field counter hoisting.
// - `hooks.rs`: the host hooks.
// - `ignore.rs`: the predicates deciding whether a node is suppressed by a
//   pragma, an enclosing ignored subtree, or `ignore_class_methods`.
// - `json_literal.rs`: the object literal that replaces the JSON template when
//   the program declares a root binding named `JSON`.
// - `logical.rs`: logical-chain flattening and per-leaf counter wrapping.
// - `metadata.rs`: the coverage records.
// - `names.rs`: function name inference from declarations, bindings,
//   property keys, assignment targets and call arguments.
// - `pragma.rs`: the `istanbul ignore`, `v8 ignore` and `c8 ignore` comment
//   directives.
// - `setup.rs`: the coverage setup inserted at the start of the program body.
// - `source_text.rs`: ECMAScript line terminators.
// - `statements.rs`: statement-counter placement, including the hoists that
//   keep `Function.name` inference intact.
mod arrow_body;
mod bindings;
mod branches;
mod counters;
mod coverage_map;
mod functions;
mod hooks;
mod ignore;
mod json_literal;
mod logical;
mod metadata;
mod names;
mod pragma;
mod setup;
mod source_text;
mod statements;

use arrow_body::wrap_concise_arrow_body;
use bindings::{Binding, TransformBindings};
use counters::PendingInsertion;
use coverage_map::is_synthetic_span;
use ignore::{
    is_ignored_case, jsx_attribute_ignored, jsx_child_ignored, jsx_spread_attribute_ignored,
};
use names::assignment_target_name;

pub use arrow_body::{PreExpandedArrows, pre_expand_concise_arrow_bodies};
pub use bindings::{CoverageBindings, SetupBindings, djb31_hex};
pub use hooks::{Admission, TransformHooks};
pub use metadata::{BranchKind, BranchRecord, CoverageMetadata, FunctionRecord, UnhandledPragma};
pub use pragma::{IgnoreType, PragmaMap};
pub use setup::{
    CoverageJson, SetupInputs, global_object_expression, insert_coverage_setup,
    program_declares_global_this,
};

/// State carried through the traverse for coverage instrumentation.
pub struct CoverageState {
    /// Pragma map for istanbul/v8/c8 ignore directives.
    pub pragmas: PragmaMap,
}

/// The transform semantics a host selects. Every field changes which counters
/// the transform emits or how it names them. None of them is output policy.
///
/// ```
/// use oxc_coverage_transform::TransformOptions;
///
/// let options = TransformOptions::default().with_report_logic(true);
/// assert!(options.report_logic);
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TransformOptions {
    /// When true, wrap each logical operand in the truthy-value helper too.
    /// The coverage data then needs the map `bT`: see
    /// [`CoverageMetadata::logical_branch_ids`].
    pub report_logic: bool,
    /// When true, wrap each receiver-safe optional-chain link in the
    /// optional-chain helper and record a branch for it. A receiver-bound
    /// optional call stays native so its `this` value is kept.
    pub track_optional_chain: bool,
    /// When true, record a logical assignment (`||=`, `&&=`, `??=`) as a
    /// branch.
    pub track_logical_assignment: bool,
    /// When true, match the counters and names of `istanbul-lib-instrument`.
    pub istanbul_compat: bool,
    /// Class method names, and names of function expressions, that get no
    /// counter.
    pub ignore_class_methods: Vec<String>,
    /// When true, name an anonymous function that is a direct call or `new`
    /// argument after the callee.
    pub name_callback_arguments: bool,
    /// When true, arm 0 of an `if` branch is the consequent, not the whole
    /// statement.
    pub if_consequent_location: bool,
    /// When true, a private class method gets a function record.
    pub record_private_methods: bool,
    /// When true, record [`CoverageMetadata::branch_arm_bodies`].
    pub record_arm_bodies: bool,
}

impl TransformOptions {
    /// Set [`TransformOptions::report_logic`].
    #[must_use]
    pub const fn with_report_logic(mut self, report_logic: bool) -> Self {
        self.report_logic = report_logic;
        self
    }

    /// Set [`TransformOptions::track_optional_chain`].
    #[must_use]
    pub const fn with_track_optional_chain(mut self, track_optional_chain: bool) -> Self {
        self.track_optional_chain = track_optional_chain;
        self
    }

    /// Set [`TransformOptions::track_logical_assignment`].
    #[must_use]
    pub const fn with_track_logical_assignment(mut self, track_logical_assignment: bool) -> Self {
        self.track_logical_assignment = track_logical_assignment;
        self
    }

    /// Set [`TransformOptions::istanbul_compat`].
    #[must_use]
    pub const fn with_istanbul_compat(mut self, istanbul_compat: bool) -> Self {
        self.istanbul_compat = istanbul_compat;
        self
    }

    /// Set [`TransformOptions::ignore_class_methods`].
    #[must_use]
    pub fn with_ignore_class_methods(mut self, ignore_class_methods: Vec<String>) -> Self {
        self.ignore_class_methods = ignore_class_methods;
        self
    }

    /// Set [`TransformOptions::name_callback_arguments`].
    #[must_use]
    pub const fn with_name_callback_arguments(mut self, name_callback_arguments: bool) -> Self {
        self.name_callback_arguments = name_callback_arguments;
        self
    }

    /// Set [`TransformOptions::if_consequent_location`].
    #[must_use]
    pub const fn with_if_consequent_location(mut self, if_consequent_location: bool) -> Self {
        self.if_consequent_location = if_consequent_location;
        self
    }

    /// Set [`TransformOptions::record_private_methods`].
    #[must_use]
    pub const fn with_record_private_methods(mut self, record_private_methods: bool) -> Self {
        self.record_private_methods = record_private_methods;
        self
    }

    /// Set [`TransformOptions::record_arm_bodies`].
    #[must_use]
    pub const fn with_record_arm_bodies(mut self, record_arm_bodies: bool) -> Self {
        self.record_arm_bodies = record_arm_bodies;
        self
    }
}

/// The program-specific inputs to [`instrument_counters`].
#[non_exhaustive]
pub struct TransformInput<'i> {
    /// The pragmas of the program, from [`PragmaMap::from_program`].
    pub pragmas: PragmaMap,
    /// The arrows whose concise body the host wrapped before a pass that
    /// rewrites spans. Default for a host that runs no such pass.
    pub pre_expanded_arrows: PreExpandedArrows,
    /// The generated binding names, from [`CoverageBindings::resolve`].
    pub bindings: &'i CoverageBindings,
    /// The transform semantics.
    pub options: TransformOptions,
}

impl<'i> TransformInput<'i> {
    /// Inputs with the default options and with no arrow that the host wrapped.
    #[must_use]
    pub fn new(pragmas: PragmaMap, bindings: &'i CoverageBindings) -> Self {
        Self {
            pragmas,
            pre_expanded_arrows: PreExpandedArrows::default(),
            bindings,
            options: TransformOptions::default(),
        }
    }

    /// Set [`TransformInput::options`].
    #[must_use]
    pub fn with_options(mut self, options: TransformOptions) -> Self {
        self.options = options;
        self
    }

    /// Set [`TransformInput::pre_expanded_arrows`].
    #[must_use]
    pub fn with_pre_expanded_arrows(mut self, pre_expanded_arrows: PreExpandedArrows) -> Self {
        self.pre_expanded_arrows = pre_expanded_arrows;
        self
    }
}

/// What [`instrument_counters`] returns.
#[non_exhaustive]
pub struct TransformOutput<'a, H> {
    /// The scoping of the mutated program. Every generated scope, symbol and
    /// reference is registered. The symbols of the generated root bindings
    /// have no declaration until [`insert_coverage_setup`] runs.
    pub scoping: Scoping,
    /// The coverage records, in counter id order.
    pub metadata: CoverageMetadata,
    /// The generated root bindings that [`insert_coverage_setup`] declares.
    pub setup: SetupBindings<'a>,
    /// The host hooks, with the state they collected.
    pub hooks: H,
}

/// Add coverage counters to `program` and return the records that describe
/// them.
///
/// `scoping` must describe `program`. The function declares the generated
/// root bindings in `scoping`, and every counter references them, so the
/// returned scoping is valid for the mutated program once
/// [`insert_coverage_setup`] adds the declarations.
pub fn instrument_counters<'a, H: TransformHooks<'a>>(
    allocator: &'a Allocator,
    program: &mut Program<'a>,
    mut scoping: Scoping,
    input: TransformInput<'_>,
    hooks: H,
) -> TransformOutput<'a, H> {
    let TransformInput { pragmas, pre_expanded_arrows, bindings, options } = input;
    let bindings = TransformBindings::declare(allocator, &mut scoping, bindings, &options);
    let mut transform = CoverageTransform::new(bindings, pre_expanded_arrows, options, hooks);
    let scoping =
        traverse_mut(&mut transform, allocator, program, scoping, CoverageState { pragmas });
    let CoverageTransform { metadata, bindings, hooks, .. } = transform;
    TransformOutput { scoping, metadata, setup: bindings.into_setup(), hooks }
}

/// Collects coverage metadata and injects counter expressions via AST mutation.
struct CoverageTransform<'a, H> {
    /// The records collected so far, indexed by counter id.
    metadata: CoverageMetadata,
    /// The number of functions seen so far. It gives the `N` in
    /// `(anonymous_N)`. It is higher than the number of function records when
    /// the host skips a function, as Istanbul names a function before it
    /// remaps the function.
    function_count: usize,
    /// Names inherited from a parent node (binding, property key, assignment
    /// target), keyed on the start of the function or arrow that takes them.
    inferred_names: BTreeMap<u32, String>,
    /// Counters to inject before the statement whose span starts at
    /// [`PendingInsertion::target_start`].
    pending_insertions: Vec<PendingInsertion>,
    /// Stack of pending function entry counters. Supports nested functions and
    /// arrows, where an inner function is entered before the outer's body is
    /// visited. `None` is pushed when the host skipped the function, so the
    /// push/pop balance with the traversal nesting is preserved; the body hook
    /// emits a counter only for `Some` entries.
    pending_fn_counters: Vec<Option<usize>>,
    /// Per-arrow record of whether the arrow was written with a concise body,
    /// pushed by `register_arrow_entry` and popped by
    /// `convert_arrow_expression_body`. Oxc dropped
    /// `ArrowFunctionExpression::expression` in 0.143, and the body shape cannot
    /// answer the question on the way out because the arrow has a block by then.
    arrow_expression_bodies: Vec<bool>,
    /// Arrows whose concise body was wrapped before the traverse started,
    /// because a span-rewriting pass ran in between. Read on entry, where a
    /// wrapped body no longer looks concise. Empty for every caller that runs
    /// no such pass.
    pre_expanded_arrows: PreExpandedArrows,
    /// Per-frame record of whether the current function or arrow is being ignored
    /// (i.e. its subtree should not be instrumented). Mirrors Istanbul's `path.skip()`:
    /// when true at any ancestor frame, statements in the body are not counted.
    ignored_fn_stack: Vec<bool>,
    /// Per-statement record of whether an `ignore next` pragma targets that
    /// statement. While any frame is true, the full statement subtree is skipped.
    ignored_stmt_stack: Vec<bool>,
    /// Per-class-property record of whether an `ignore next` pragma targets
    /// the property. Property definitions are not statements in Oxc's AST, but
    /// Istanbul still treats their initializer subtree as skippable.
    ignored_prop_stack: Vec<bool>,
    /// Per-switch-case record of whether an `ignore next` pragma targets the
    /// case label or, in the default profile, its first consequent statement.
    ignored_switch_case_stack: Vec<bool>,
    /// Per-conditional, per-logical-expression and per-default record of
    /// whether an `ignore next` pragma targets that node. A default is a
    /// parameter default or an `AssignmentPattern` in Babel terms.
    ignored_expr_stack: Vec<bool>,
    /// Per-block, per-declaration, per-declarator and per-class record of
    /// whether an `ignore next` pragma targets that node. Babel attaches the
    /// comment in `function f() /* istanbul ignore next */ { .. }`,
    /// `export /* .. */ const a = b`, `var /* .. */ a = b` and
    /// `export default /* .. */ class {}` to these nodes, and Istanbul skips
    /// their subtree.
    ignored_node_stack: Vec<bool>,
    /// Spans for `if` arms suppressed by `/* istanbul ignore if */` or
    /// `/* istanbul ignore else */`. The branch visitor decides which arm is
    /// suppressed, while statement/function visitors use this to skip nested
    /// counters as Istanbul does.
    ignored_if_arm_spans: Vec<Span>,
    /// Number of ignored arm spans pushed by each entered `if`, so exit can pop
    /// only the spans owned by that node.
    ignored_if_arm_push_counts: Vec<usize>,
    /// When true, skip instrumentation for the next node.
    skip_next: bool,
    /// Function ids reserved when a method or a method-like object property
    /// is entered, keyed on the start of its value function. The value
    /// function hook pops the entry, so a function in a decorator or in a
    /// computed key, which the traverse enters first, gets a later id. `None`
    /// is reserved for a method that gets no counter (a private method, or one
    /// the host skipped).
    reserved_method_fns: Vec<(u32, Option<usize>)>,
    /// Logical assignments that wait for their left counter: the start of the
    /// assignment and its branch id. The exit hook of the expression pops the
    /// entry, because only that hook can replace the whole expression.
    logical_assignments: Vec<(u32, usize)>,
    /// The generated root bindings every counter and helper call references.
    bindings: TransformBindings<'a>,
    /// The coverage function binding, copied out of `bindings` because every
    /// counter reads it.
    cov_fn: Binding<'a>,
    /// The transform semantics the host selected.
    options: TransformOptions,
    /// The host hooks.
    hooks: H,
}

impl<'a, H: TransformHooks<'a>> CoverageTransform<'a, H> {
    fn new(
        bindings: TransformBindings<'a>,
        pre_expanded_arrows: PreExpandedArrows,
        options: TransformOptions,
        hooks: H,
    ) -> Self {
        Self {
            metadata: CoverageMetadata::default(),
            function_count: 0,
            inferred_names: BTreeMap::new(),
            pending_insertions: Vec::new(),
            pending_fn_counters: Vec::new(),
            arrow_expression_bodies: Vec::new(),
            pre_expanded_arrows,
            ignored_fn_stack: Vec::new(),
            ignored_stmt_stack: Vec::new(),
            ignored_prop_stack: Vec::new(),
            ignored_switch_case_stack: Vec::new(),
            ignored_expr_stack: Vec::new(),
            ignored_node_stack: Vec::new(),
            ignored_if_arm_spans: Vec::new(),
            ignored_if_arm_push_counts: Vec::new(),
            skip_next: false,
            reserved_method_fns: Vec::new(),
            logical_assignments: Vec::new(),
            cov_fn: bindings.coverage_function(),
            bindings,
            options,
            hooks,
        }
    }
}

impl<'a, H: TransformHooks<'a>> Traverse<'a, CoverageState> for CoverageTransform<'a, H> {
    fn enter_function(
        &mut self,
        func: &mut Function<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_function_entry(func, ctx);
    }

    fn exit_function(
        &mut self,
        _func: &mut Function<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_fn_stack.pop();
    }

    fn enter_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let fn_id = self.insert_function_counter(body, ctx);
        self.hooks.enter_function_body(fn_id);
        // The block that wraps a concise arrow body is not a block in Babel,
        // so a comment before the expression does not target it.
        let wraps_concise_body = matches!(ctx.parent(), Ancestor::ArrowFunctionExpressionBody(_))
            && self.arrow_expression_bodies.last() == Some(&true);
        let start = if wraps_concise_body { None } else { Some(body.span.start) };
        self.push_node_ignore_frame(start, &ctx.state.pragmas);
    }

    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_node_stack.pop();
        self.hooks.exit_function_body(body, ctx);
    }

    fn enter_block_statement(
        &mut self,
        block: &mut BlockStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.push_node_ignore_frame(Some(block.span.start), &ctx.state.pragmas);
    }

    fn exit_block_statement(
        &mut self,
        _block: &mut BlockStatement<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_node_stack.pop();
    }

    fn enter_class(&mut self, class: &mut Class<'a>, ctx: &mut TraverseCtx<'a, CoverageState>) {
        // Istanbul reads the hint of a class declaration, not of a class
        // expression: `x = /* istanbul ignore next */ class {}` stays counted.
        let start = class.is_declaration().then_some(class.span.start);
        self.push_node_ignore_frame(start, &ctx.state.pragmas);
    }

    fn exit_class(&mut self, _class: &mut Class<'a>, _ctx: &mut TraverseCtx<'a, CoverageState>) {
        self.ignored_node_stack.pop();
    }

    fn enter_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_arrow_entry(arrow, ctx);
    }

    fn enter_arrow_function_body(
        &mut self,
        body: &mut ArrowFunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        // Runs before traverse descends: the walk re-reads the body after this
        // hook, so a concise body wrapped here is visited as a block, and its
        // `enter_function_body`, `enter_statement` and `exit_statements` hooks
        // fire as they did for the block the 0.142 parser produced. A body the
        // pre-expansion already wrapped is left alone.
        wrap_concise_arrow_body(body, ctx);
    }

    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.convert_arrow_expression_body(arrow, ctx);
        self.hooks.exit_arrow_function_expression(arrow, ctx);
    }

    fn enter_variable_declaration(
        &mut self,
        decl: &mut VariableDeclaration<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        // A declaration in an `export` or in the head of a `for` is not a
        // statement, so `enter_statement` does not see its pragma.
        self.push_node_ignore_frame(Some(decl.span.start), &ctx.state.pragmas);
    }

    fn exit_variable_declaration(
        &mut self,
        _decl: &mut VariableDeclaration<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_node_stack.pop();
    }

    fn enter_variable_declarator(
        &mut self,
        decl: &mut VariableDeclarator<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.push_node_ignore_frame(Some(decl.span.start), &ctx.state.pragmas);
        self.instrument_variable_declarator(decl, ctx);
    }

    fn exit_variable_declarator(
        &mut self,
        _decl: &mut VariableDeclarator<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_node_stack.pop();
    }

    fn enter_export_default_declaration(
        &mut self,
        decl: &mut ExportDefaultDeclaration<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.name_anonymous_default_export(decl);
    }

    fn enter_method_definition(
        &mut self,
        method: &mut MethodDefinition<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_method_definition(method, ctx);
    }

    fn exit_method_definition(
        &mut self,
        _method: &mut MethodDefinition<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_property_definition(
        &mut self,
        prop: &mut PropertyDefinition<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_property_definition(prop, ctx);
    }

    fn exit_property_definition(
        &mut self,
        _prop: &mut PropertyDefinition<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_object_property(
        &mut self,
        prop: &mut ObjectProperty<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_object_property(prop, ctx);
    }

    fn exit_object_property(
        &mut self,
        _prop: &mut ObjectProperty<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_object_method_property(
        &mut self,
        method: &mut ObjectMethodProperty<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_object_method(method, ctx);
    }

    fn exit_object_method_property(
        &mut self,
        _method: &mut ObjectMethodProperty<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_statement(
        &mut self,
        stmt: &mut Statement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.register_statement_counter(stmt, ctx);
    }

    fn exit_statement(
        &mut self,
        _stmt: &mut Statement<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.finish_statement();
    }

    fn exit_statements(
        &mut self,
        stmts: &mut ArenaVec<'a, Statement<'a>>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.insert_pending_statement_counters(stmts, ctx);
    }

    fn enter_if_statement(
        &mut self,
        stmt: &mut IfStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_if_branches(stmt, ctx);
    }

    fn exit_if_statement(
        &mut self,
        stmt: &mut IfStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.pop_ignored_if_arms();
        // The branch counter of an arm puts the arm in a block. When the host
        // drops that counter, the arm can still be a counted statement.
        self.inject_pending_counters_into_statement_child(
            &mut stmt.consequent,
            stmt.span.start,
            None,
            ctx,
        );
        if let Some(alternate) = &mut stmt.alternate {
            self.inject_pending_counters_into_statement_child(
                alternate,
                stmt.span.start,
                None,
                ctx,
            );
        }
    }

    fn enter_conditional_expression(
        &mut self,
        expr: &mut ConditionalExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_conditional_branches(expr, ctx);
        self.push_expr_ignore_frame(expr.span.start, &ctx.state.pragmas);
    }

    fn exit_conditional_expression(
        &mut self,
        _expr: &mut ConditionalExpression<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_expr_stack.pop();
    }

    fn enter_switch_statement(
        &mut self,
        stmt: &mut SwitchStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_switch_cases(stmt, ctx);
    }

    fn enter_switch_case(
        &mut self,
        case: &mut SwitchCase<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_switch_case_stack.push(is_ignored_case(
            case,
            &ctx.state.pragmas,
            self.options.istanbul_compat,
        ));
    }

    fn exit_switch_case(
        &mut self,
        _case: &mut SwitchCase<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_switch_case_stack.pop();
    }

    // Istanbul visits no JSX node. A pragma before an attribute or a child has
    // an effect only when Babel attaches it to a visited expression, so the
    // strict profile ignores no JSX node as a whole.

    fn enter_jsx_attribute(
        &mut self,
        attr: &mut JSXAttribute<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let ignored = !self.options.istanbul_compat
            && jsx_attribute_ignored(attr, &ctx.state.pragmas, self.skip_next);
        self.push_prop_ignore_frame(ignored);
    }

    fn exit_jsx_attribute(
        &mut self,
        _attr: &mut JSXAttribute<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_jsx_spread_attribute(
        &mut self,
        attr: &mut JSXSpreadAttribute<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let ignored = !self.options.istanbul_compat
            && jsx_spread_attribute_ignored(attr, &ctx.state.pragmas, self.skip_next);
        self.push_prop_ignore_frame(ignored);
    }

    fn exit_jsx_spread_attribute(
        &mut self,
        _attr: &mut JSXSpreadAttribute<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_jsx_child(
        &mut self,
        child: &mut JSXChild<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let ignored = !self.options.istanbul_compat
            && jsx_child_ignored(child, &ctx.state.pragmas, self.skip_next);
        self.push_prop_ignore_frame(ignored);
    }

    fn exit_jsx_child(
        &mut self,
        _child: &mut JSXChild<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_prop_stack.pop();
    }

    fn enter_logical_expression(
        &mut self,
        expr: &mut LogicalExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_logical_expression(expr, ctx);
        self.push_expr_ignore_frame(expr.span.start, &ctx.state.pragmas);
    }

    fn exit_logical_expression(
        &mut self,
        _expr: &mut LogicalExpression<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_expr_stack.pop();
    }

    // Istanbul does not treat `for` / `while` / `do-while` as branches.
    // Loop coverage comes from the statement counters in the body alone.

    fn exit_with_statement(
        &mut self,
        stmt: &mut WithStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            stmt.scope_id.get(),
            ctx,
        );
    }

    fn exit_labeled_statement(
        &mut self,
        stmt: &mut LabeledStatement<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let body_span = stmt.body.span();
        if !is_synthetic_span(body_span) {
            // Wrapping `label: while (...)` in a block would break
            // `continue label`, so the child counter is emitted before the
            // label instead.
            self.retarget_pending_insertions(body_span.start, stmt.span.start);
        }
    }

    fn exit_do_while_statement(
        &mut self,
        stmt: &mut DoWhileStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            None,
            ctx,
        );
    }

    fn exit_while_statement(
        &mut self,
        stmt: &mut WhileStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            None,
            ctx,
        );
    }

    fn exit_for_statement(
        &mut self,
        stmt: &mut ForStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            stmt.scope_id.get(),
            ctx,
        );
    }

    fn exit_for_in_statement(
        &mut self,
        stmt: &mut ForInStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            stmt.scope_id.get(),
            ctx,
        );
    }

    fn exit_for_of_statement(
        &mut self,
        stmt: &mut ForOfStatement<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.inject_pending_counters_into_statement_child(
            &mut stmt.body,
            stmt.span.start,
            stmt.scope_id.get(),
            ctx,
        );
    }

    fn enter_formal_parameter(
        &mut self,
        param: &mut FormalParameter<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_parameter_default(param, ctx);
    }

    fn exit_formal_parameter(
        &mut self,
        _param: &mut FormalParameter<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_expr_stack.pop();
    }

    fn enter_static_member_expression(
        &mut self,
        member: &mut StaticMemberExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if self.options.track_optional_chain && member.optional && !self.in_ignored_subtree() {
            self.wrap_optional_chain_link(&mut member.object, member.span, ctx);
        }
    }

    fn enter_computed_member_expression(
        &mut self,
        member: &mut ComputedMemberExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if self.options.track_optional_chain && member.optional && !self.in_ignored_subtree() {
            self.wrap_optional_chain_link(&mut member.object, member.span, ctx);
        }
    }

    fn enter_private_field_expression(
        &mut self,
        member: &mut PrivateFieldExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if self.options.track_optional_chain && member.optional && !self.in_ignored_subtree() {
            self.wrap_optional_chain_link(&mut member.object, member.span, ctx);
        }
    }

    fn enter_call_expression(
        &mut self,
        call: &mut CallExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        // Wrapping `object.method` or an identifier inside a `with` body in
        // `_oc(...)` turns its Reference into a plain function value, so the
        // following `?.()` would lose its `this` receiver. Leave
        // receiver-bound calls native.
        let callee = call.callee.without_parentheses();
        let receiver_bound = callee.get_member_expr().is_some()
            || (matches!(callee, Expression::Identifier(_))
                && ctx.ancestors().any(|a| matches!(a, Ancestor::WithStatementBody(_))));
        if self.options.track_optional_chain
            && call.optional
            && !receiver_bound
            && !self.in_ignored_subtree()
        {
            self.wrap_optional_chain_link(&mut call.callee, call.span, ctx);
        }
    }

    fn enter_assignment_pattern(
        &mut self,
        pattern: &mut AssignmentPattern<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_destructuring_default(pattern, ctx);
    }

    fn exit_assignment_pattern(
        &mut self,
        _pattern: &mut AssignmentPattern<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_expr_stack.pop();
    }

    fn enter_assignment_target_with_default(
        &mut self,
        target: &mut AssignmentTargetWithDefault<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_assignment_target_default(target, ctx);
    }

    fn exit_assignment_target_with_default(
        &mut self,
        _target: &mut AssignmentTargetWithDefault<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.ignored_expr_stack.pop();
    }

    fn enter_assignment_target_property_identifier(
        &mut self,
        target: &mut AssignmentTargetPropertyIdentifier<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.instrument_shorthand_target_default(target, ctx);
    }

    fn enter_assignment_expression(
        &mut self,
        expr: &mut AssignmentExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if self.in_ignored_subtree() {
            return;
        }

        self.infer_name_for_value(&expr.right, assignment_target_name(expr));
        self.try_instrument_logical_assignment(expr, ctx);
    }

    fn exit_expression(
        &mut self,
        expr: &mut Expression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if let Expression::AssignmentExpression(assignment) = expr {
            let start = assignment.span.start;
            self.count_logical_assignment_left(expr, start, ctx);
        }
    }
}
