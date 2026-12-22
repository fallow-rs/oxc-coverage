//! Programs with a root binding that has the name of a host global.
//!
//! The coverage setup runs before the program body and reads host globals. Each
//! test runs a program with and without coverage. The two runs must print the
//! same text, and the counters must be on the real global object.

use std::process::Command;

use oxc_coverage_instrument::{InstrumentOptions, InstrumentSourceType, instrument};

use crate::common::eval_in_node_worker;

/// Statements that count one call of `hit` and print the result.
const BODY: &str = "function hit() { return 'hit'; }\nconsole.log(hit(), typeof globalThis);";

fn instrumented(
    source: &str,
    filename: &str,
    source_type: InstrumentSourceType,
    options: InstrumentOptions,
) -> String {
    let options = options.with_source_type(Some(source_type));
    instrument(source, filename, &options).expect("instrument the program").code
}

/// Run `source` as a classic script. `this` is then the real global object, and
/// the context has no `global` and no `self`.
///
/// Appended code reads the counter of `hit`. It uses no global that a program
/// of these tests declares.
fn assert_script_runs_and_counts(source: &str, filename: &str, options: InstrumentOptions) {
    let original = eval_in_node_worker(source);
    assert!(original.ok, "the program runs without coverage: {}\n{source}", original.stderr);

    let code = instrumented(source, filename, InstrumentSourceType::Script, options);
    let output = eval_in_node_worker(&format!(
        "{code}\nfor (const id in this.__coverage__[{filename:?}].fnMap) {{\n\
         const file = this.__coverage__[{filename:?}];\n\
         if (file.fnMap[id].name === 'hit') console.log('count', file.f[id]);\n}}"
    ));
    assert!(output.ok, "{}\n{code}", output.stderr);
    assert_eq!(output.stdout, format!("{}count 1\n", original.stdout), "{code}");
}

#[test]
fn a_script_can_declare_the_names_of_the_global_object() {
    for declaration in [
        "const globalThis = 42;",
        "let globalThis = 42;",
        "class globalThis {}",
        "var globalThis = 42;",
        "function globalThis() {}",
        "const globalThis = 1, global = 2, self = 3;",
        "function globalThis() {}\nfunction global() {}\nfunction self() {}",
    ] {
        // `this` is `undefined` in the setup of a strict script.
        for directive in ["", "'use strict';\n"] {
            let source = format!("{directive}{declaration}\n{BODY}");
            assert_script_runs_and_counts(&source, "shadow.js", InstrumentOptions::default());
        }
    }
}

#[test]
fn a_script_can_declare_the_constructors_of_the_helpers() {
    let logic = "function hit(value) { return value || 'empty'; }\n\
                 console.log(hit([]), typeof Object, typeof Array);";
    // The `__proto__` path adds two reads of `Object` to the setup.
    for filename in ["shadow.js", "__proto__"] {
        for declaration in [
            "const Object = null, Array = null;",
            "var Object = null, Array = null;",
            "function Object() {}\nfunction Array() {}",
        ] {
            assert_script_runs_and_counts(
                &format!("{declaration}\n{logic}"),
                filename,
                InstrumentOptions::default().with_report_logic(true),
            );
        }
    }
}

/// Run each declaration as an ES module, with and without coverage, in one Node
/// process. Node has `global` and no `self`.
fn assert_modules_run_and_count(node_flags: &[&str], declarations: &[&str]) {
    let modules: Vec<[String; 2]> = declarations
        .iter()
        .map(|declaration| {
            let source = format!("{declaration}\n{BODY}");
            let code = instrumented(
                &source,
                "shadow.mjs",
                InstrumentSourceType::Module,
                InstrumentOptions::default(),
            );
            [source, code]
        })
        .collect();
    let script = format!(
        "const run = async (code) => {{\n\
           delete globalThis.__coverage__;\n\
           const lines = [];\n\
           const log = console.log;\n\
           console.log = (...values) => lines.push(values.join(' '));\n\
           try {{ await import('data:text/javascript,' + encodeURIComponent(code)); }}\n\
           catch (error) {{ lines.push(String(error)); }}\n\
           finally {{ console.log = log; }}\n\
           const file = globalThis.__coverage__?.['shadow.mjs'];\n\
           const id = Object.keys(file?.fnMap ?? {{}}).find((id) => file.fnMap[id].name === 'hit');\n\
           return {{ lines, count: file?.f[id] }};\n\
         }};\n\
         const results = [];\n\
         for (const [source, code] of {}) {{\n\
           results.push([(await run(source)).lines, await run(code)]);\n\
         }}\n\
         console.log(JSON.stringify(results));",
        serde_json::to_string(&modules).expect("serialize the modules"),
    );
    let output = Command::new("node")
        .args(node_flags)
        .args(["--input-type=module", "--eval", &script])
        .output()
        .expect("node must be available");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    let results: Vec<(serde_json::Value, serde_json::Value)> =
        serde_json::from_slice(&output.stdout).expect("one result for each module");
    assert_eq!(results.len(), declarations.len());
    for ((original, covered), declaration) in results.iter().zip(declarations) {
        assert!(original[0].as_str().is_some_and(|line| line.starts_with("hit ")), "{original}");
        assert_eq!(covered, &serde_json::json!({ "lines": original, "count": 1 }), "{declaration}");
    }
}

#[test]
fn a_module_can_declare_global_this_under_a_policy_that_blocks_eval() {
    assert_modules_run_and_count(
        &["--disallow-code-generation-from-strings"],
        &[
            "const globalThis = 42;",
            "let globalThis = 42;",
            "class globalThis {}",
            "var globalThis = 42;",
            "function globalThis() {}",
            "import globalThis from 'data:text/javascript,export default 42';",
            "import { a as globalThis } from 'data:text/javascript,export const a = 42';",
            "import * as globalThis from 'data:text/javascript,export const a = 42';",
            "const globalThis = 1, self = 2;",
        ],
    );
}

#[test]
fn a_module_can_declare_every_name_of_the_global_object() {
    assert_modules_run_and_count(
        &[],
        &[
            "const globalThis = 1, global = 2, self = 3;",
            "import { a as globalThis, a as global, a as self } from 'data:text/javascript,export const a = 42';",
        ],
    );
}
