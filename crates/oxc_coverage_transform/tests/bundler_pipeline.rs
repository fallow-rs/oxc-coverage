//! A host with the pipeline of a bundler: parse TypeScript, build semantic
//! data one time, lower the TypeScript syntax, add coverage, print one time.
//!
//! The coverage steps use the scoping that the TypeScript transform returns.
//! The records point into the TypeScript source, because the transform keeps
//! the spans of the nodes that it keeps.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_coverage_transform::{
    CoverageBindings, CoverageJson, CoverageMetadata, PragmaMap, PreExpandedArrows, SetupInputs,
    TransformInput, TransformOptions, TransformOutput, djb31_hex, insert_coverage_setup,
    instrument_counters,
};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{SourceType, Span};
use oxc_transformer::Transformer;

const SOURCE: &str = "\
interface Pair { left: number; right: number }
export function add(pair: Pair): number {
  return pair.left + pair.right;
}
export class Counter {
  constructor(private total: number = 0) {}
  bump(step?: number): number {
    this.total += step ?? 1;
    return this.total;
  }
}
/* istanbul ignore next */
export function unused(): void {}
";

/// The counters of one file as the JSON text that the setup stores. A real
/// host writes its own coverage format here.
fn counters_json(path: &str, metadata: &CoverageMetadata) -> String {
    let zeros = |count: usize| {
        let mut object = String::from("{");
        for id in 0..count {
            let separator = if id == 0 { "" } else { "," };
            write!(object, "{separator}\"{id}\":0").expect("writing to a String is infallible");
        }
        object.push('}');
        object
    };
    let mut branches = String::from("{");
    for (id, branch) in metadata.branches.iter().enumerate() {
        let separator = if id == 0 { "" } else { "," };
        let arms = vec!["0"; branch.arms.len()].join(",");
        write!(branches, "{separator}\"{id}\":[{arms}]")
            .expect("writing to a String is infallible");
    }
    branches.push('}');
    format!(
        "{{\"path\":\"{path}\",\"s\":{},\"f\":{},\"b\":{branches}}}",
        zeros(metadata.statements.len()),
        zeros(metadata.functions.len())
    )
}

struct Output {
    code: String,
    /// The records of the file. `None` for a file with an ignore-file hint.
    metadata: Option<CoverageMetadata>,
    /// For each line of `code`, the source lines that its tokens map to.
    source_lines: Vec<Vec<u32>>,
}

fn build<'a>(allocator: &'a Allocator, source: &'a str) -> Output {
    let path = "src/math.ts";
    let mut parsed = Parser::new(allocator, source, SourceType::ts()).parse();
    assert!(!parsed.diagnostics.has_errors());
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();

    let lowered =
        Transformer::new(allocator, Path::new(path), &oxc_transformer::TransformOptions::default())
            .build_with_scoping(scoping, &mut parsed.program);
    assert!(!lowered.diagnostics.has_errors());

    let (pragmas, unhandled) = PragmaMap::from_program(&parsed.program, source, false);
    assert_eq!(unhandled, [], "each coverage pragma of the source applies");
    // The kernel reports an ignore-file hint, and the host skips the two
    // kernel steps for that file.
    let (scoping, metadata) = if pragmas.ignore_file {
        (lowered.scoping, None)
    } else {
        let bindings = CoverageBindings::resolve(path, &lowered.scoping, &[]);
        let TransformOutput { mut scoping, metadata, setup, hooks: () } = instrument_counters(
            allocator,
            &mut parsed.program,
            lowered.scoping,
            TransformInput {
                pragmas,
                pre_expanded_arrows: PreExpandedArrows::default(),
                bindings: &bindings,
                options: TransformOptions::default(),
            },
            (),
        );
        let coverage_json = counters_json(path, &metadata);
        insert_coverage_setup(
            allocator,
            &mut parsed.program,
            &mut scoping,
            &setup,
            &SetupInputs {
                path,
                hash: &djb31_hex(&coverage_json),
                coverage_variable: "__coverage__",
                coverage_json: CoverageJson::new(&coverage_json),
            },
        );
        (scoping, Some(metadata))
    };

    let printed = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some(PathBuf::from(path)),
            ..CodegenOptions::default()
        })
        .with_source_text(source)
        .with_scoping(Some(scoping))
        .build(&parsed.program);
    let map = printed.map.expect("the printer returns a source map");
    let mut source_lines = vec![Vec::new(); printed.code.lines().count()];
    for token in map.get_tokens() {
        source_lines[token.get_dst_line() as usize].push(token.get_src_line());
    }
    Output { code: printed.code, metadata, source_lines }
}

