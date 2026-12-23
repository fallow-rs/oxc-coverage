//! The host contract of `instrument_program`: a host parses once, builds
//! semantic data once, instruments, and then transforms or prints the program
//! with the returned scoping.

use std::cell::Cell;
use std::path::Path;

use cow_utils::CowUtils;
use oxc_allocator::Allocator;
use oxc_ast::ast::{BindingIdentifier, IdentifierReference, Program};
use oxc_ast_visit::Visit;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_coverage_instrument::{
    CompatProfile, InputMapCoverage, InputSourceMap, InstrumentError, InstrumentOptions,
    InstrumentProgramResult, RangeEnds, instrument, instrument_program,
};
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::SourceType;
use oxc_syntax::scope::{ScopeFlags, ScopeId};

use crate::common::eval_in_node_worker;

/// One host input: a source, its file name, and the options.
struct Case {
    name: &'static str,
    source: &'static str,
    options: InstrumentOptions,
}

/// A program that declares every global the setup and its helpers read.
const SHADOWED_GLOBALS: &str = "const globalThis = 1, global = 2, self = 3, Object = 4, Array = 5, JSON = 6;\nconst both = (a) => a || 0;\nboth(1);";

fn cases() -> Vec<Case> {
    let default = InstrumentOptions::default;
    vec![
        Case { name: "empty", source: "", options: default() },
        Case { name: "directive only", source: "'use strict';", options: default() },
        Case {
            name: "functions",
            source: "function answer(a = 1) { return a ? 42 : 0; }\nconst twice = (x) => x * 2;\nanswer(twice(2));",
            options: default(),
        },
        Case {
            name: "optional chain",
            source: "const value = globalThis.a?.b ?? 3;\nif (value) { value.c?.(); }",
            options: default(),
        },
        Case {
            name: "logic",
            source: "const pick = (a, b) => (a && b) || [];\npick(1, 2);",
            options: default().with_report_logic(true),
        },
        Case {
            name: "hashbang and directives",
            source: "#!/usr/bin/env node\n'use strict';\n'use custom';\nfunction main() { return 1; }\nmain();",
            options: default(),
        },
        Case {
            name: "scopes in statements that get a block",
            source: "function run(a, list) {\n  if (a) for (let i = 0; i < 1; i++) list.push(() => i);\n  else if (list) list.push(function named() { return a; });\n  for (const item of list) if (item) (() => item)();\n  while (a) a = ((b) => { let c = b; return c; })(0);\n  do try { a(); } catch (error) { list.push(error); } while (a);\n  switch (a) { case 1: { let d = a; list.push(d); } default: list.push(() => a); }\n}\nrun(0, []);",
            options: default(),
        },
        Case {
            name: "class members",
            source: "class Box { static count = 0; #size = 1; get size() { return this.#size; } }\nnew Box().size;",
            options: default(),
        },
        Case {
            name: "program bindings named like the globals of the setup",
            source: "var Object = globalThis.Object, Array = globalThis.Array;\nconst self = 1, global = 2, JSON = 3;\nconst both = (a) => a || self || global || JSON;",
            options: default().with_report_logic(true),
        },
        Case {
            name: "program bindings named like every global of the setup",
            source: SHADOWED_GLOBALS,
            options: default().with_report_logic(true),
        },
        Case {
            name: "program var named like a global of the setup",
            source: "var globalThis, self;\nconsole.log('ok');",
            options: default(),
        },
        Case {
            name: "custom coverage variable",
            source: "label: for (const item of [1, 2]) { if (item) continue label; }",
            options: default().with_coverage_variable("__custom_coverage__".to_string()),
        },
    ]
}

fn file_name(case: &Case) -> String {
    format!("{}.js", case.name.cow_replace(' ', "-"))
}

/// Parse and instrument as a host does: one parse, one semantic pass.
fn instrument_as_host<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    filename: &str,
    options: &InstrumentOptions,
) -> (Program<'a>, InstrumentProgramResult) {
    instrument_as_host_with_type(allocator, source, filename, SourceType::cjs(), options)
}

