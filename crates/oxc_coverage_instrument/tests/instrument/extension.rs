//! The contract of `InstrumentExtension`: when the host calls each method,
//! what the arguments say, and what the host does with the result.

use std::cell::RefCell;
use std::process::Command;

use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, BlockStatement, Expression, FunctionBody, NodeIdCounter, Program,
    Statement,
};
use oxc_ast::builder::AstBuilder;
use oxc_ast_visit::{Visit, VisitMut, walk_mut};
use oxc_coverage_instrument::{
    InstrumentExtension, InstrumentOptions, InstrumentProgramResult, SetupSite, TransformSite,
    instrument, instrument_program_with, instrument_with,
};
use oxc_coverage_transform::CoverageState;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{SPAN, SourceType};
use oxc_traverse::{Ancestor, TraverseCtx};

use crate::ast_api::{print, semantic_facts};
use crate::common::eval_in_node_worker;

/// Records each call.
struct Recorder<'l>(&'l RefCell<Vec<String>>);

impl Recorder<'_> {
    fn record(&self, call: String) {
        self.0.borrow_mut().push(call);
    }
}

impl<'a> InstrumentExtension<'a> for Recorder<'_> {
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        self.record("suffixes".to_string());
        &[]
    }

    fn begin(&mut self, _allocator: &'a Allocator, site: &TransformSite<'_>) {
        self.record(format!("begin {}", site.coverage_function));
    }

    fn enter_function_body(&mut self, function_id: Option<usize>) {
        self.record(format!("enter {function_id:?}"));
    }

    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.record(format!("exit body of {}", body.statements.len()));
    }

    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        _ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let last = arrow.body.as_function_body_mut().and_then(|body| body.statements.pop());
        let returns = matches!(last, Some(Statement::ReturnStatement(_)));
        if let (Some(body), Some(last)) = (arrow.body.as_function_body_mut(), last) {
            body.statements.push(last);
        }
        self.record(format!("exit arrow, returns: {returns}"));
    }

    fn after_setup(
        &mut self,
        _allocator: &'a Allocator,
        program: &mut Program<'a>,
        site: &SetupSite<'_>,
    ) -> bool {
        self.record(format!(
            "setup {} {} of {}, statements after it: {}",
            site.path,
            site.coverage_function,
            site.function_count,
            program.body.len() - site.index
        ));
        false
    }
}

fn calls_from_source(source: &str, filename: &str, options: &InstrumentOptions) -> Vec<String> {
    let calls = RefCell::new(Vec::new());
    let allocator = Allocator::default();
    instrument_with(&allocator, source, filename, options, Recorder(&calls)).expect("instrument");
    calls.into_inner()
}

/// Parse and instrument as a host does.
fn instrument_as_host<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    filename: &str,
    extension: impl InstrumentExtension<'a>,
) -> (Program<'a>, InstrumentProgramResult) {
    let mut program = Parser::new(allocator, source, SourceType::cjs()).parse().program;
    let scoping = SemanticBuilder::new().build(&program).semantic.into_scoping();
    let options = InstrumentOptions::default();
    let result = instrument_program_with(
        allocator,
        &mut program,
        scoping,
        source,
        filename,
        &options,
        extension,
    )
    .expect("instrument parsed program");
    (program, result)
}

/// The name that the host gives to the coverage function of `filename` when
/// the program does not use it.
fn coverage_function(filename: &str) -> String {
    let code = instrument("", filename, &InstrumentOptions::default()).expect("instrument").code;
    let name = code.strip_prefix("function ").and_then(|rest| rest.split_once('('));
    name.expect("the setup starts with the coverage function").0.to_string()
}

#[test]
fn both_entry_points_call_each_method_in_the_documented_order() {
    let source = "function outer() { return () => 1; }\n/* istanbul ignore next */\nfunction skipped() { return 2; }";
    let filename = "order.js";
    let name = coverage_function(filename);
    let expected = [
        "suffixes".to_string(),
        format!("begin {name}"),
        "enter Some(0)".to_string(),
        "enter Some(1)".to_string(),
        "exit body of 3".to_string(),
        "exit arrow, returns: true".to_string(),
        "exit body of 3".to_string(),
        "enter None".to_string(),
        "exit body of 1".to_string(),
        format!("setup order.js {name} of 2, statements after it: 2"),
    ];
    assert_eq!(calls_from_source(source, filename, &InstrumentOptions::default()), expected);

    let calls = RefCell::new(Vec::new());
    instrument_as_host(&Allocator::default(), source, filename, Recorder(&calls));
    assert_eq!(calls.into_inner(), expected);
}

