# Proposal: an Oxc coverage transform

Status: draft for review by the Oxc, Rolldown, and Vitest maintainers. No part
of this proposal is accepted.

This note describes the part of `oxc-coverage-instrument` that can move into
the Oxc repository, and the part that stays here. The code that the note
describes is this crate, `oxc_coverage_transform`.

## Placement and name

The kernel is one AST pass. A possible home is a crate `oxc_coverage` next to
`oxc_transformer`, or a module of `oxc_transformer` behind an option. The name
and the home are the decision of the Oxc maintainers.

## Responsibility

| Concern | Oxc kernel | This repository |
|:--------|:-----------|:----------------|
| Statement, function, and branch selection | yes | no |
| Counter and helper insertion into the AST | yes | no |
| `istanbul ignore`, `v8 ignore`, and `c8 ignore` hints | yes | no |
| Setup statements that install the coverage data | yes | no |
| Symbols and references of every inserted identifier | yes | no |
| Records as byte spans of the host source | yes | no |
| Conversion of spans to lines and UTF-16 columns | no | yes |
| Istanbul `FileCoverage` and its JSON form | no | yes |
| Input and output source-map composition | no | yes |
| V8 range conversion | no | yes |
| Reporters and the report tree | no | yes |
| CLI, N-API, WASI, and the Vitest adapter | no | yes, until a host calls the kernel |
| `x_fallow_functionMap` identities and wall-time counters | no | yes, in an extension of the instrumenter |

Reporters, source-map remapping, V8 conversion, runtime bindings, and the
fallow identities do not belong in Oxc.

## Host inputs and returned state

The host gives the kernel:

- the allocator and the `Program`, which the kernel mutates,
- the `Scoping` of that program, which the kernel takes and returns,
- the ignore hints (`PragmaMap::from_program` reads the comments). The host
  does not call the kernel for a file with an ignore-file hint
  (`PragmaMap::ignore_file`),
- the generated names (`CoverageBindings::resolve` avoids program names),
- `TransformOptions`, and an implementation of `TransformHooks` (`()` is the
  no-op implementation).

`instrument_counters` returns the scoping, `CoverageMetadata`, and
`SetupBindings`. The host converts the metadata to its coverage format, then
calls `insert_coverage_setup` with the serialized coverage data.

## Ownership

- Scopes, symbols, references: the kernel declares the root symbols for the
  coverage function and its helpers before the traversal. Each counter is a
  bound reference. The setup adds its scopes and symbols to the same scoping.
  The returned scoping has the scopes, symbols, bindings and resolved
  references of a new semantic pass on the output. A generated reference
  records the scope that holds it. A reference of the program that moves into
  a generated block keeps the scope that it had, as it does after
  `insert_scope_below_statement` in an Oxc transform.
- Comments: the kernel reads them and does not change them.
- Source text: the kernel reads it for the ignore hints only.
- Spans: an inserted node has an empty span, so a printer emits no source-map
  segment for it. A record is a `Span` of the host source. The kernel does not
  compute lines or columns.

## Options

These options change which counters exist, so they belong to the transform:
`report_logic`, `track_optional_chain`, `track_logical_assignment`,
`istanbul_compat`,
`ignore_class_methods`, `name_callback_arguments`, `if_consequent_location`,
`record_private_methods`, `record_arm_bodies`.

These decisions belong to the host: the file path, the coverage variable, the
hash of the coverage data, the source-map composition, the content of the
coverage data, and the function identities.

## Dependencies

The kernel uses `oxc_allocator`, `oxc_ast`, `oxc_ast_visit`, `oxc_semantic`,
`oxc_span`, `oxc_syntax`, and `oxc_traverse`. It does not use a parser, a
printer, `serde`, `sha2`, a source-map library, or the coverage data model. The
manifest lists these crates only, so code that uses another crate does not
compile.
`scripts/check-feature-boundaries.mjs` checks the manifest and the dependency
tree.

## Compatibility

Inside Oxc, the kernel follows the Oxc version and has no separate stability
promise. This repository keeps the Istanbul conformance suite as the contract:
the coverage-map fields of the strict profile must equal those of
`istanbul-lib-instrument` on the shared corpus. After the move, this repository
depends on the Oxc crate and keeps only the adapter in
`crates/oxc_coverage_instrument/src/adapter.rs`.

## A bundler host

`tests/bundler_pipeline.rs` is a host with the pipeline of a bundler:

1. Parse the TypeScript source.
2. Build the semantic data one time.
3. Lower the TypeScript syntax with `oxc_transformer`.
4. Call the kernel with the scoping that step 3 returns, unless the file has an
   ignore-file hint.
5. Print one time, with a source map.

The records point into the TypeScript source, and the printed module runs and
counts. The host needs no second parse, no second semantic pass, and no second
print.

For Rolldown and Vitest, the proposed data flow is:

| Step | Owner |
|:-----|:------|
| Select the files to cover (include, exclude, virtual modules) | Vitest coverage provider |
| Pass the coverage variable and the strict Istanbul profile | Vitest coverage provider |
| Run plugin transforms and compose their source maps | Vite and Rolldown |
| Run the kernel as the last AST stage before the printer | Rolldown |
| Convert records to Istanbul locations through the map chain | Rolldown, at its native boundary |
| Collect, merge, apply thresholds, and report | Vitest coverage provider |
| Fall back to the external instrumenter when the host has no kernel | Vitest coverage provider |

Open questions for the maintainers:

- Does the pass run before or after the user plugins for a given file?
- Which API returns the records to the coverage provider?
- Can a Vite pipeline without Rolldown use the same capability?

Rolldown uses a newer Oxc release than this repository. A Rolldown prototype
needs the same Oxc version on both sides first.