fn text(span: Span) -> &'static str {
    &SOURCE[span.start as usize..span.end as usize]
}

#[test]
fn records_point_into_the_typescript_source() {
    let allocator = Allocator::default();
    let Output { metadata, .. } = build(&allocator, SOURCE);
    let metadata = metadata.expect("the file has no ignore-file hint");

    let statements: Vec<&str> = metadata.statements.iter().map(|span| text(*span)).collect();
    assert_eq!(
        statements,
        ["return pair.left + pair.right;", "this.total += step ?? 1;", "return this.total;"]
    );
    let functions: Vec<(&str, &str)> = metadata
        .functions
        .iter()
        .map(|function| (function.name.as_str(), text(function.decl)))
        .collect();
    assert_eq!(functions, [("add", "add"), ("constructor", "constructor"), ("bump", "bump")]);
    let branches: Vec<&str> = metadata.branches.iter().map(|branch| text(branch.span)).collect();
    assert_eq!(branches, ["total: number = 0", "step ?? 1"]);
}

#[test]
fn printed_code_maps_to_the_typescript_lines_and_not_to_the_setup() {
    let allocator = Allocator::default();
    let Output { code, source_lines, .. } = build(&allocator, SOURCE);

    let line_of = |needle: &str| {
        code.lines().position(|line| line.contains(needle)).unwrap_or_else(|| panic!("{code}"))
    };
    assert!(source_lines[line_of("return pair.left + pair.right")].contains(&2), "{code}");
    assert!(source_lines[line_of("return this.total")].contains(&8), "{code}");
    let setup_end = line_of("export function add");
    assert!(
        source_lines[..setup_end].iter().all(Vec::is_empty),
        "a setup line has a source-map segment: {code}"
    );
}

#[test]
fn printed_module_runs_and_counts() {
    let allocator = Allocator::default();
    let Output { code, .. } = build(&allocator, SOURCE);
    assert!(!code.contains("interface") && !code.contains(": number"), "{code}");

    let script = format!(
        "const url = 'data:text/javascript,' + encodeURIComponent({code:?});\n\
         const module = await import(url);\n\
         module.add({{ left: 1, right: 2 }});\n\
         const counter = new module.Counter();\n\
         counter.bump();\n\
         counter.bump(2);\n\
         const file = globalThis.__coverage__['src/math.ts'];\n\
         console.log(JSON.stringify([file.s, file.f, file.b]));"
    );
    let output = Command::new("node")
        .args(["--input-type=module", "-e", &script])
        .output()
        .expect("node is on the PATH");
    assert!(output.status.success(), "{}\n{code}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        r#"[{"0":1,"1":2,"2":2},{"0":1,"1":1,"2":2},{"0":[1],"1":[2,1]}]"#,
        "{code}"
    );
}

#[test]
fn a_file_with_an_ignore_file_hint_gets_no_counter_and_no_setup() {
    let allocator = Allocator::default();
    let source = "/* istanbul ignore file */\nexport function add(a: number): number {\n  return a + 1;\n}\n";
    let Output { code, metadata, .. } = build(&allocator, source);

    assert!(metadata.is_none());
    assert!(!code.contains("cov_"), "{code}");
    assert!(code.contains("return a + 1;"), "{code}");
}
