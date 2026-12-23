//! The extension API: how code outside this crate takes part in one
//! instrumentation run.
//!
//! The host is generic over [`InstrumentExtension`]. `()` implements the trait
//! with the defaults, so a run without an extension has no call and no branch
//! for one.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ArrowFunctionExpression, Expression, FunctionBody, Program};
use oxc_ast::builder::AstBuilder;
use oxc_coverage_transform::{
    CoverageState, global_object_expression, program_declares_global_this,
};
use oxc_coverage_types::FileCoverage;
use oxc_semantic::Scoping;
use oxc_traverse::TraverseCtx;

/// One extension of one instrumentation run.
///
/// Pass a value of this trait to `instrument_with` or
/// `instrument_program_with`. The host takes the value, so an extension that
/// collects data for its caller holds a `&mut` reference to that data.
///
/// The host calls the methods in this order:
///
/// 1. [`Self::reserved_binding_suffixes`], one time.
/// 2. [`Self::begin`], one time.
/// 3. [`Self::enter_function_body`], [`Self::exit_function_body`] and
///    [`Self::exit_arrow_function_expression`], for each function body while the
///    host adds the counters.
/// 4. [`Self::coverage_map`], one time.
/// 5. [`Self::after_setup`], one time.
///
/// For a file with an ignore-file pragma, the host calls no method.
///
/// Every method has a default that changes nothing.
///
/// # Semantic data
///
/// An extension that adds nodes to the program has two choices. It registers
/// each scope, symbol and reference of the nodes through the
/// [`TraverseCtx`], or it returns `true` from [`Self::after_setup`].
///
/// # Host state
///
/// The extension must not change `ctx.state` of the [`TraverseCtx`]. That state
/// belongs to the host, which reads it for each later node. For example, a new
/// ignore range in `ctx.state.pragmas` removes counters from code that the
/// traverse did not visit yet. The host does not check this rule.
///
/// # Source maps
///
/// Give each new node an empty span. The source map of `instrument_with` then
/// has no original position for it.
pub trait InstrumentExtension<'a> {
    /// The suffixes that the extension appends to the name of the coverage
    /// function to name its own bindings.
    ///
    /// The host picks a coverage function name for which the program uses none
    /// of the resulting names. The extension can then declare them at any
    /// place in the program.
    ///
    /// The empty suffix, `_bt` and `_oc` belong to the coverage setup.
    /// The extension must not return one of these four. The host panics for the
    /// empty suffix, because it gives the name of the coverage function itself.
    #[inline]
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        &[]
    }

    /// Called after the host picked the name of the coverage function, and
    /// before it adds a counter.
    ///
    /// `allocator` is the arena of the program.
    #[inline]
    fn begin(&mut self, allocator: &'a Allocator, site: &TransformSite<'_>) {
        let _ = (allocator, site);
    }

    /// Called when the traverse enters a function body, after the host decided
    /// the function counter.
    ///
    /// `function_id` is the id of the function in `fnMap`, or `None` when the
    /// function has no counter. Two functions share one id when a composed
    /// input source map folds them onto one declaration.
    #[inline]
    fn enter_function_body(&mut self, function_id: Option<usize>) {
        let _ = function_id;
    }

    /// Called when the traverse leaves a function body, after each counter of
    /// the body is in place. Each call pairs with one
    /// [`Self::enter_function_body`] call.
    ///
    /// The body of a function with a counter starts with that counter. The
    /// extension can add statements, and it can move or wrap the statements
    /// that are there. It must keep each counter, because the coverage map has
    /// an entry for it.
    ///
    /// The extension must not change the body of an arrow in this call. A
    /// concise body does not return its expression yet, and the host still
    /// reads the last statement. Change the body of an arrow in
    /// [`Self::exit_arrow_function_expression`].
    ///
    /// The extension must not change `ctx.state`, because the host reads that
    /// state to select the counters of each later node.
    #[inline]
    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let _ = (body, ctx);
    }

    /// Called when the traverse leaves an arrow function, after
    /// [`Self::exit_function_body`] for its body. A concise body is a block that
    /// returns the expression at this time.
    ///
    /// The extension can add, move and wrap statements of the body, and it must
    /// keep each counter, as in [`Self::exit_function_body`].
    ///
    /// The extension must not change `ctx.state`, because the host reads that
    /// state to select the counters of each later node.
    #[inline]
    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let _ = (arrow, ctx);
    }

    /// Called with the complete coverage map, before the host composes it with
    /// an input source map, serializes it, and computes its hash.
    ///
    /// The positions are those of the instrumented source. The extension can
    /// set the optional extension data of the map. It must not change the path,
    /// an id, a location or a counter, because the counters in the program use
    /// them.
    #[inline]
    fn coverage_map(&mut self, coverage_map: &mut FileCoverage, facts: CoverageMapFacts) {
        let _ = (coverage_map, facts);
    }

    /// Called after the host inserted the coverage setup in the program.
    ///
    /// The extension can insert statements at [`SetupSite::index`]. They run
    /// after the setup and before the statements of the source. A hoisted
    /// function of the source can run earlier, for example in an import cycle.
    ///
    /// Each inserted node needs an id that is unique in `program`, because the
    /// Oxc printer finds the comments of a node by its id. A node from
    /// `AstBuilder::from_program` has one. The nodes of another parse do not:
    /// give each of them an id from `program.next_node_id`.
    ///
    /// Return `true` when the extension added a node to the program without its
    /// semantic data, in this call or in an earlier one. The host then builds
    /// new semantic data for a caller that gets the scoping. It does not do so
    /// when it prints the program itself, because the printer needs no semantic
    /// data for such a node.
    #[inline]
    fn after_setup(
        &mut self,
        allocator: &'a Allocator,
        program: &mut Program<'a>,
        site: &SetupSite<'_>,
    ) -> bool {
        let _ = (allocator, program, site);
        false
    }
}

