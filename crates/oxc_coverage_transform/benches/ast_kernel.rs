//! Cost of the kernel steps for a host that already has a parsed program and
//! its semantic data.
//!
//! The transform mutates the program, so each iteration needs a new one. The
//! parse and the semantic pass are the setup of an iteration, and the
//! benchmark does not measure them. The measured part is the kernel: the
//! pragma map, the generated names, the counters, and the coverage setup.
//!
//! Run with: `cargo bench -p oxc_coverage_transform --features codspeed`

use std::fmt::Write as _;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use oxc_allocator::Allocator;
use oxc_ast::ast::Program;
use oxc_coverage_transform::{
    CoverageBindings, CoverageJson, PragmaMap, PreExpandedArrows, SetupInputs, TransformInput,
    TransformOptions, insert_coverage_setup, instrument_counters,
};
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::SourceType;

const FUNCTION_COUNTS: [usize; 2] = [50, 500];

fn functions(count: usize) -> String {
    let mut source = String::new();
    for index in 0..count {
        writeln!(
            source,
            "function f_{index}() {{ if (Math.random() > 0.5) {{ return {index}; }} else {{ return -{index}; }} }}"
        )
        .expect("writing to a String is infallible");
    }
    source
}

fn host_steps<'a>(allocator: &'a Allocator, source: &'a str) -> (Program<'a>, Scoping) {
    let parsed = Parser::new(allocator, source, SourceType::mjs()).parse();
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    (parsed.program, scoping)
}

fn kernel_steps<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    mut program: Program<'a>,
    scoping: Scoping,
) -> usize {
    let (pragmas, _) = PragmaMap::from_program(&program, source, false);
    let bindings = CoverageBindings::resolve("bench.js", &scoping, &[]);
    let output = instrument_counters(
        allocator,
        &mut program,
        scoping,
        TransformInput {
            pragmas,
            pre_expanded_arrows: PreExpandedArrows::default(),
            bindings: &bindings,
            options: TransformOptions { track_optional_chain: true, ..TransformOptions::default() },
        },
        (),
    );
    let mut scoping = output.scoping;
    insert_coverage_setup(
        allocator,
        &mut program,
        &mut scoping,
        &output.setup,
        &SetupInputs {
            path: "bench.js",
            hash: "0",
            coverage_variable: "__coverage__",
            coverage_json: CoverageJson::new("{}"),
        },
    );
    program.body.len() + output.metadata.statements.len()
}

fn bench_kernel(c: &mut Criterion) {
    let mut group = c.benchmark_group("kernel");
    for count in FUNCTION_COUNTS {
        let source = functions(count);
        group.bench_with_input(BenchmarkId::new("functions", count), &source, |b, source| {
            b.iter_with_setup_wrapper(|runner| {
                let allocator = Allocator::default();
                let (program, scoping) = host_steps(&allocator, source);
                runner.run(|| kernel_steps(&allocator, source, program, scoping));
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_kernel);
criterion_main!(benches);
