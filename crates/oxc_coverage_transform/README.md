# oxc_coverage_transform

Istanbul-compatible coverage counters as an Oxc AST pass, for a host that owns
the parser and the printer.

> **Stability:** this crate is `0.x` and its API has no stability promise. A
> release can change or remove any public item. The API takes and returns Oxc
> types, so the host must use the same Oxc minor version as this crate.

## Overview

A bundler or a test runner already parses each file, builds its semantic data,
transforms the AST, and prints it. This crate adds coverage to that pipeline as
one more AST pass. The host needs no second parse, no second semantic pass, and
no second print.

The crate is the transform kernel of the oxc-coverage suite. It selects the
statements, functions, and branches, reads the ignore hints, adds the counters,
and inserts the setup that installs the coverage data. It returns the coverage
records as byte spans of the source.

[`oxc_coverage_instrument`](https://crates.io/crates/oxc_coverage_instrument)
is a host of this crate. Use that crate to go from source text to instrumented
code and an Istanbul `FileCoverage`.

## Dependencies

The crate depends on these Oxc crates only:

- `oxc_allocator`
- `oxc_ast`
- `oxc_ast_visit`
- `oxc_semantic`
- `oxc_span`
- `oxc_syntax`
- `oxc_traverse`

It does not use a parser, a printer, a source-map library, a serialization
library, or the Istanbul data model.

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

```rust
use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_coverage_transform::{
    CoverageBindings, CoverageJson, PragmaMap, PreExpandedArrows, SetupInputs, TransformInput,
    TransformOptions, TransformOutput, insert_coverage_setup, instrument_counters,
};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;

let path = "src/pick.js";
let source = "export function pick(a) { return a ? 1 : 2; }";
let allocator = Allocator::default();

// 1. Parse the source and build the semantic data.
let mut program = Parser::new(&allocator, source, SourceType::mjs()).parse().program;
let scoping = SemanticBuilder::new().build(&program).semantic.into_scoping();

// 2. Read the ignore hints.
let (pragmas, _unhandled) = PragmaMap::from_program(&program, source, false);
if pragmas.ignore_file {
    return;
}

// 3. Choose names that the program does not use.
let bindings = CoverageBindings::resolve(path, &scoping, &[]);

// 4. Add the counters.
let TransformOutput { mut scoping, metadata, setup, hooks: () } = instrument_counters(
    &allocator,
    &mut program,
    scoping,
    TransformInput {
        pragmas,
        pre_expanded_arrows: PreExpandedArrows::default(),
        bindings: &bindings,
        options: TransformOptions::default(),
    },
    (),
);
assert_eq!(metadata.functions[0].name, "pick");

// 5. Write the coverage format of the host. This one has the counters only.
let zeros = |count: usize| format!("[{}]", vec!["0"; count].join(","));
let branches: Vec<String> =
    metadata.branches.iter().map(|branch| zeros(branch.arms.len())).collect();
let coverage_json = format!(
    r#"{{"s":{},"f":{},"b":[{}]}}"#,
    zeros(metadata.statements.len()),
    zeros(metadata.functions.len()),
    branches.join(","),
);

// 6. Insert the setup that installs the coverage data.
insert_coverage_setup(
    &allocator,
    &mut program,
    &mut scoping,
    &setup,
    &SetupInputs {
        path,
        hash: "1",
        coverage_variable: "__coverage__",
        coverage_json: CoverageJson::new(&coverage_json),
    },
);

let code = Codegen::new().with_scoping(Some(scoping)).build(&program).code;
assert!(code.contains(&format!("++{}().f[0]", bindings.coverage_function())));
```

### Coverage data

The setup stores the JSON text in one template literal, so its cost does not
grow with the number of AST nodes. A program that declares a root binding
named `JSON` gets the data as an object literal, because that binding can make
the `JSON` object unusable when the setup runs.

`CoverageJson::new` accepts any text and adds the escapes that a template
literal needs. A host whose serializer wrote no backslash, backtick, `$`, or
carriage return uses `CoverageJson::without_template_escapes` and saves that
pass.

### Global object

The setup finds the global object through `globalThis`, `global`, `self`, and
then `this`. A program can declare these names as root bindings:

- The setup leaves a name out when a lexical declaration, an import or a
  function declares it. It keeps a name that only a `var` declares.
- When the program declares `globalThis`, the setup reads `this` before
  `global` and `self`. The last step is `cov_fn.constructor("return this")()`.

That last step needs `unsafe-eval` under a content security policy. It runs
only in strict code, and only when each name of the chain is left out or
`undefined`.

### Host policy

`TransformOptions` selects which counters exist and how the kernel names the
functions. `TransformHooks` lets the host decide on each counter, and lets it
change a function body while the traverse is there. A host with no policy
passes `()`, and the compiler removes each hook call.

## More examples

- [`tests/host_contract.rs`](tests/host_contract.rs) runs the steps with
  different options and hooks.
- [`tests/bundler_pipeline.rs`](tests/bundler_pipeline.rs) runs them after a
  TypeScript transform, as a bundler does.
- [`benches/ast_kernel.rs`](benches/ast_kernel.rs) measures them.
- [`PROPOSAL.md`](PROPOSAL.md) describes the part that can move into Oxc.
