//! Stand-in for `wall_time.rs` in a build without the `wall-time` feature.
//!
//! Each item has the signature of its counterpart and an empty body, so the
//! callers need no `cfg` attribute and the compiler removes every call. A core
//! build has no wall-time field, branch, or helper text.

use std::marker::PhantomData;

use oxc_allocator::Allocator;
use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody};
use oxc_coverage_transform::CoverageState;
use oxc_traverse::TraverseCtx;

/// Zero-sized counterpart of the wall-time part of the transform hooks.
pub struct WallTimePass<'a>(PhantomData<&'a ()>);

#[expect(
    clippy::unused_self,
    clippy::needless_pass_by_ref_mut,
    reason = "each method keeps the signature of its counterpart in `wall_time.rs`"
)]
impl<'a> WallTimePass<'a> {
    #[inline]
    pub const fn new(_allocator: &'a Allocator, _cov_fn_name: &str, _enabled: bool) -> Self {
        Self(PhantomData)
    }

    #[inline]
    pub const fn enter_function_body(&mut self, _function_id: Option<usize>) {}

    #[inline]
    pub const fn exit_function_body(
        &mut self,
        _body: &mut FunctionBody<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
    }

    #[inline]
    pub const fn exit_arrow_function_expression(
        &mut self,
        _arrow: &mut ArrowFunctionExpression<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
    }
}

/// Counterpart of the values that the wall-time helpers name. A core build
/// reads none of them.
#[expect(dead_code, reason = "keeps the fields of its counterpart in `wall_time.rs`")]
pub struct HelperSite<'s> {
    pub path: &'s str,
    pub coverage_hash: &'s str,
    pub cov_fn_name: &'s str,
    pub function_count: usize,
}

/// No-op counterparts of the wall-time entry points of `instrument.rs`.
pub mod hooks {
    use oxc_allocator::Allocator;
    use oxc_ast::ast::Program;

    use super::HelperSite;
    use crate::instrument::{InstrumentError, InstrumentOptions};

    /// A core build has no wall-time option to validate.
    #[inline]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "keeps the signature of its counterpart in `wall_time.rs`"
    )]
    pub const fn validate_options(_options: &InstrumentOptions) -> Result<(), InstrumentError> {
        Ok(())
    }

    /// A core build never wraps a function body.
    #[inline]
    pub const fn is_enabled(_options: &InstrumentOptions) -> bool {
        false
    }

    /// A core build declares no wall-time helper binding.
    #[inline]
    pub const fn reserved_binding_suffixes(
        _options: &InstrumentOptions,
    ) -> &'static [&'static str] {
        &[]
    }

    /// A core build inserts nothing after the coverage setup.
    #[inline]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "keeps the signature of its counterpart in `wall_time.rs`"
    )]
    pub const fn insert_helpers<'a>(
        _allocator: &'a Allocator,
        _program: &mut Program<'a>,
        _index: usize,
        _options: &InstrumentOptions,
        _site: &HelperSite<'_>,
    ) -> Result<bool, InstrumentError> {
        Ok(false)
    }
}
