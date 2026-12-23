//! Behaviour tests for the `oxc_coverage_instrument` public API: the coverage
//! map and instrumented code emitted for every construct that carries a
//! counter, coverage pragmas, raw TypeScript input, source-map composition,
//! V8-to-Istanbul conversion, and the fixture and conformance corpora.

#[cfg(feature = "ast-api")]
mod ast_api;
mod callback_argument_names;
mod common;
mod compat_profile;
mod concise_arrow;
mod conformance;
mod conformance_suite;
#[cfg(feature = "ast-api")]
mod extension;
mod fixture_validation;
#[cfg(feature = "function-identity")]
mod function_identity_overlay;
mod function_names;
mod global_shadow;
mod if_consequent_location;
mod integration;
mod pragma;
mod snapshot;
mod source_maps;
#[cfg(feature = "typescript")]
mod typescript_direct;
#[cfg(feature = "typescript")]
mod typescript_equivalence;
mod v8_to_istanbul;
#[cfg(feature = "wall-time")]
mod wall_time;
