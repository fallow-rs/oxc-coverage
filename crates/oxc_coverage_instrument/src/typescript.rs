//! The TypeScript strip pass, behind the `typescript` feature.
//!
//! This module is the only user of `oxc_transformer`.

use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{Decorator, MethodDefinition, Program};
use oxc_ast_visit::{Visit, VisitMut, walk_mut};
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::{GetSpanMut, SPAN, Span};
use oxc_transformer::{DecoratorOptions, JsxOptions, TransformOptions, Transformer};

use crate::instrument::InstrumentError;

/// Options of the TypeScript strip pass. Needs the `typescript` feature.
///
/// ```
/// use oxc_coverage_instrument::{DecoratorMode, InstrumentOptions, TypeScriptOptions};
///
/// let options = InstrumentOptions::default().with_typescript(Some(
///     TypeScriptOptions::new().with_decorators(DecoratorMode::ExperimentalWithMetadata {
///         strict_null_checks: true,
///     }),
/// ));
///
/// assert!(options.typescript.is_some());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeScriptOptions {
    /// How the strip pass handles decorator syntax.
    ///
    /// Defaults to [`DecoratorMode::PassThrough`]: decorator syntax flows
    /// through verbatim and a downstream tool is responsible for lowering it.
    pub decorators: DecoratorMode,
}

impl TypeScriptOptions {
    /// Options that remove type syntax and leave decorators as they are.
    #[must_use]
    pub const fn new() -> Self {
        Self { decorators: DecoratorMode::PassThrough }
    }

    /// Set [`TypeScriptOptions::decorators`].
    #[must_use]
    pub const fn with_decorators(mut self, decorators: DecoratorMode) -> Self {
        self.decorators = decorators;
        self
    }
}

/// How the TypeScript strip pass handles decorator syntax.
///
/// The Rust API uses a single enum so invalid combinations (e.g. "emit
/// metadata without lowering decorators") are unrepresentable; the
/// upstream `oxc_transformer` decorator pass is gated on legacy-mode being
/// on, and metadata emission is only meaningful when lowering is active.
///
/// The napi surface keeps the optional-boolean shape
/// (`experimentalDecorators`, `emitDecoratorMetadata`, `strictNullChecks`)
/// familiar from `tsconfig.json` and reconstructs this enum on the adapter
/// side, returning a JS `Error` for the invalid combination instead of
/// silently promoting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum DecoratorMode {
    /// Decorator syntax flows through verbatim. A downstream tool (Babel,
    /// tsc, esbuild) is expected to lower it.
    #[default]
    PassThrough,
    /// Lower TypeScript `experimentalDecorators` syntax (the
    /// `@Injectable()` / `@Controller()` style used by NestJS, Angular,
    /// class-validator, TypeORM) into runtime `_decorate(...)` calls. No
    /// `design:type` / `design:paramtypes` / `design:returntype` metadata
    /// is emitted. Mirrors `experimentalDecorators: true` +
    /// `emitDecoratorMetadata: false` in `tsconfig.json`.
    ///
    /// The transformer emits ES module imports from
    /// `@oxc-project/runtime/helpers/*` at the top of the file; consumers
    /// must install `@oxc-project/runtime` (or provide an equivalent
    /// shim).
    Experimental,
    /// Lower experimental decorators AND emit TypeScript-style decorator
    /// metadata (`design:type`, `design:paramtypes`, `design:returntype`)
    /// as `_decorateMetadata(...)` calls alongside each decorated class /
    /// method / property / accessor. Required for NestJS dependency
    /// injection, TypeORM column type inference, and class-validator's
    /// metadata-driven validation. Mirrors `experimentalDecorators: true`
    /// + `emitDecoratorMetadata: true` in `tsconfig.json`.
    ///
    /// Same `@oxc-project/runtime` requirement as [`Self::Experimental`].
    ExperimentalWithMetadata {
        /// Whether the source is compiled under [`strictNullChecks`]. It
        /// decides how a nullable union is written into the emitted
        /// `design:type` metadata. `true` matches `tsc` under `strict`.
        ///
        /// See [TypeScript and decorators](crate#typescript-and-decorators)
        /// for the consumers that read that metadata and why a mismatch is
        /// silent.
        ///
        /// [`strictNullChecks`]: https://www.typescriptlang.org/tsconfig#strictNullChecks
        strict_null_checks: bool,
    },
}

impl DecoratorMode {
    /// Whether legacy decorator lowering should be enabled on the upstream
    /// transformer (i.e. `DecoratorOptions::legacy`).
    #[must_use]
    pub const fn legacy(self) -> bool {
        matches!(self, Self::Experimental | Self::ExperimentalWithMetadata { .. })
    }

    /// Whether `design:type` / `design:paramtypes` / `design:returntype`
    /// metadata should be emitted alongside lowered decorators.
    #[must_use]
    pub const fn emit_metadata(self) -> bool {
        matches!(self, Self::ExperimentalWithMetadata { .. })
    }
}