fn instrument_as_host_with_type<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    filename: &str,
    source_type: SourceType,
    options: &InstrumentOptions,
) -> (Program<'a>, InstrumentProgramResult) {
    let mut parsed = Parser::new(allocator, source, source_type).parse();
    assert!(!parsed.diagnostics.has_errors(), "{filename}: the source parses");
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let result =
        instrument_program(allocator, &mut parsed.program, scoping, source, filename, options)
            .expect("instrument parsed program");
    (parsed.program, result)
}

pub fn print(program: &Program<'_>, scoping: Scoping, source: &str) -> String {
    Codegen::new().with_source_text(source).with_scoping(Some(scoping)).build(program).code
}

#[test]
fn host_output_equals_the_output_of_the_source_api() {
    for case in cases() {
        let filename = file_name(&case);
        let options = case
            .options
            .clone()
            .with_source_type(Some(oxc_coverage_instrument::InstrumentSourceType::CommonJs));
        let allocator = Allocator::default();
        let (program, result) = instrument_as_host(&allocator, case.source, &filename, &options);
        let from_source = instrument(case.source, &filename, &options).expect("instrument source");

        assert!(result.instrumented, "{}", case.name);
        assert_eq!(result.coverage_map_json(), from_source.coverage_map_json(), "{}", case.name);
        assert_eq!(print(&program, result.scoping, case.source), from_source.code, "{}", case.name);
    }
}

/// What a semantic pass knows about a program, in the order a visitor reads
/// it. Ids are left out, because two passes can number the same program
/// differently.
#[derive(Debug, PartialEq, Eq)]
pub struct SemanticFacts {
    scopes: usize,
    symbols: usize,
    references: usize,
    unresolved: Vec<String>,
    /// Each scope: depth, flags, number of bindings.
    scope_nodes: Vec<(usize, ScopeFlags, usize)>,
    /// Each binding identifier: name, symbol name, depth of its scope, number
    /// of references to the symbol, and whether the scope has the binding.
    bindings: Vec<(String, String, usize, usize, bool)>,
    identifiers: Vec<IdentifierFact>,
}

/// The semantic data of one identifier reference.
#[derive(Debug, PartialEq, Eq)]
struct IdentifierFact {
    name: String,
    read: bool,
    write: bool,
    /// The symbol of a resolved reference: its name and the depth of its
    /// scope.
    resolved: Option<(String, usize)>,
    /// The depth of the scope of a generated reference.
    generated_scope: Option<usize>,
}

struct FactCollector<'s> {
    scoping: &'s Scoping,
    facts: SemanticFacts,
}

impl FactCollector<'_> {
    fn depth(&self, scope: ScopeId) -> usize {
        self.scoping.scope_ancestors(scope).count()
    }
}

impl<'a> Visit<'a> for FactCollector<'_> {
    fn enter_scope(&mut self, _flags: ScopeFlags, scope_id: &Cell<Option<ScopeId>>) {
        let scope = scope_id.get().expect("every scope node has a scope id");
        self.facts.scope_nodes.push((
            self.depth(scope),
            self.scoping.scope_flags(scope),
            self.scoping.get_bindings(scope).len(),
        ));
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        let symbol = it.symbol_id.get().expect("every binding identifier has a symbol id");
        let scope = self.scoping.symbol_scope_id(symbol);
        self.facts.bindings.push((
            it.name.to_string(),
            self.scoping.symbol_name(symbol).to_string(),
            self.depth(scope),
            self.scoping.get_resolved_reference_ids(symbol).len(),
            self.scoping.get_binding(scope, it.name) == Some(symbol),
        ));
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let id = it.reference_id.get().expect("every identifier reference has a reference id");
        let reference = self.scoping.get_reference(id);
        let resolved = reference.symbol_id().map(|symbol| {
            (
                self.scoping.symbol_name(symbol).to_string(),
                self.depth(self.scoping.symbol_scope_id(symbol)),
            )
        });
        // Oxc keeps the scope of a reference that a transform moves into a
        // new block, so only a generated reference has an exact scope. A
        // generated node has an empty span.
        let generated_scope = it.span.is_empty().then(|| self.depth(reference.scope_id()));
        self.facts.identifiers.push(IdentifierFact {
            name: it.name.to_string(),
            read: reference.is_read(),
            write: reference.is_write(),
            resolved,
            generated_scope,
        });
    }
}

