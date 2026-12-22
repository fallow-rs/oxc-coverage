//! Stand-in for `wall_time.rs` in a build without the `wall-time` feature.
//!
//! Each item has the signature of its counterpart and an empty body, so the
//! callers need no `cfg` attribute and the compiler removes every call. A core
//! build has no wall-time field, branch, or helper text.

use std::marker::PhantomData;

use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody};
use oxc_traverse::TraverseCtx;

use super::CoverageState;

/// Zero-sized counterpart of the wall-time traverse state.
pub(super) struct WallTimePass<'a>(PhantomData<&'a ()>);

#[expect(
    clippy::unused_self,
    clippy::needless_pass_by_ref_mut,
    reason = "each method keeps the signature of its counterpart in `wall_time.rs`"
)]
impl<'a> WallTimePass<'a> {
    #[inline]
    pub(super) fn new(
        _allocator: &'a oxc_allocator::Allocator,
        _cov_fn_name: &str,
        _enabled: bool,
    ) -> Self {
        Self(PhantomData)
    }

    #[inline]
    pub(super) fn enter_function_body(&mut self, _fn_id: Option<usize>) {}

    #[inline]
    pub(super) fn exit_function_body(
        &mut self,
        _body: &mut FunctionBody<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
    }

    #[inline]
    pub(super) fn exit_arrow_function_expression(
        &mut self,
        _arrow: &mut ArrowFunctionExpression<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
    }
}

/// No-op counterparts of the wall-time entry points of `instrument.rs`.
pub mod hooks {
    use oxc_coverage_types::FileCoverage;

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

    /// A core build appends nothing to the coverage setup.
    #[inline]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "keeps the signature of its counterpart in `wall_time.rs`"
    )]
    pub const fn append_preamble(
        _preamble: &mut String,
        _options: &InstrumentOptions,
        _coverage_map: &FileCoverage,
        _coverage_hash: &str,
        _cov_fn_name: &str,
        _transform_fn_count: usize,
    ) -> Result<(), InstrumentError> {
        Ok(())
    }
}