/// Run `oxc_transformer`'s TypeScript-strip pass on the parsed program in
/// place. The returned scoping describes the stripped program. Surviving nodes
/// retain their original `Span` values, so positions still refer to the
/// original TypeScript source offsets.
///
/// # Errors
///
/// Returns [`InstrumentError::TransformError`] if the transformer reports a
/// diagnostic at error severity. A parameter decorator is not an error with
/// [`DecoratorMode::PassThrough`].
pub fn strip_typescript<'arena>(
    allocator: &'arena Allocator,
    filename: &str,
    program: &mut Program<'arena>,
    options: TypeScriptOptions,
) -> Result<Scoping, InstrumentError> {
    // `with_enum_eval` pre-computes TypeScript enum member values into
    // `Scoping`. The transformer asserts on it when it lowers an `enum`.
    let scoping =
        SemanticBuilder::new().with_enum_eval(true).build(program).semantic.into_scoping();
    // `JsxOptions::default()` calls `JsxOptions::enable()`, which would
    // rewrite `<div>` to `React.createElement` / `_jsx` on `.tsx` input.
    // The strip pass only removes type syntax; JSX must round-trip unchanged
    // so codegen can emit it verbatim. Pin the JSX pass off explicitly.
    // `typescript` is also listed explicitly so a future change to
    // `TransformOptions::default()` cannot silently alter the strip pass.
    //
    // `decorator` defaults to `legacy: false, emit_decorator_metadata: false`,
    // which makes the decorator pass a no-op (syntax flows through verbatim).
    // Callers can opt into legacy lowering and metadata emission via
    // `TypeScriptOptions::decorators`. The transformer reads
    // `strict_null_checks` only while it emits metadata.
    let transform_options = TransformOptions {
        typescript: oxc_transformer::TypeScriptOptions::default(),
        jsx: JsxOptions::disable(),
        decorator: DecoratorOptions {
            legacy: options.decorators.legacy(),
            emit_decorator_metadata: options.decorators.emit_metadata(),
            strict_null_checks: !matches!(
                options.decorators,
                DecoratorMode::ExperimentalWithMetadata { strict_null_checks: false }
            ),
            // Decorators that are not legacy stay in the output for every target.
            lower: Some(false),
        },
        ..TransformOptions::default()
    };
    let transformer = Transformer::new(allocator, Path::new(filename), &transform_options);
    let ret = transformer.build_with_scoping(scoping, program);
    // `diagnostics` carries warnings as well as errors, so gate on error
    // severity: a warning-only transform is not a failure.
    if ret.diagnostics.has_errors() {
        // The transformer rejects each parameter decorator that it does not
        // lower. `DecoratorMode::PassThrough` leaves the decorator to a
        // downstream tool, so that error does not apply.
        let mut accepted = ParameterDecoratorSpans(Vec::new());
        if options.decorators == DecoratorMode::PassThrough {
            accepted.visit_program(program);
        }
        let errors: Vec<_> = ret
            .diagnostics
            .errors()
            .filter(|error| {
                !matches!(error.labels.as_slice(), [label] if accepted.0.contains(&label.span()))
            })
            .map(|error| format!("{error}"))
            .collect();
        if !errors.is_empty() {
            return Err(InstrumentError::TransformError(errors));
        }
    }
    if options.decorators.legacy() {
        GeneratedAccessorBodies.visit_program(program);
    }
    Ok(ret.scoping)
}

/// Clears the span of each statement that the transformer generates for an
/// `accessor` field. The legacy mode replaces the field with a getter and a
/// setter, and each has one statement with the span of the key. The source has
/// no such statement, so it must get no counter.
struct GeneratedAccessorBodies;

impl<'a> VisitMut<'a> for GeneratedAccessorBodies {
    fn visit_method_definition(&mut self, method: &mut MethodDefinition<'a>) {
        // The body of a method in the source starts after the key. The body of
        // a generated method has the span of the field.
        if let Some(body) = &mut method.value.body
            && body.span == method.span
        {
            for statement in &mut body.statements {
                *statement.span_mut() = SPAN;
            }
        }
        walk_mut::walk_method_definition(self, method);
    }
}

/// The spans of the parameter decorators in a program.
struct ParameterDecoratorSpans(Vec<Span>);

impl ParameterDecoratorSpans {
    fn add(&mut self, decorators: &[Decorator<'_>]) {
        self.0.extend(decorators.iter().map(|decorator| decorator.span));
    }
}

impl<'a> Visit<'a> for ParameterDecoratorSpans {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        match kind {
            AstKind::FormalParameter(parameter) => self.add(&parameter.decorators),
            AstKind::FormalParameterRest(parameter) => self.add(&parameter.decorators),
            _ => {}
        }
    }
}