pub fn semantic_facts(program: &Program<'_>, scoping: &Scoping) -> SemanticFacts {
    let mut unresolved: Vec<String> = scoping
        .root_unresolved_references()
        .iter()
        .map(|(name, references)| format!("{name} x{}", references.len()))
        .collect();
    unresolved.sort();
    let mut collector = FactCollector {
        scoping,
        facts: SemanticFacts {
            scopes: scoping.scopes_len(),
            symbols: scoping.symbols_len(),
            references: scoping.references_len(),
            unresolved,
            scope_nodes: Vec::new(),
            bindings: Vec::new(),
            identifiers: Vec::new(),
        },
    };
    collector.visit_program(program);
    collector.facts
}

#[test]
fn returned_scoping_equals_a_new_semantic_pass() {
    for case in cases() {
        let filename = file_name(&case);
        let allocator = Allocator::default();
        let (program, result) =
            instrument_as_host(&allocator, case.source, &filename, &case.options);

        let maintained = semantic_facts(&program, &result.scoping);
        // The new pass writes its own ids into the nodes, so it runs second.
        let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
        assert_eq!(maintained, semantic_facts(&program, &rebuilt), "{}", case.name);
    }
}

#[test]
fn no_setup_reference_resolves_to_a_binding_of_the_program() {
    let allocator = Allocator::default();
    let options = InstrumentOptions::default().with_report_logic(true);
    let (_, result) = instrument_as_host(&allocator, SHADOWED_GLOBALS, "__proto__", &options);
    for name in ["globalThis", "global", "self", "Object", "Array", "JSON"] {
        let symbol =
            result.scoping.get_root_binding(name.into()).expect("the program declares the name");
        assert_eq!(result.scoping.get_resolved_reference_ids(symbol).len(), 0, "{name}");
    }
}

/// A program that declares the host globals which the setup reads.
const DECLARED_GLOBALS: &str =
    "declare const globalThis: any, Object: any, Array: any;\nconsole.log(1 || 2);";

/// A `declare` statement describes the host global, so the setup still reads
/// it. A host can run the TypeScript transform after the instrumentation. The
/// statement is then in the program, and each read resolves to its symbol.
#[test]
fn a_setup_read_resolves_to_a_typescript_declare_statement() {
    let allocator = Allocator::default();
    let options = InstrumentOptions::default().with_report_logic(true);
    let (program, result) = instrument_as_host_with_type(
        &allocator,
        DECLARED_GLOBALS,
        "a.ts",
        SourceType::ts(),
        &options,
    );

    let maintained = semantic_facts(&program, &result.scoping);
    let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
    assert_eq!(maintained, semantic_facts(&program, &rebuilt));
}

/// The conformance corpus has the constructs that get a counter. Each of them
/// must leave the scoping of a new semantic pass.
#[test]
fn returned_scoping_equals_a_new_semantic_pass_on_the_conformance_corpus() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/fixtures");
    let mut files: Vec<_> = std::fs::read_dir(&fixtures)
        .expect("fixture directory")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "the corpus has JavaScript fixtures");

    let profiles = [
        InstrumentOptions::default(),
        InstrumentOptions::default().with_report_logic(true),
        InstrumentOptions::default().with_compat(Some(CompatProfile::Istanbul)),
    ];
    for file in files {
        let source = std::fs::read_to_string(&file).expect("fixture source");
        let filename = file.file_name().expect("fixture name").to_string_lossy();
        for (profile, options) in profiles.iter().enumerate() {
            let allocator = Allocator::default();
            let (program, result) = instrument_as_host_with_type(
                &allocator,
                &source,
                &filename,
                SourceType::unambiguous(),
                options,
            );

            let maintained = semantic_facts(&program, &result.scoping);
            let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
            assert_eq!(
                maintained,
                semantic_facts(&program, &rebuilt),
                "{filename}, profile {profile}"
            );
        }
    }
}

