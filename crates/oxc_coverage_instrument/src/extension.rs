//! The extension API: how code outside this crate takes part in one
//! instrumentation run.
//!
//! The host is generic over [`InstrumentExtension`]. `()` implements the trait
//! with the defaults, so a run without an extension has no call and no branch
//! for one.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody, Program};
use oxc_coverage_transform::CoverageState;
use oxc_coverage_types::FileCoverage;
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
/// # Source maps
///
/// Give each new node an empty span. The printer then writes no source-map
/// segment for it.
pub trait InstrumentExtension<'a> {
    /// The suffixes that the extension appends to the name of the coverage
    /// function to name its own bindings.
    ///
    /// The host picks a coverage function name for which the program uses none
    /// of the resulting names. The extension can then declare them at any
    /// place in the program. The suffixes `_bt`, `_oc` and `_temp` belong to
    /// the coverage setup.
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
    not(any(feature = "ast-api", feature = "wall-time")),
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
    not(any(feature = "ast-api", feature = "function-identity")),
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
    not(any(feature = "ast-api", feature = "wall-time")),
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
    /// The setup declares it as a function in `program.body`. The initializer
    /// of the variable `coverage` in that function is an expression that gives
    /// the global object. It reads no name that the program makes unusable, so
    /// an extension that needs the global object can use a copy of it.
    pub coverage_function: &'s str,
    /// A number that is higher than each function id of the run.
    pub function_count: usize,
}
