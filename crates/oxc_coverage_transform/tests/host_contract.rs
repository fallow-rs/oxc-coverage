//! A host that uses only the kernel: parse, build semantic data, add the
//! counters, insert the setup, print.

use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, Program, Statement};
use oxc_codegen::Codegen;
use oxc_coverage_transform::{
    Admission, BranchKind, CoverageBindings, CoverageJson, CoverageMetadata, PragmaMap,
    SetupInputs, TransformHooks, TransformInput, TransformOptions, TransformOutput,
    insert_coverage_setup, instrument_counters,
};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{SourceType, Span};

struct Run<H> {
    code: String,
    metadata: CoverageMetadata,
    coverage_function: String,
    hooks: H,
}

fn run<'a, H: TransformHooks<'a>>(
    allocator: &'a Allocator,
    source: &'a str,
    options: TransformOptions,
    coverage_json: &str,
    hooks: H,
) -> Run<H> {
    run_rewritten(allocator, source, |_| {}, options, coverage_json, hooks)
}

/// As [`run`], for a host that changes the program with `rewrite` first.
fn run_rewritten<'a, H: TransformHooks<'a>>(
    allocator: &'a Allocator,
    source: &'a str,
    rewrite: impl FnOnce(&mut Program<'a>),
    options: TransformOptions,
    coverage_json: &str,
    hooks: H,
) -> Run<H> {
    let mut parsed = Parser::new(allocator, source, SourceType::mjs()).parse();
    assert!(!parsed.diagnostics.has_errors());
    rewrite(&mut parsed.program);
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let (pragmas, unhandled) = PragmaMap::from_program(&parsed.program, source, false);
    assert_eq!(unhandled, [], "the source has no coverage pragma");
    let bindings = CoverageBindings::resolve("host.js", &scoping, &[]);
    let TransformOutput { mut scoping, metadata, setup, hooks, .. } = instrument_counters(
        allocator,
        &mut parsed.program,
        scoping,
        TransformInput::new(pragmas, &bindings).with_options(options),
        hooks,
    );
    let inserted = insert_coverage_setup(
        allocator,
        &mut parsed.program,
        &mut scoping,
        &setup,
        &SetupInputs::new("host.js", "h1", "__coverage__", CoverageJson::new(coverage_json)),
    );
    assert!(inserted >= 2, "the setup has the coverage function and its first call");
    let code = Codegen::new().with_scoping(Some(scoping)).build(&parsed.program).code;
    Run { code, metadata, coverage_function: bindings.coverage_function().to_string(), hooks }
}

fn text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

#[test]
fn records_are_byte_spans_of_the_source() {
    let source = "function pick(a) { return a ? 1 : 2; }\npick(1);";
    let allocator = Allocator::default();
    let Run { code, metadata, coverage_function, .. } =
        run(&allocator, source, TransformOptions::default(), "{}", ());

    let statements: Vec<&str> =
        metadata.statements.iter().map(|span| text(source, *span)).collect();
    assert_eq!(statements, ["return a ? 1 : 2;", "pick(1);"]);
    let function = &metadata.functions[0];
    assert_eq!(function.name, "pick");
    assert_eq!(text(source, function.decl), "pick");
    assert_eq!(text(source, function.body), "{ return a ? 1 : 2; }");
    let branch = &metadata.branches[0];
    assert_eq!(branch.kind, BranchKind::Conditional);
    assert_eq!(text(source, branch.span), "a ? 1 : 2");
    let arms: Vec<&str> = branch.arms.iter().map(|arm| text(source, arm.unwrap())).collect();
    assert_eq!(arms, ["1", "2"]);
    assert!(metadata.branch_arm_bodies.is_empty(), "arm bodies are opt-in");

    assert!(code.contains(&format!("++{coverage_function}().f[0]")), "{code}");
    assert!(code.contains(&format!("++{coverage_function}().b[0][1]")), "{code}");
}

/// Skips the statement at `skip`, and gives every later statement the id of
/// the first one.
struct OneCounter {
    skip: u32,
    seen: Vec<Span>,
}

impl TransformHooks<'_> for OneCounter {
    fn statement(&mut self, span: Span, next_id: usize) -> Admission {
        self.seen.push(span);
        if span.start == self.skip {
            Admission::Skip
        } else if next_id == 0 {
            Admission::New
        } else {
            Admission::Existing(0)
        }
    }
}

#[test]
fn hooks_decide_which_counters_exist() {
    let source = "a();\nb();\nc();";
    let allocator = Allocator::default();
    let hooks = OneCounter { skip: 5, seen: Vec::new() };
    let Run { code, metadata, coverage_function, hooks } =
        run(&allocator, source, TransformOptions::default(), "{}", hooks);

    assert_eq!(hooks.seen.len(), 3);
    assert_eq!(metadata.statements.len(), 1);
    assert_eq!(code.matches(&format!("++{coverage_function}().s[0]")).count(), 2, "{code}");
    assert!(!code.contains(".s[1]"), "{code}");
    assert!(code.contains("\nb();\n"), "the skipped statement has no counter: {code}");
}

/// Counts only the first statement, and no branch.
struct FirstStatement;

