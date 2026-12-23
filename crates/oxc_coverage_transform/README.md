# oxc_coverage_transform

Istanbul-compatible coverage counters as an Oxc AST pass, for a host that owns
the parser and the printer.

> **Stability:** this crate is `0.x` and its API has no stability promise. A
> release can change or remove any public item. The API takes and returns Oxc
> types, so the host must use the same Oxc minor version as this crate: see
> [Oxc version](#oxc-version).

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

## Oxc version

Each version of this crate works with one Oxc minor version:

| `oxc_coverage_transform` | Oxc |
|:-------------------------|:----|
| 0.24 | 0.164 |
| 0.23 | 0.158 |

## Host contract

A host does these steps:

1. Parse the source and build the semantic data.
2. Call `PragmaMap::from_program`. When `PragmaMap::ignore_file` is set, the
   file has an ignore-file hint: stop here and leave the program as it is.
3. Call `CoverageBindings::resolve`.
4. Call `instrument_counters`. It adds the counters and returns the coverage
   records as byte spans.
5. Convert the records to the coverage format of the host and serialize them.
   The JSON text needs a zero for each counter: see
   [Coverage data](#coverage-data).
6. Call `insert_coverage_setup` with that JSON text as a `CoverageJson`.

After step 6, the scoping describes the program. The host can run the next
transform, or print the program, without a new semantic pass. The setup nodes
have empty spans, so the mappings of the source need no adjustment.

The Oxc printer writes no segment for an empty span. However, it gives a line
without a segment the original position of the segment before it. A line of the
setup or a counter can thus have a mapping when the host prints the program.

```rust
use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_coverage_transform::{
    CoverageBindings, CoverageJson, PragmaMap, SetupInputs, TransformInput, TransformOutput,
    insert_coverage_setup, instrument_counters,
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
let TransformOutput { mut scoping, metadata, setup, .. } = instrument_counters(
    &allocator,
    &mut program,
    scoping,
    TransformInput::new(pragmas, &bindings),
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
    &SetupInputs::new(path, "1", "__coverage__", CoverageJson::new(&coverage_json)),
);

let code = Codegen::new().with_scoping(Some(scoping)).build(&program).code;
assert!(code.contains(&format!("++{}().f[0]", bindings.coverage_function())));
```

### Global object in host code

A host can add code of its own that needs the global object. The program can
declare `globalThis`, `global` or `self`, so that code must not read these names
directly. `global_object_expression` builds the expression that the setup uses,
without semantic data. Its documentation gives the context in which the
expression is correct. `program_declares_global_this` tells the host that its
code cannot use the name `globalThis`.

### Coverage data

A counter increments a number that the coverage data already contains. The JSON
text of the host thus needs these maps. The key is the id of the counter, which
is the index of its record in `CoverageMetadata`.

| Map | Value for each id | Ids |
|:----|:------------------|:----|
| `s` | `0` | Each entry of `statements` |
| `f` | `0` | Each entry of `functions` |
| `b` | An array with one `0` for each arm of the branch | Each entry of `branches` |
| `bT` | An array with one `0` for each arm of the branch | Each id in `logical_branch_ids` |

`bT` holds the truthy-value counters. A host needs it only when it sets
`TransformOptions::report_logic`. The setup then has a helper that runs
`++cov_fn().bT[id][arm]`, and that statement throws a `TypeError` when the entry
is absent. The ids in `logical_branch_ids` have gaps, because a branch of
another kind has no truthy-value counter. Use an object for `bT`, and leave it
out when the list is empty:

```rust
use oxc_coverage_transform::CoverageMetadata;

fn truthy_counters(metadata: &CoverageMetadata) -> Option<String> {
    if metadata.logical_branch_ids.is_empty() {
        return None;
    }
    let entries: Vec<String> = metadata
        .logical_branch_ids
        .iter()
        .map(|&id| {
            let zeros = vec!["0"; metadata.branches[id].arms.len()].join(",");
            format!(r#""{id}":[{zeros}]"#)
        })
        .collect();
    Some(format!("{{{}}}", entries.join(",")))
}
```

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
functions. A host passes it with `TransformInput::with_options`. `TransformHooks` lets the host decide on each counter, and lets it
change a function body while the traverse is there. A host with no policy
passes `()`, and the compiler removes each hook call.

The option, input, and record structs are `#[non_exhaustive]`. Use the
constructors and the `with_*` methods, and end a struct pattern with `..`. A new
field then does not break the host. The enums are exhaustive, so a new
`BranchKind` gives a compiler error at each `match` that must handle it.

## More examples

- [`tests/host_contract.rs`][host] runs the steps with different options and
  hooks.
- [`tests/bundler_pipeline.rs`][bundler] runs them after a TypeScript transform,
  as a bundler does.
- [`benches/ast_kernel.rs`][bench] measures them.
- [`PROPOSAL.md`][proposal] describes the part that can move into Oxc.

[host]: https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/tests/host_contract.rs
[bundler]: https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/tests/bundler_pipeline.rs
[bench]: https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/benches/ast_kernel.rs
[proposal]: https://github.com/fallow-rs/oxc-coverage/blob/main/crates/oxc_coverage_transform/PROPOSAL.md
