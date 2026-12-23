//! The contract of `InstrumentExtension`: when the host calls each method,
//! what the arguments say, and what the host does with the result.

use std::cell::RefCell;

use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::ast::{ArrowFunctionExpression, Expression, FunctionBody, Program, Statement};
use oxc_coverage_instrument::{
    CoverageMapFacts, FileCoverage, InputMapCoverage, InputSourceMap, InstrumentExtension,
    InstrumentOptions, InstrumentProgramResult, RangeEnds, SetupSite, TransformSite, instrument,
    instrument_program_with, instrument_with,
};
use oxc_coverage_transform::CoverageState;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{SPAN, SourceType};
use oxc_traverse::TraverseCtx;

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

    fn coverage_map(&mut self, coverage_map: &mut FileCoverage, facts: CoverageMapFacts) {
        self.record(format!(
            "map {} of {}, conflicting fold: {}",
            coverage_map.path,
            coverage_map.fn_map.len(),
            facts.conflicting_function_fold
        ));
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
        "map order.js of 2, conflicting fold: false".to_string(),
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

/// The input map has one mapping for the line, so both arrows fold onto one
/// declaration. The map that the extension gets still has the input path.
#[test]
fn the_facts_report_a_fold_of_two_different_functions() {
    let input_map = r#"{"version":3,"sources":["src/app.ts"],"names":[],"mappings":"AAAA"}"#;
    let options = InstrumentOptions::default().with_input_source_map(Some(
        InputSourceMap::new(input_map)
            .with_coverage(InputMapCoverage::Compose { range_ends: RangeEnds::default() }),
    ));
    let map_call = |source: &str| {
        let calls = calls_from_source(source, "mod.js", &options);
        calls.into_iter().find(|call| call.starts_with("map")).expect("the host calls the method")
    };
    assert_eq!(
        map_call("const f = () => 1, g = () => 2;"),
        "map mod.js of 1, conflicting fold: true"
    );
    assert_eq!(map_call("const f = () => 1;"), "map mod.js of 1, conflicting fold: false");
}

/// Counts the calls of each function in its own binding, without semantic
/// data for the nodes that it adds.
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
        let helper = format!("function {name}() {{ {name}.count = ({name}.count || 0) + 1; }}");
        let parsed =
            Parser::new(allocator, allocator.alloc_str(&helper), SourceType::cjs()).parse();
        for (offset, statement) in parsed.program.body.into_iter().enumerate() {
            program.body.insert(site.index + offset, statement);
        }
        true
    }
}

/// The program already uses the name that the extension derives from the
/// default coverage function name, so the host picks another one. The nodes of
/// the extension have no semantic data, so the host builds it again.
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

    let run = eval_in_node_worker(&format!(
        "{code}\nconsole.log(run(), {default_name}_1_calls.count, {default_name}_1().f[0]);"
    ));
    assert!(run.ok, "{}\n{code}", run.stderr);
    assert_eq!(run.stdout.trim(), "mine 3 3");

    let options = InstrumentOptions::default();
    let printed = instrument_with(&allocator, &source, filename, &options, CallCounter::default())
        .expect("instrument source")
        .code;
    let run = eval_in_node_worker(&format!(
        "{printed}\nconsole.log(run(), {default_name}_1_calls.count, {default_name}_1().f[0]);"
    ));
    assert_eq!(run.stdout.trim(), "mine 3 3", "{}\n{printed}", run.stderr);
}