#[test]
fn host_output_runs_and_counts() {
    let source = "function answer(a) { return a ?? 42; }\nanswer();\nanswer(1);";
    let filename = "host-run.js";
    let allocator = Allocator::default();
    let options = InstrumentOptions::default().with_report_logic(true);
    let (program, result) = instrument_as_host(&allocator, source, filename, &options);
    let code = print(&program, result.scoping, source);

    let run = eval_in_node_worker(&format!(
        "{code}\nconst file = globalThis.__coverage__[{filename:?}];\n\
         console.log(JSON.stringify([file.f, file.b, file.bT, file.hash === undefined]));"
    ));
    assert!(run.ok, "{}\n{code}", run.stderr);
    assert_eq!(run.stdout.trim(), r#"[{"0":2},{"0":[2,1]},{"0":[1,1]},false]"#, "{code}");
}

#[test]
fn setup_follows_the_hashbang_and_the_directives() {
    let source = "#!/usr/bin/env node\n'use strict';\nfunction main() { return 1; }\nmain();";
    let allocator = Allocator::default();
    let (program, result) =
        instrument_as_host(&allocator, source, "cli.js", &InstrumentOptions::default());
    let code = print(&program, result.scoping, source);

    assert_eq!(program.directives.len(), 1);
    let setup = code.find("function cov_").expect("setup");
    assert!(code.starts_with("#!/usr/bin/env node\n"), "{code}");
    assert!(code.find("\"use strict\"").or_else(|| code.find("'use strict'")).unwrap() < setup);
    assert!(setup < code.find("function main").unwrap(), "{code}");
}

#[test]
fn setup_nodes_get_no_source_map_segment() {
    let source = "function main() { return 1; }\nmain();";
    let allocator = Allocator::default();
    let (program, result) =
        instrument_as_host(&allocator, source, "map.js", &InstrumentOptions::default());
    let printed = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some("map.js".into()),
            ..CodegenOptions::default()
        })
        .with_source_text(source)
        .with_scoping(Some(result.scoping))
        .build(&program);
    let map = printed.map.expect("source map");

    let first_user_line =
        printed.code.lines().position(|line| line.starts_with("function main")).unwrap();
    let first_mapped_line =
        map.get_tokens().map(|token| token.get_dst_line() as usize).min().expect("tokens");
    assert_eq!(first_mapped_line, first_user_line, "{}", printed.code);
}

#[test]
fn an_ignored_file_stays_unchanged() {
    let source = "/* istanbul ignore file */\nfunction ignored() { return 1; }";
    let allocator = Allocator::default();
    let mut parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    assert!(!parsed.diagnostics.has_errors());
    let before = Codegen::new().build(&parsed.program).code;
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();

    let result = instrument_program(
        &allocator,
        &mut parsed.program,
        scoping,
        source,
        "ignored.js",
        &InstrumentOptions::default(),
    )
    .expect("instrument ignored program");

    assert!(!result.instrumented);
    assert_eq!(Codegen::new().build(&parsed.program).code, before);
    assert!(result.coverage_map.statement_map.is_empty());
    assert!(result.coverage_map.fn_map.is_empty());
    assert!(result.coverage_map.branch_map.is_empty());
}

#[test]
fn ast_api_rejects_an_invalid_coverage_variable() {
    let source = "answer();";
    let allocator = Allocator::default();
    let mut parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    assert!(!parsed.diagnostics.has_errors());
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let options = InstrumentOptions::default().with_coverage_variable("not.valid".to_string());

    let result = instrument_program(
        &allocator,
        &mut parsed.program,
        scoping,
        source,
        "invalid-option.js",
        &options,
    );

    assert!(matches!(result, Err(InstrumentError::InvalidCoverageVariable(_))));
}

/// A host that runs `oxc_transformer` after the instrumentation. The
/// `typescript` feature owns that dependency.
#[cfg(feature = "typescript")]
mod later_transform {
    use std::path::Path;

    use oxc_allocator::Allocator;
    use oxc_codegen::Codegen;
    use oxc_coverage_instrument::InstrumentOptions;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;
    use oxc_transformer::{TransformOptions, Transformer};

    use super::{
        DECLARED_GLOBALS, cases, file_name, instrument_as_host, instrument_as_host_with_type, print,
    };

