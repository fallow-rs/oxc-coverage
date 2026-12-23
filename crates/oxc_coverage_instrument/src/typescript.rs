//! Options of the TypeScript strip pass.

/// Options of the TypeScript strip pass.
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
    /// shim). See the README for details and troubleshooting.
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
