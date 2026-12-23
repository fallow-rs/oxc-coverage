//! The extensions of this crate as one [`InstrumentExtension`]: wall-time
//! sampling (`wall-time` feature) and the `x_fallow_functionMap` overlay
//! (`function-identity` feature).

use crate::extension::InstrumentExtension;
use crate::instrument::{InstrumentError, InstrumentOptions};

/// The extensions that `options` select.
#[cfg(any(feature = "function-identity", feature = "wall-time"))]
#[cfg_attr(
    not(feature = "wall-time"),
    expect(clippy::unnecessary_wraps, reason = "only wall-time options can be invalid")
)]
pub fn in_tree_extensions<'a>(
    options: &InstrumentOptions,
) -> Result<impl InstrumentExtension<'a> + use<'a>, InstrumentError> {
    Ok(selected::InTreeExtensions {
        #[cfg(feature = "wall-time")]
        wall_time: options.wall_time.map(crate::wall_time::WallTimePass::new).transpose()?,
        #[cfg(feature = "function-identity")]
        function_identity_overlay: options.function_identity_overlay,
        arena: std::marker::PhantomData,
    })
}

/// A build without an extension feature has no extension.
#[cfg(not(any(feature = "function-identity", feature = "wall-time")))]
#[expect(clippy::unnecessary_wraps, reason = "keeps the signature of its counterpart")]
pub const fn in_tree_extensions<'a>(
    _options: &InstrumentOptions,
) -> Result<impl InstrumentExtension<'a> + use<'a>, InstrumentError> {
    Ok(())
}

#[cfg(any(feature = "function-identity", feature = "wall-time"))]
mod selected {
    use std::marker::PhantomData;

    #[cfg(feature = "wall-time")]
    use oxc_allocator::Allocator;
    #[cfg(feature = "wall-time")]
    use oxc_ast::ast::{ArrowFunctionExpression, FunctionBody, Program};
    #[cfg(feature = "wall-time")]
    use oxc_coverage_transform::CoverageState;
    #[cfg(feature = "function-identity")]
    use oxc_coverage_types::FileCoverage;
    #[cfg(feature = "wall-time")]
    use oxc_traverse::TraverseCtx;

    #[cfg(feature = "function-identity")]
    use crate::extension::CoverageMapFacts;
    use crate::extension::InstrumentExtension;
    #[cfg(feature = "wall-time")]
    use crate::extension::{SetupSite, TransformSite};
    #[cfg(feature = "wall-time")]
    use crate::wall_time::WallTimePass;

    pub struct InTreeExtensions<'a> {
        #[cfg(feature = "wall-time")]
        pub wall_time: Option<WallTimePass<'a>>,
        #[cfg(feature = "function-identity")]
        pub function_identity_overlay: bool,
        pub arena: PhantomData<&'a ()>,
    }

    impl<'a> InstrumentExtension<'a> for InTreeExtensions<'a> {
        #[cfg(feature = "wall-time")]
        fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
            self.wall_time.as_ref().map_or(&[], WallTimePass::reserved_binding_suffixes)
        }

        #[cfg(feature = "wall-time")]
        fn begin(&mut self, allocator: &'a Allocator, site: &TransformSite<'_>) {
            if let Some(wall_time) = &mut self.wall_time {
                wall_time.begin(allocator, site);
            }
        }

        #[cfg(feature = "wall-time")]
        fn enter_function_body(&mut self, function_id: Option<usize>) {
            if let Some(wall_time) = &mut self.wall_time {
                wall_time.enter_function_body(function_id);
            }
        }

        #[cfg(feature = "wall-time")]
        fn exit_function_body(
            &mut self,
            body: &mut FunctionBody<'a>,
            ctx: &mut TraverseCtx<'a, CoverageState>,
        ) {
            if let Some(wall_time) = &mut self.wall_time {
                wall_time.exit_function_body(body, ctx);
            }
        }

        #[cfg(feature = "wall-time")]
        fn exit_arrow_function_expression(
            &mut self,
            arrow: &mut ArrowFunctionExpression<'a>,
            ctx: &mut TraverseCtx<'a, CoverageState>,
        ) {
            if let Some(wall_time) = &mut self.wall_time {
                wall_time.exit_arrow_function_expression(arrow, ctx);
            }
        }

        #[cfg(feature = "function-identity")]
        fn coverage_map(&mut self, coverage_map: &mut FileCoverage, facts: CoverageMapFacts) {
            if self.function_identity_overlay {
                crate::function_identity::add_overlay(coverage_map, facts);
            }
        }

        #[cfg(feature = "wall-time")]
        fn after_setup(
            &mut self,
            allocator: &'a Allocator,
            program: &mut Program<'a>,
            site: &SetupSite<'_>,
        ) -> bool {
            self.wall_time
                .as_mut()
                .is_some_and(|wall_time| wall_time.after_setup(allocator, program, site))
        }
    }
}