#[test]
fn an_ignored_file_calls_no_method() {
    let source = "/* istanbul ignore file */\nfunction ignored() { return 1; }";
    let calls = calls_from_source(source, "ignored.js", &InstrumentOptions::default());
    assert_eq!(calls, Vec::<String>::new());

    let calls = RefCell::new(Vec::new());
    let allocator = Allocator::default();
    let (_, result) = instrument_as_host(&allocator, source, "ignored.js", Recorder(&calls));
    assert!(!result.instrumented);
    assert_eq!(calls.into_inner(), Vec::<String>::new());
}

/// Counts the calls of each function in its own binding, without semantic
/// data for the nodes that it adds. The binding also keeps the hash of the setup
/// site.
#[derive(Default)]
struct CallCounter<'a> {
    name: &'a str,
}

impl<'a> InstrumentExtension<'a> for CallCounter<'a> {
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        &["_calls"]
    }

    fn begin(&mut self, allocator: &'a Allocator, site: &TransformSite<'_>) {
        self.name = allocator.alloc_str(&format!("{}_calls", site.coverage_function));
    }

    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        let callee = Expression::new_identifier(SPAN, self.name, ctx);
        let call =
            Expression::new_call_expression(SPAN, callee, None, ArenaVec::new_in(ctx), false, ctx);
        body.statements.insert(1, Statement::new_expression_statement(SPAN, call, ctx));
    }

    fn after_setup(
        &mut self,
        allocator: &'a Allocator,
        program: &mut Program<'a>,
        site: &SetupSite<'_>,
    ) -> bool {
        let name = self.name;
        let helper = format!(
            "function {name}() {{ {name}.count = ({name}.count || 0) + 1; }}\n{name}.hash = '{}';",
            site.coverage_hash
        );
        let parsed =
            Parser::new(allocator, allocator.alloc_str(&helper), SourceType::cjs()).parse();
        for (offset, statement) in parsed.program.body.into_iter().enumerate() {
            NodeIdWriter(program.next_node_id).visit_statement(&statement);
            program.body.insert(site.index + offset, statement);
        }
        true
    }
}

/// The program already uses the name that the extension derives from the
/// default coverage function name, so the host picks another one. The nodes of
/// the extension have no semantic data, so the host builds it again. The hash of
/// the setup site is the hash of the runtime coverage object.
#[test]
fn an_extension_can_add_bindings_without_semantic_data() {
    let filename = "calls.js";
    let default_name = coverage_function(filename);
    let source = format!(
        "var {default_name}_calls = 'mine';\nfunction run() {{ return {default_name}_calls; }}\nrun();\nrun();"
    );
    let allocator = Allocator::default();
    let (program, result) =
        instrument_as_host(&allocator, &source, filename, CallCounter::default());

    let maintained = semantic_facts(&program, &result.scoping);
    let code = print(&program, result.scoping, &source);
    let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
    assert_eq!(maintained, semantic_facts(&program, &rebuilt));

    let probe = format!(
        "const {{ f, hash }} = {default_name}_1();\nconsole.log(run(), {default_name}_1_calls.count, f[0], typeof hash, {default_name}_1_calls.hash === hash);"
    );
    let run = eval_in_node_worker(&format!("{code}\n{probe}"));
    assert!(run.ok, "{}\n{code}", run.stderr);
    assert_eq!(run.stdout.trim(), "mine 3 3 string true");

    let options = InstrumentOptions::default();
    let printed = instrument_with(&allocator, &source, filename, &options, CallCounter::default())
        .expect("instrument source")
        .code;
    let run = eval_in_node_worker(&format!("{printed}\n{probe}"));
    assert_eq!(run.stdout.trim(), "mine 3 3 string true", "{}\n{printed}", run.stderr);
}

/// Moves each function body into the block of a `try` statement, and calls the
/// helper of `CallCounter` in the `finally` block.
#[derive(Default)]
struct BodyWrapper<'a>(CallCounter<'a>);