impl InstrumentExtension<'_> for () {}

/// The facts that the host knows before it adds the counters.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
#[cfg_attr(
    not(feature = "ast-api"),
    expect(dead_code, reason = "only an extension reads the fields")
)]
pub struct TransformSite<'s> {
    /// The name of the coverage function. The program uses neither this name
    /// nor the name with one of the reserved suffixes.
    pub coverage_function: &'s str,
}

/// The facts about a coverage map that the map does not show.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
#[cfg_attr(
    not(feature = "ast-api"),
    expect(dead_code, reason = "only an extension reads the fields")
)]
pub struct CoverageMapFacts {
    /// `true` when a composed input source map folded two functions onto one
    /// declaration, and the functions have a different name, declaration or
    /// body in the instrumented source.
    ///
    /// The `fnMap` entry then describes the first function only, and data that
    /// belongs to one function is ambiguous for that entry.
    pub conflicting_function_fold: bool,
}

/// The facts that the host knows after it inserted the coverage setup.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
#[cfg_attr(
    not(feature = "ast-api"),
    expect(dead_code, reason = "only an extension reads the fields")
)]
pub struct SetupSite<'s> {
    /// The index in `program.body` of the first statement after the setup.
    pub index: usize,
    /// The path of the file in the coverage map. The runtime coverage object
    /// has this path as its key.
    pub path: &'s str,
    /// The hash of the coverage map, which the runtime coverage object stores
    /// as `hash`.
    pub coverage_hash: &'s str,
    /// The name of the coverage function, as in
    /// [`TransformSite::coverage_function`].
    ///
    /// The setup declares it as a function in `program.body`. The statements of
    /// that function are not part of this API. An extension that needs the
    /// global object calls [`Self::global_object`].
    pub coverage_function: &'s str,
    /// A number that is higher than each function id of the run.
    pub function_count: usize,
    /// The semantic data of the program with the setup.
    pub(crate) scoping: &'s Scoping,
}

#[cfg_attr(
    not(feature = "ast-api"),
    expect(dead_code, reason = "only an extension calls the methods")
)]
impl SetupSite<'_> {
    /// Build an expression that gives the global object of the host. It is the
    /// expression that the coverage setup uses, and it reads no name that the
    /// program makes unusable.
    ///
    /// The expression is correct only in this context:
    ///
    /// - It is in the body of an ordinary function, and the code calls that
    ///   function without a receiver:
    ///   `var g = (function () { return <expression>; })();`.
    /// - That call runs at [`Self::index`], before the first statement of the
    ///   source. A later statement can give a new value to a name that the
    ///   expression reads. Keep the result in a variable for later use.
    /// - No function around the expression declares `globalThis`, `global`,
    ///   `self`, or the name of the coverage function.
    ///
    /// The expression can read `this`. It is thus wrong at the top level of a
    /// CommonJS file, where `this` is `module.exports`. It is also wrong in an
    /// arrow function or a method. A module is strict code, where `this` is
    /// `undefined` in such a function. The expression then uses its next
    /// operand.
    ///
    /// The identifiers of the expression have no semantic data. Return `true`
    /// from [`InstrumentExtension::after_setup`] when you add it to the
    /// program.
    ///
    /// `ast` is the builder of the program that gets the expression, from
    /// `AstBuilder::from_program`.
    #[must_use]
    pub fn global_object<'a>(&self, ast: &AstBuilder<'a>) -> Expression<'a> {
        global_object_expression(ast, self.scoping, self.coverage_function)
    }

    /// `true` when the program declares `globalThis` at run time.
    ///
    /// Code of the extension must then not read that name. The name can be in
    /// its temporal dead zone, or have a value of the program. Use the result
    /// of [`Self::global_object`] as the global object. A TypeScript `declare`
    /// statement does not count.
    #[must_use]
    pub fn program_declares_global_this(&self) -> bool {
        program_declares_global_this(self.scoping)
    }
}
