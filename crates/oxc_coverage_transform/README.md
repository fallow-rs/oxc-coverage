# oxc_coverage_transform

This crate is the dependency boundary of the coverage transform kernel. It is
not published.

The kernel sources are in `crates/oxc_coverage_instrument/src/kernel/`.
`oxc_coverage_instrument` compiles that directory as its private `kernel`
module. This crate compiles the same directory, through a `#[path]` module in
`src/lib.rs`, with the kernel dependency set only:

- `oxc_allocator`
- `oxc_ast`
- `oxc_ast_visit`
- `oxc_semantic`
- `oxc_span`
- `oxc_syntax`
- `oxc_traverse`

A kernel file that uses a parser, a printer, a source-map library, a
serialization library, or the Istanbul data model does not compile here.
`tests/dependency_policy.rs` also fails when a kernel file names an extension
of `oxc_coverage_instrument`, such as wall-time instrumentation.

## Host contract

A host does these steps:

1. Parse the source and build the semantic data.
2. Call `PragmaMap::from_program`. When `PragmaMap::ignore_file` is set, the
   file has an ignore-file hint: stop here and leave the program as it is.
3. Call `CoverageBindings::resolve`.
4. Call `instrument_counters`. It adds the counters and returns the coverage
   records as byte spans.
5. Convert the records to the coverage format of the host and serialize them.
6. Call `insert_coverage_setup` with that JSON text as a `CoverageJson`.

After step 6, the scoping describes the program. The host can run the next
transform, or print the program, without a new semantic pass. The setup nodes
have empty spans, so the printer emits no source-map segment for them.

The setup stores the JSON text in one template literal, so its cost does not
grow with the number of AST nodes. A program that declares a root binding
named `JSON` gets the data as an object literal, because that binding can make
the `JSON` object unusable when the setup runs. `CoverageJson::new` accepts any text and
adds the escapes that a template literal needs. A host whose serializer wrote
no backslash, backtick, `$`, or carriage return uses
`CoverageJson::without_template_escapes` and saves that pass.

The setup finds the global object through `globalThis`, `global`, `self`, and
then `this`. A program can declare these names as root bindings:

- The setup leaves a name out when a lexical declaration, an import or a
  function declares it. It keeps a name that only a `var` declares.
- When the program declares `globalThis`, the setup reads `this` before
  `global` and `self`. The last step is `cov_fn.constructor("return this")()`.

That last step needs `unsafe-eval` under a content security policy. It runs
only in strict code, and only when each name of the chain is left out or
`undefined`.

`tests/host_contract.rs` runs these steps. `tests/bundler_pipeline.rs` runs
them after a TypeScript transform, as a bundler does. `benches/ast_kernel.rs`
measures them. `PROPOSAL.md` describes the part that can move into Oxc.