impl TransformHooks<'_> for FirstStatement {
    fn statement(&mut self, _span: Span, next_id: usize) -> Admission {
        if next_id == 0 { Admission::New } else { Admission::Skip }
    }

    fn gates_branches(&self) -> bool {
        true
    }

    fn admits_branch_span(&self, _span: Span) -> bool {
        false
    }
}

/// A host can give a body the start of the statement that holds it. The
/// counter of that statement then stays before it, and not in the body.
#[test]
fn a_body_with_the_start_of_its_statement_does_not_take_the_counter() {
    for source in [";if (a) b();", ";while (a) b();"] {
        let allocator = Allocator::default();
        let rewrite = |program: &mut Program<'_>| {
            let body = match &mut program.body[1] {
                Statement::IfStatement(stmt) => &mut stmt.consequent,
                Statement::WhileStatement(stmt) => &mut stmt.body,
                _ => unreachable!("the source has an `if` or a `while`"),
            };
            let Statement::ExpressionStatement(call) = body else {
                unreachable!("the body is a call")
            };
            call.span.start = 1;
        };
        let options = TransformOptions::default();
        let Run { code, coverage_function, .. } =
            run_rewritten(&allocator, source, rewrite, options, "{}", FirstStatement);
        let counted = format!("++{coverage_function}().s[0];\n{}", &source[1..]);
        assert!(code.contains(&counted), "{code}");
    }
}

#[test]
fn setup_declares_only_the_helpers_the_program_calls() {
    let allocator = Allocator::default();
    let options =
        TransformOptions::default().with_report_logic(true).with_track_optional_chain(true);
    let with_chain = run(&allocator, "x = a?.b || c;", options.clone(), "{}", ());
    let name = &with_chain.coverage_function;
    assert!(with_chain.code.contains(&format!("function {name}_bt(val, id, idx)")));
    assert!(with_chain.code.contains(&format!("function {name}_oc(val, id)")));
    assert!(with_chain.code.contains(&format!("{name}_oc(a, 1)?.b")), "{}", with_chain.code);

    let without_chain = run(&allocator, "x = a || c;", options, "{}", ());
    assert!(!without_chain.code.contains("_oc("), "{}", without_chain.code);
}

#[test]
fn generated_names_avoid_the_names_of_the_program() {
    let allocator = Allocator::default();
    let base = CoverageBindings::unchecked("host.js").coverage_function().to_string();
    let resolve = |source: &str, reserved: &[&str]| {
        let parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
        let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
        CoverageBindings::resolve("host.js", &scoping, reserved).coverage_function().to_string()
    };
    let declared = allocator.alloc_str(&format!("let {base} = 1;"));
    let helper = allocator.alloc_str(&format!("function f() {{ var {base}_bt; }}"));
    let global = allocator.alloc_str(&format!("{base}_oc();"));
    let host = allocator.alloc_str(&format!("let {base}_wt;"));

    assert_eq!(resolve("let other = 1;", &[]), base);
    assert_eq!(resolve(declared, &[]), format!("{base}_1"));
    assert_eq!(resolve(helper, &[]), format!("{base}_1"));
    assert_eq!(resolve(global, &[]), format!("{base}_1"));
    assert_eq!(resolve(host, &[]), base);
    assert_eq!(resolve(host, &["_wt"]), format!("{base}_1"));
}

#[test]
fn a_program_that_uses_the_name_of_the_helper_keeps_its_callback_names() {
    let allocator = Allocator::default();
    let bindings = CoverageBindings::unchecked("host.js");
    let helper = format!("{}_oc", bindings.coverage_function());
    // The first statement declares the helper before the traverse visits the
    // second one.
    let source = allocator.alloc_str(&format!("a?.b; {helper}(() => 1);"));
    let mut parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let (pragmas, _) = PragmaMap::from_program(&parsed.program, source, false);
    let options = TransformOptions::default()
        .with_name_callback_arguments(true)
        .with_track_optional_chain(true);
    let input = TransformInput::new(pragmas, &bindings).with_options(options);
    let output = instrument_counters(&allocator, &mut parsed.program, scoping, input, ());
    assert_eq!(output.metadata.functions[0].name, helper);
}

#[test]
fn coverage_json_survives_the_template_literal() {
    let json = r#"{"path":"C:\\src\\a`b.js","name":"${x}\r\n</script>"}"#;
    let allocator = Allocator::default();
    let Run { code, .. } = run(&allocator, "a();", TransformOptions::default(), json, ());

    let parsed = Parser::new(&allocator, allocator.alloc_str(&code), SourceType::mjs()).parse();
    assert!(!parsed.diagnostics.has_errors(), "{code}");
    let Statement::FunctionDeclaration(function) = &parsed.program.body[0] else {
        panic!("the setup starts with the coverage function: {code}");
    };
    let cooked = function
        .body
        .as_ref()
        .expect("function body")
        .statements
        .iter()
        .find_map(|statement| {
            let Statement::VariableDeclaration(declaration) = statement else { return None };
            let Some(Expression::CallExpression(call)) = &declaration.declarations[0].init else {
                return None;
            };
            let Some(Expression::TemplateLiteral(template)) = call.arguments[0].as_expression()
            else {
                return None;
            };
            assert!(template.expressions.is_empty());
            template.quasis[0].value.cooked.as_ref().and_then(|cooked| cooked.as_str())
        })
        .expect("the coverage data template");
    assert_eq!(cooked, json);
}