impl<'a> BodyWrapper<'a> {
    fn wrap(&self, body: &mut FunctionBody<'a>, ctx: &TraverseCtx<'a, CoverageState>) {
        let mut inner = ArenaVec::new_in(ctx);
        inner.extend(body.statements.drain(..));
        let callee = Expression::new_identifier(SPAN, self.0.name, ctx);
        let call =
            Expression::new_call_expression(SPAN, callee, None, ArenaVec::new_in(ctx), false, ctx);
        let mut end = ArenaVec::new_in(ctx);
        end.push(Statement::new_expression_statement(SPAN, call, ctx));
        body.statements.push(Statement::new_try_statement(
            SPAN,
            BlockStatement::boxed(SPAN, inner, ctx),
            None,
            Some(BlockStatement::boxed(SPAN, end, ctx)),
            ctx,
        ));
    }
}

impl<'a> InstrumentExtension<'a> for BodyWrapper<'a> {
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        self.0.reserved_binding_suffixes()
    }

    fn begin(&mut self, allocator: &'a Allocator, site: &TransformSite<'_>) {
        self.0.begin(allocator, site);
    }

    fn exit_function_body(
        &mut self,
        body: &mut FunctionBody<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        if !matches!(ctx.parent(), Ancestor::ArrowFunctionExpressionBody(_)) {
            self.wrap(body, ctx);
        }
    }

    fn exit_arrow_function_expression(
        &mut self,
        arrow: &mut ArrowFunctionExpression<'a>,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) {
        self.wrap(arrow.body.as_function_body_mut().expect("the host made a block"), ctx);
    }

    fn after_setup(
        &mut self,
        allocator: &'a Allocator,
        program: &mut Program<'a>,
        site: &SetupSite<'_>,
    ) -> bool {
        self.0.after_setup(allocator, program, site)
    }
}

/// The 0-based line and column of the first `needle` in ASCII text.
fn position_of(text: &str, needle: &str) -> (u32, u32) {
    let line = text.lines().position(|line| line.contains(needle)).expect("the text has it");
    let column = text.lines().nth(line).and_then(|text| text.find(needle)).expect("same line");
    (u32::try_from(line).unwrap(), u32::try_from(column).unwrap())
}

/// The `finally` block runs for a return, for an end without a return, and for
/// an error. Each function keeps its result and its counter, and each statement
/// that the extension moved keeps its original position in the source map.
#[test]
fn an_extension_can_wrap_each_function_body() {
    let filename = "wrap.js";
    let name = coverage_function(filename);
    let source = "function declared() {\n  return String('a');\n}\nasync function later() {\n  const value = await 'd';\n  return value;\n}\nconst concise = () => 'b';\nconst block = () => { void 0; };\nfunction fails() { throw new Error('c'); }\nlet message;\ntry { fails(); } catch (error) { message = error.message; }\nconst results = [declared(), concise(), block(), message];";
    let probe = format!(
        "later().then((value) => console.log(JSON.stringify([results, value, {name}_calls.count, Object.values({name}().f)])));"
    );
    let expected = r#"[["a","b",null,"c"],"d",5,[1,1,1,1,1]]"#;

    let allocator = Allocator::default();
    let (program, result) =
        instrument_as_host(&allocator, source, filename, BodyWrapper::default());
    let rebuilt = SemanticBuilder::new().build(&program).semantic.into_scoping();
    assert_eq!(semantic_facts(&program, &result.scoping), semantic_facts(&program, &rebuilt));
    let ast_code = print(&program, result.scoping, source);

    let options = InstrumentOptions::default().with_source_map(true);
    let result = instrument_with(&allocator, source, filename, &options, BodyWrapper::default())
        .expect("instrument source");
    let source_map = result.source_map.expect("source map");
    let source_map = oxc_sourcemap::SourceMap::from_json_string(&source_map).expect("valid map");
    for moved in ["return String", "const value", "return value"] {
        let generated = position_of(&result.code, moved);
        let token = source_map
            .get_tokens()
            .find(|token| (token.get_dst_line(), token.get_dst_col()) == generated)
            .unwrap_or_else(|| panic!("no mapping for {moved}\n{}", result.code));
        let original = (token.get_src_line(), token.get_src_col());
        assert_eq!(original, position_of(source, moved), "{moved}\n{}", result.code);
    }

    for code in [ast_code, result.code] {
        let run = eval_in_node_worker(&format!("{code}\n{probe}"));
        assert!(run.ok, "{}\n{code}", run.stderr);
        assert_eq!(run.stdout.trim(), expected, "{code}");
    }
}

/// Reads the global object in the documented context, and keeps it in a
/// binding with the suffix `_host`.
struct GlobalReader<'l>(&'l mut Option<bool>);