    #[test]
    fn a_typescript_transform_keeps_the_setup_reads_of_declared_globals() {
        let allocator = Allocator::default();
        let options = InstrumentOptions::default().with_report_logic(true);
        let (mut program, result) = instrument_as_host_with_type(
            &allocator,
            DECLARED_GLOBALS,
            "a.ts",
            SourceType::ts(),
            &options,
        );

        let lowered = Transformer::new(&allocator, Path::new("a.ts"), &TransformOptions::default())
            .build_with_scoping(result.scoping, &mut program);
        let code = print(&program, lowered.scoping, DECLARED_GLOBALS);
        for read in ["? globalThis : typeof global", " Object.keys(", "Array.isArray("] {
            assert!(code.contains(read), "{read}: {code}");
        }
    }

    #[test]
    fn a_later_transform_needs_no_new_semantic_pass() {
        let transform_options = TransformOptions::from_target("es2015").expect("known target");
        for case in cases() {
            let filename = file_name(&case);

            // The host path: instrument, then lower with the returned scoping.
            let allocator = Allocator::default();
            let (mut program, result) =
                instrument_as_host(&allocator, case.source, &filename, &case.options);
            let instrumented = Codegen::new().with_source_text(case.source).build(&program).code;
            let lowered = Transformer::new(&allocator, Path::new(&filename), &transform_options)
                .build_with_scoping(result.scoping, &mut program);
            assert!(!lowered.diagnostics.has_errors(), "{}", case.name);
            let host_code = Codegen::new().with_scoping(Some(lowered.scoping)).build(&program).code;

            // The reference path: print, parse again, build semantic data again.
            let reference_allocator = Allocator::default();
            let mut reparsed =
                Parser::new(&reference_allocator, &instrumented, SourceType::cjs()).parse();
            assert!(!reparsed.diagnostics.has_errors(), "{}: {instrumented}", case.name);
            let scoping = SemanticBuilder::new().build(&reparsed.program).semantic.into_scoping();
            let reference =
                Transformer::new(&reference_allocator, Path::new(&filename), &transform_options)
                    .build_with_scoping(scoping, &mut reparsed.program);
            let reference_code =
                Codegen::new().with_scoping(Some(reference.scoping)).build(&reparsed.program).code;

            assert_eq!(host_code, reference_code, "{}", case.name);
        }
    }
}

/// A statement that is not a block moves into a block with its counter. The
/// host reads the scope of each generated reference and the `DirectEval` flag.
#[test]
fn a_wrapped_statement_has_the_scoping_of_a_new_semantic_pass() {
    let options = InstrumentOptions::default().with_report_logic(true);
    for source in [
        "while (a) b && c();",
        "do b ||= c?.(); while (a);",
        "for (const a of b) c(a ?? d);",
        "with (a) b && c();",
        "while (a) for (;;) b && c();",
        "while (a) if (b) c && d(); else { e ||= f; }",
        "while (a) if (b) { eval('x'); }",
        "while (a) while (b) eval('x');",
        "while (a) eval('x');",
        "while (a) (() => eval('x'))();",
        "if (a) eval('x'); else b && c();",
        "if (a) { eval('x'); } else b();",
    ] {
        let allocator = Allocator::default();
        let (program, result) = instrument_as_host(&allocator, source, "wrapped.js", &options);
        let maintained = semantic_facts(&program, &result.scoping);
        let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
        assert_eq!(maintained, semantic_facts(&program, &rebuilt), "{source}");
    }
}

/// The input map maps only the arm, so the arm has a statement counter and no
/// branch counter. The arm then moves into a block after the traversal.
#[test]
fn an_if_arm_with_no_branch_counter_has_the_scoping_of_a_new_semantic_pass() {
    for (source, mappings) in [("if (a)\nb && c();", ";AACA,S"), ("if (a)\neval('x');", ";AACA,U")]
    {
        let map = format!(
            r#"{{"version":3,"sources":["a.ts"],"sourcesContent":[{source:?}],"mappings":"{mappings}","names":[]}}"#,
        );
        let options =
            InstrumentOptions::default()
                .with_input_source_map(Some(InputSourceMap::new(map).with_coverage(
                    InputMapCoverage::Compose { range_ends: RangeEnds::default() },
                )));
        let allocator = Allocator::default();
        let (program, result) = instrument_as_host(&allocator, source, "wrapped.js", &options);
        assert_eq!(result.coverage_map.statement_map.len(), 1, "{source}");
        let maintained = semantic_facts(&program, &result.scoping);
        let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
        assert_eq!(maintained, semantic_facts(&program, &rebuilt), "{source}");
    }
}