impl<'a> InstrumentExtension<'a> for GlobalReader<'_> {
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        &["_host"]
    }

    fn after_setup(
        &mut self,
        allocator: &'a Allocator,
        program: &mut Program<'a>,
        site: &SetupSite<'_>,
    ) -> bool {
        *self.0 = Some(site.program_declares_global_this());
        let helper = format!(
            "var {}_host = (function () {{ return PLACEHOLDER; }})();",
            site.coverage_function
        );
        let mut parsed =
            Parser::new(allocator, allocator.alloc_str(&helper), SourceType::cjs()).parse();
        let global = site.global_object(&AstBuilder::from_program(allocator, program));
        PlaceholderWriter(Some(global)).visit_program(&mut parsed.program);
        let statement = parsed.program.body.pop().expect("one statement");
        NodeIdWriter(program.next_node_id).visit_statement(&statement);
        program.body.insert(site.index, statement);
        true
    }
}

/// Gives each node of another parse an id of the program that gets the node.
struct NodeIdWriter<'a>(NodeIdCounter<'a>);

impl<'a> Visit<'a> for NodeIdWriter<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        kind.set_node_id(self.0.next_id());
    }
}

struct PlaceholderWriter<'a>(Option<Expression<'a>>);

impl<'a> VisitMut<'a> for PlaceholderWriter<'a> {
    fn visit_expression(&mut self, it: &mut Expression<'a>) {
        if it.is_specific_id("PLACEHOLDER") {
            *it = self.0.take().expect("the helper has one placeholder");
        } else {
            walk_mut::walk_expression(self, it);
        }
    }
}

/// Run `code` in its own process, as the kind of file that `filename` shows: a
/// CommonJS file, a module, or a script in a new global scope.
fn run_as_file(code: &str, filename: &str) -> String {
    let mut node = Command::new("node");
    match filename.rsplit_once('.').expect("extension").1 {
        "cjs" => node.args([
            "--input-type=commonjs",
            "--eval",
            "new (require('node:module'))('probe')._compile(process.argv[1], 'probe.cjs');",
            code,
        ]),
        "mjs" => node.args(["--input-type=module", "--eval", code]),
        _ => node.args([
            "--input-type=commonjs",
            "--eval",
            "require('node:vm').runInNewContext(process.argv[1], { console });",
            code,
        ]),
    };
    let output = node.output().expect("node must be available");
    assert!(output.status.success(), "{}\n{code}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).expect("UTF-8 output").trim().to_string()
}

/// The top-level `this` of a CommonJS file is not the global object, and a
/// program can declare each name that the expression reads.
#[test]
fn the_site_gives_the_global_object_in_its_documented_context() {
    let cases = [
        ("plain.cjs", "", false),
        ("plain.mjs", "", false),
        ("plain.js", "", false),
        ("lexical.cjs", "const globalThis = 0;", true),
        ("lexical.mjs", "const globalThis = 0;", true),
        ("every-name.cjs", "const globalThis = 0, global = 1, self = 2;", true),
        ("every-name.mjs", "const globalThis = 0, global = 1, self = 2;", true),
        ("var.cjs", "var globalThis = 42;", true),
        ("var.mjs", "var globalThis = 42;", true),
        ("var.js", "var globalThis = 42;", true),
    ];
    for (filename, declaration, declares_global_this) in cases {
        let host = format!("{}_host", coverage_function(filename));
        let source =
            format!("{declaration}\nfunction f() {{ return 1; }}\nf();\nconsole.log('done');");
        let mut fact = None;
        let code = instrument_with(
            &Allocator::default(),
            &source,
            filename,
            &InstrumentOptions::default(),
            GlobalReader(&mut fact),
        )
        .expect("instrument source")
        .code;
        assert_eq!(fact, Some(declares_global_this), "{filename}");

        // An indirect `eval` runs as a script, where `this` is the global
        // object.
        let probe = format!("{code}\nconsole.log({host} === (0, eval)('this'));");
        assert_eq!(run_as_file(&probe, filename), "done\ntrue", "{filename}\n{code}");
    }
}

/// Reserves the name of the coverage function itself.
struct EmptySuffix;

impl InstrumentExtension<'_> for EmptySuffix {
    fn reserved_binding_suffixes(&self) -> &'static [&'static str] {
        &[""]
    }
}

#[test]
#[should_panic(expected = "an extension cannot reserve the empty suffix")]
fn the_host_rejects_the_empty_suffix() {
    let options = InstrumentOptions::default();
    drop(instrument_with(&Allocator::default(), "", "empty.js", &options, EmptySuffix));
}
