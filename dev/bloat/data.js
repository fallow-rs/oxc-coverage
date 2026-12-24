window.BENCHMARK_DATA = {
  "lastUpdate": 1798107647115,
  "repoUrl": "https://github.com/fallow-rs/oxc-coverage",
  "entries": {
    "oxc-coverage-instrument Binary Size": [
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "bf0c55f9c27a73e7da6a2465ec9c5cd7d513b64b",
          "message": "fix(instrument): match istanbul spans for parentheses, methods, and fnMap line (#300)\n\n* fix(instrument): match istanbul spans for parentheses, methods, and fnMap line\n\nThe strict istanbul profile differed from istanbul-lib-instrument on real\ncode in three places:\n\n- Babel drops parentheses from its AST, so istanbul records `x = (a, b)` as\n  `a, b`. Oxc keeps the parentheses as a node, and statement, function, and\n  branch locations included them. Locations now leave them out.\n- istanbul anchors a method `decl` at the start of the method, so modifiers\n  such as `static`, `async`, `get`, and `*` and computed keys are included.\n  We anchored it at the key. The default profile now spans from the method\n  start to the end of a non-computed key.\n- istanbul takes the deprecated `fnMap.line` from the function body. We took\n  it from the declaration, which differs when parameters span several lines.\n\nInitializers in parentheses also keep their inferred function name now,\nbecause the named-initializer check looks through the parentheses.\n\nThe strict profile now matches istanbul-lib-instrument on every statement,\nfunction, and branch entry of the pinned react, lodash, vue, d3, and three\ncorpus. real-world-parity.mjs now compares those entries, locations included,\nand not only the counts. New conformance fixtures cover each shape.\n\n* fix(instrument): read method decl from the parent and keep the default key span\n\nReview follow-ups for the strict istanbul span changes:\n\n- A function in a decorator argument or a computed key took the method\n  `decl`, because the span went through shared state to the first function\n  in the method subtree. The function hook now reads the `decl` from its\n  direct parent, so only the method value gets it.\n- The default profile again uses the method key as `decl`. The method start\n  also covers decorators, so a decorated method moved its `decl` line and\n  with it the `x_fallow_functionMap` id. istanbul-diff now accepts a key span\n  between the strict marker and the body.\n- The statement that wraps a concise arrow body starts inside the\n  parentheses. Its pragma lookup now starts at the opening parenthesis, so\n  `() => (/* istanbul ignore next */ a)` keeps its statement, as istanbul does.\n- A parenthesized function value of an object property is now treated as\n  function-valued for `ignore next`, as it is without parentheses.",
          "timestamp": "2026-10-22T18:10:07Z",
          "tree_id": "8f0fa19cc543419a68672ffd01656a0d3d1f8095",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/bf0c55f9c27a73e7da6a2465ec9c5cd7d513b64b"
        },
        "date": 1792693371453,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 97521944,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "af1aeb19c05b3f1c8eeb82baa8f920497973b36c",
          "message": "fix(instrument): match istanbul pragma owners, function order, and names (#301)\n\nThe strict istanbul profile now matches istanbul-lib-instrument in three\nmore areas, and the default profile follows where istanbul is the rule.\n\nPragma owners. Babel attaches a comment to the outermost node after it and\nhas no node for parentheses. A new pass in the pragma map copies an\n`ignore next` key at `(` to the expression inside, and records keys that\nbelong to a node istanbul does not visit (a call, member, or sequence), so\n`function () {}.call(this)` keeps its function. Values that istanbul wraps\nwith `replaceWith` lose their pragma, as in istanbul. A pragma on a whole\ndefault, conditional, or logical expression ignores its subtree. The kind\ntoken ends at the first non-word character, so `next: reason` is `next`.\nThe strict profile reads only `istanbul ignore next|if|else|file` and\nreports `v8`, `c8`, `start`, `stop`, and `/*!` as unhandled.\n\nFunction order. A method gets its fnMap id before the functions in its\ndecorator arguments or computed key, as istanbul visits them.\n\nNames. The default profile now keys an inferred name on the start of the\nfunction that takes it, instead of a pending name that the first function\nin the subtree took. A function's own name comes first, as for\n`Function.prototype.name`, and `x = () => 1` is named `x`. Assignment\ntarget defaults get a `default-arg` branch.\n\nThe README lists the remaining default-profile differences for pragmas on\ndata properties and case statements, and the runtime name loss of a\nwrapped default value.",
          "timestamp": "2026-10-22T22:57:33+02:00",
          "tree_id": "035baae372e8a225cd557cfc51e3789359a02157",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/af1aeb19c05b3f1c8eeb82baa8f920497973b36c"
        },
        "date": 1792702766912,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 99697600,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "78e826bd936f8abf2ee085e47e54f456368e14c2",
          "message": "Merge pull request #302 from fallow-rs/chore/release-v0.16.0\n\nchore: release v0.16.0",
          "timestamp": "2026-10-22T23:22:12+02:00",
          "tree_id": "524de713072ad1d4d37c992ce228581364d653f1",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/78e826bd936f8abf2ee085e47e54f456368e14c2"
        },
        "date": 1792704249295,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 99693784,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "1999822175d5cc2fd43833f7ea1e3c7ed473217d",
          "message": "chore(deps): bump oxc to 0.155 (#304)\n\nOxc 0.155 stores string literal values as JSStr, which has no Display. Names from string keys, computed members and template quasis now use JSStr::display, which writes a lone surrogate as \\uXXXX.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-10-23T08:44:21+02:00",
          "tree_id": "0571f03d52f3afe22ecea3a039f4bf57661ba9fc",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/1999822175d5cc2fd43833f7ea1e3c7ed473217d"
        },
        "date": 1792737976303,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103358256,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "14e67fa18b470ad8c8a0eab1910e2a9d5dcb5ff1",
          "message": "fix(v8): record private class methods in the V8 fnMap (#305)\n\nThe V8 collect path now gives each private class method its own FnEntry (#name, get #a, set #a) with the key span as decl and the body as loc. Ordinary Istanbul-compatible instrumentation output does not change. On the V8 path, function ids after a private method shift by one.\n\nFixes #303",
          "timestamp": "2026-10-23T14:02:19+02:00",
          "tree_id": "1954e4c8c80ee1ad4a472a2d624a09e57e9bcc8f",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/14e67fa18b470ad8c8a0eab1910e2a9d5dcb5ff1"
        },
        "date": 1792757058151,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103358496,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "32ea653d5a1b0457fb4be93374cbe39506611127",
          "message": "Merge pull request #306 from fallow-rs/chore/release-v0.17.0\n\nchore: release v0.17.0",
          "timestamp": "2026-10-23T14:20:36+02:00",
          "tree_id": "d461238e1e8e6cc116ac5f655341daea14d5b42d",
          "url": "https://github.com/fallow-rs/oxc-coverage-instrument/commit/32ea653d5a1b0457fb4be93374cbe39506611127"
        },
        "date": 1792758150100,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103354616,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c65db188886a4658a8ecdd3959ba0ccf139be6ba",
          "message": "Merge pull request #308 from fallow-rs/docs/rename-framing\n\ndocs: reframe as unofficial Oxc coverage toolchain",
          "timestamp": "2026-10-23T19:39:31+02:00",
          "tree_id": "d2ffc269b80beace5d7539969a81fcbcb95edac7",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c65db188886a4658a8ecdd3959ba0ccf139be6ba"
        },
        "date": 1792777351310,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103354592,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "9f7b093a10c14d91d4ef03ed5237bf65b6c8bbc6",
          "message": "Merge pull request #309 from fallow-rs/docs/crate-readmes-unofficial\n\ndocs: retitle crate READMEs and add unofficial notice",
          "timestamp": "2026-10-23T19:48:04+02:00",
          "tree_id": "dfc7bde0d50e055db69d995e289520c57a956368",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/9f7b093a10c14d91d4ef03ed5237bf65b6c8bbc6"
        },
        "date": 1792777827484,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103354592,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "b4b73c95b8f14718f9f77cc1f9686411091e1589",
          "message": "fix(instrument): ignore blocks, declarators, and class declarations after a pragma (#307)\n\n* fix(instrument): ignore blocks, declarators, and class declarations after a pragma\n\nBabel attaches an `ignore next` comment to the next node that istanbul\nvisits with a hint, and istanbul then skips that subtree. Three placements\nstill differed in both profiles:\n\n- a block body or block statement: `() => /* .. */ { }`,\n  `function f() /* .. */ { }`, `catch (e) /* .. */ { }`,\n  `finally /* .. */ { }`;\n- a variable declarator: `var /* .. */ a = b || c`,\n  `var a = 1, /* .. */ b = c`, `for (var /* .. */ i = 0;;)`,\n  `export const /* .. */ f = () => 1`;\n- a class declaration: `export default /* .. */ class {}`.\n\nA new ignore frame opens on these nodes when a pragma is keyed at their\nstart. A class expression and the block that wraps a concise arrow body\nget no frame, because istanbul does not read a hint there.\n\nThe README now also lists the destructuring-property pragma, which the\ndefault profile already applied to the default value.\n\n* fix(instrument): keep pragma hops out of the strict profile and document them\n\nTwo older strict-profile differences from istanbul remained:\n\n- `} /* istanbul ignore else */ else if (c) {` and the `ignore next` form\n  moved the pragma to the chained `if`. In istanbul the comment has no\n  effect there.\n- A pragma alone in an empty block moved to the next block. In istanbul it\n  is an inner comment of the empty block.\n\n`pragma_target_start` now takes a `hops` flag, and the strict profile\npasses `false`. The default profile keeps both hops.\n\nREADME difference 8 now lists each placement where the default profile\nignores more than istanbul: data properties, destructuring properties,\ncase statements, a pragma after a method modifier, the `else if` and\nempty-block hops, and the `v8`, `c8`, and `/*!` forms. The concise-arrow\nnote now says that the body keeps its statement counter. New tests cover\nboth hops in both profiles, `export /* .. */ class`, a TypeScript return\ntype before a block body, a `static` block, and a `c8` pragma before a\nblock body.",
          "timestamp": "2026-10-23T23:10:19+02:00",
          "tree_id": "1d377add20b554c3ae74b6b88bbdfb4439adb237",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/b4b73c95b8f14718f9f77cc1f9686411091e1589"
        },
        "date": 1792789925013,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103386288,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "bd871ef2f2fb304cdcdb0356499d6d2115b7bf6d",
          "message": "docs: list the replaced packages and benchmark each one on real builds (#310)\n\n* perf(source-maps): index the original columns of a source in one pass\n\nThe least-upper-bound lookup for the end of a remapped range built its\ncolumn index per original line, and each new line scanned every mapping of\nthe source map. The cost grew with lines times mappings: remapping the\ncoverage of a three.js build took 1.5 s, against 77 ms in\nistanbul-lib-source-maps.\n\nThe first lookup for a source now indexes the columns of all its lines in\none pass. The same remap takes 68 ms, and the output is byte for byte the\nsame on the five real-world builds, with and without `dropUnmapped`.\n\nThe remap benchmark gets a 10,000-line case. At 1,000 lines the per-line\nscan cost too little to show.\n\n* docs: list the replaced packages and benchmark each one on real builds\n\nThe README now has a table of each Istanbul package, its Vitest fork from\nvitest-dev/istanbuljs, and the npm and Rust replacement, with the scope of\neach replacement. A benchmark table gives the time of every stage of a\ncoverage run on the five pinned library builds: instrumentation, V8\nconversion, source-map remapping, summaries, and each reporter, against\nthe Istanbul package and the Vitest fork. The slower rows say why.\n\nscripts/replacement-benchmarks.mjs produces these numbers. It installs\nexact package versions, uses real V8 inspector coverage and real\n@babel/core source maps, and prints the output size of each tool next to\nits time. ARCHITECTURE.md explains how to regenerate the tables. The\nREADME compatibility line now names Oxc 0.155.\n\n* perf(source-maps): bucket original positions by source in one pass\n\nThe per-line index from the previous commit made a single lookup on a\nsparse 10,000-line map 24 times slower, because it allocated one list per\nline of the source. A bundle map with many sources also still scanned all\nmappings once per source.\n\nThe first lookup now puts every mapping in the bucket of its source in one\npass, and a bucket is sorted when its source is first read. The column\nlookup is a binary search over that bucket, and the end-of-line cache for\nmaps without `sourcesContent` reads the same buckets.\n\nRemap time against 0.17.0, with byte-equal output in every case:\n\n- one lookup in a sparse 10,000-line map: 0.33 ms, now 0.35 ms;\n- a dense map of 10,000 lines: 833 ms, now 19 ms;\n- 10,000 statements over 1 to 2,000 sources: about 14 ms at every source\n  count.\n\n* docs: compare lcov with lcovonly and give each harness its own table\n\nIstanbul's `lcov` report also writes an HTML tree, so the `lcov` row now\ntimes Istanbul's `lcovonly`, which writes the same `lcov.info` as the oxc\n`lcov` format. The ratio is 2.9x, not 5.1x. The README scope row says that\noxc `lcov` is the `lcovonly` output.\n\nThe `babel-plugin-istanbul` and `swc-plugin-coverage-instrument` numbers\ncome from `benchmark-comparison.sh`, which runs one process per tool and\nfile, so they move to their own table with that method. The script now\nalso prints the entry counts of the Vitest fork output for instrumentation\nand remapping.\n\nThe summaries are in `oxc_coverage_report`, and only the Vitest\ninstrumenter fork replaced Babel. Both sentences now say so. All numbers\ncome from one run on the final code.",
          "timestamp": "2026-10-24T06:53:27Z",
          "tree_id": "91a329598beaae571ee196267246e1846cba3602",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/bd871ef2f2fb304cdcdb0356499d6d2115b7bf6d"
        },
        "date": 1792824926816,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103231568,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "5196114efffac68f71791f27148826a8ed80923f",
          "message": "Merge pull request #311 from fallow-rs/chore/release-v0.18.0\n\nchore: release v0.18.0",
          "timestamp": "2026-10-24T11:58:50+02:00",
          "tree_id": "caf068652b876d58f934c1d50b734cabcbae45f7",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/5196114efffac68f71791f27148826a8ed80923f"
        },
        "date": 1792836031679,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103223680,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "33a67a4f51baaf9a4cf72a0bc2de7a563da2b0bf",
          "message": "fix(v8): infer branch arm counts that V8 has no range for (#319)\n\n* fix(v8): infer branch arm counts that V8 has no range for\n\nV8 removes a block range when its count equals the count of the parent\nrange. v8ToIstanbul() gave 0 to every arm with no range, so ternary arms,\nlogical operands, switch cases, default values and the implicit else of an\nif counted as not covered.\n\nAn arm with no range now gets a count from its parent:\n\n- A cond-expr arm, or the implicit else of an if, gets the count of the\n  smallest range that contains the start of the branch, minus the counts\n  of the other arms. The start matters: after an early return, break or\n  continue, V8 splits the range around the next branch.\n- An if body, a switch case, a binary-expr operand and a default-arg value\n  get the count of the smallest range that contains the arm.\n\nA cond-expr arm now finds its own range in a window: the range must start\nbetween the end of the previous operand and the start of the arm. V8\nstarts the range at the ? or : token, so a line break or a comment next to\nthat token, or a short sibling arm, made the old distance match fail or\ntake the wrong range.\n\nWhen a pragma removes one arm of a cond-expr or an if, the other arm does\nnot take the remainder, because the count of the removed arm is unknown.\nThe right side of a logical assignment, an optional-chain arm with no\nrange, and an arm under a function-only range still get 0.\n\nOn the V8 coverage of lodash 4.17.21, branches go from 260/2835 to\n949/2835. Istanbul instrumentation of the same workload gives 948/2835.\nIn the functions that ran the same number of times in both runs, every\narm count is equal to the Istanbul count.\n\nA default-arg arm gets the call count of its function, because V8 has no\nrange for a default value.\n\n* test(v8): keep LF line endings in the V8 capture fixtures\n\nA Windows checkout with autocrlf converted the fixture to CRLF, which moved every offset of the real node:inspector capture.",
          "timestamp": "2026-10-27T10:07:20Z",
          "tree_id": "f5bb4c3f42d7784d0d30fd6ac40841a9a489c9fc",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/33a67a4f51baaf9a4cf72a0bc2de7a563da2b0bf"
        },
        "date": 1793095743491,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225192,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "7107999e96ebae11f99d917b5e23920fe12ae659",
          "message": "docs(v8): describe the empty arm body span marker (#320)\n\nThe V8 side table marks an arm with no V8 range by an empty span, not by (0, 0). The implicit else of an if and the right side of a logical assignment use it.",
          "timestamp": "2026-10-27T10:16:10Z",
          "tree_id": "5efc1f1f9c761f49eaa9be16658f8ac35a734b6f",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/7107999e96ebae11f99d917b5e23920fe12ae659"
        },
        "date": 1793096313263,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225192,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "89f3bac71240fcfc13cf147a510ae5842e0542b6",
          "message": "fix(v8): give class member code the count of its own initializer (#322)\n\n* fix(v8): give static class members the static initializer count\n\nNode 22 gives `<instance_members_initializer>` and `<static_initializer>`\nthe same outer range, the class body. The converter took the first range,\nso a statement or a branch arm in a static field or a static block got the\ncount of the instance initializer.\n\nThe AST pass now collects the spans of static field values, static\naccessor values and static blocks. The new public function\n`apply_v8_coverage_with_static_members` uses these spans to break a tie\nbetween ranges with the same span. Only a member of the class that owns the\nrange counts, so a class in a static field keeps its own instance counts.\n`apply_v8_coverage` keeps its signature and passes no spans.\n\nThe parity gate case for static fields is now a plain case, with new cases\nfor a class in a static field and for a computed static key.\n\n* fix(v8): give computed class keys the class definition count\n\nThe first fix only told static member code apart from all other code.\nA computed key runs with the class definition, but on Node 22 it fell in\nthe class body range of both initializers. On Node 24 the instance\ninitializer range can also include the computed key of a later field.\nA key arm with no range of its own then got the instance count.\n\n`apply_v8_coverage_with_static_members` becomes\n`apply_v8_coverage_with_class_members`. It takes a `ClassMemberSpans`\nvalue with the static member code, the instance member code and the\ncomputed keys. An initializer range counts only for the code of its own\nclass members that runs in it. A computed key skips both ranges. Code in\nno member is the body of a method that V8 did not report, and it keeps the\ninstance range, so a class with no instances gives 0.\n\n* docs(v8): describe the method body fallback as a guard\n\nV8 normally reports a record for a method that never ran. The fallback is for coverage with no record for such a method.",
          "timestamp": "2026-10-27T11:58:28+01:00",
          "tree_id": "af6e626ce58796c33f0fcfcb8eddb3fd883f7cb4",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/89f3bac71240fcfc13cf147a510ae5842e0542b6"
        },
        "date": 1793098799838,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "e342291985fd2e43da211d524317f9ac7ae13743",
          "message": "feat: add the oxc-coverage-instrument/karma subpath for karma-coverage (#315)\n\n* fix: read the npm 12 pack output in the package surface check\n\nnpm 12 prints the output of npm pack --json as an object keyed by the package name. Older npm versions print an array. The check now reads both shapes.\n\n* feat: add the oxc-coverage-instrument/karma subpath for karma-coverage\n\nkarma-coverage accepts a custom instrumenter in coverageReporter.instrumenters. The new subpath exports an Instrumenter class with the shape that karma-coverage reads: instrument() with a callback, instrumentSync(), lastSourceMap(), and lastFileCoverage().\n\nThe adapter forwards the createOxcInstrumenter() options and ignores the Babel code-generation options that karma-coverage adds. lastSourceMap() returns a map only when produceSourceMap is true, as in istanbul-lib-instrument.\n\nRefs #40\n\n* test: add a Karma example that compares coverage with istanbul-lib-instrument\n\nexamples/karma runs karma-coverage in headless Chrome on lodash 4.17.21 and a small ES module. It runs three times: with the default instrumenter of karma-coverage, with the oxc-coverage-instrument adapter, and with the adapter in the strict Istanbul profile.\n\nThe compare script requires the strict profile to equal istanbul-lib-instrument exactly. The default profile can differ only by the extensions that the crate README documents. A second script runs the karma-coverage preprocessor in Node with an input source map and includeAllSources. A new CI job runs the example.\n\nRefs #40\n\n* fix: use absolute-path instrumenter patterns in the Karma examples\n\nkarma-coverage matches coverageReporter.instrumenter patterns against the\nabsolute path of each file. The examples in karma.js and karma.d.ts used\n'src/**/*.js'. That pattern never matches, so karma-coverage used istanbul\nwithout a warning. The examples now use '**/*.js' and explain the rule.\n\n- test.mjs checks that every documented instrumenter pattern starts with **/.\n- The Karma example checks that a relative pattern does not select the\n  adapter in the real karma-coverage preprocessor.\n- The npm README says to keep the default coverageVariable under Karma,\n  because karma-jasmine sends only window.__coverage__.\n- The strict comparison now checks all top-level keys except hash and\n  _coverageSchema, and the docs say that only these two differ.",
          "timestamp": "2026-10-27T12:21:52+01:00",
          "tree_id": "9b97a5ded535af2616f1bcf8d9b621edb9e59392",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/e342291985fd2e43da211d524317f9ac7ae13743"
        },
        "date": 1793100229025,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c896ef94356bc9cf8cd484d24adec1fdc6bd12bb",
          "message": "docs: add a Storybook Vite example with addon-coverage (#316)\n\n* test: pin the vite-plugin-istanbul 9 call sequence of the Vitest adapter\n\n@storybook/addon-coverage gives its istanbul options to vite-plugin-istanbul\non the Vite builder. The plugin calls instrumentSync() two times per file and\nreads the fileCoverage property. The test compares the result and the served\ncounters with istanbul-lib-instrument.\n\n* docs: add a Storybook Vite example with addon-coverage\n\nThe example gives istanbul.instrumenter to @storybook/addon-coverage and\nmakes the addon use vite-plugin-istanbul 9 with an npm override. The\ncompare script runs the Storybook test-runner with coverage for\nistanbul-lib-instrument and for oxc-coverage-instrument, and compares the\nraw and the remapped coverage.\n\nThe READMEs document the setup. The webpack builder does not accept an\ninstrumenter yet.\n\nRefs #41\n\n* fix: compare the raw Storybook coverage before the nyc remap\n\nThe test-runner merges the coverage with `nyc merge`, and nyc remaps it.\nThus coverage-storybook.json is already remapped, and the old \"raw\" check\ncompared remapped data.\n\nA `postVisit` hook now writes `window.__coverage__` after each story. The\ncompare script merges these snapshots without a remap and compares them\nbetween the two instrumenters. It also compares the `inputSourceMap`\nmappings, and it fails when a raw entry has no `inputSourceMap`.\n\nThe script remaps the raw coverage with the istanbul-lib-source-maps copy\nthat nyc uses, and checks the maps and covered entries against the nyc\noutput. The direct istanbul-lib-source-maps dependency is gone.\n\nThe READMEs now give a version range for Yarn `resolutions`, because Yarn\ndoes not accept a `$` reference. The unconfirmed cause for different hit\ncounts is removed.",
          "timestamp": "2026-10-27T11:26:57Z",
          "tree_id": "fadad0b75427fa4f3aa19696cfdf1c6bdce38b4f",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c896ef94356bc9cf8cd484d24adec1fdc6bd12bb"
        },
        "date": 1793100530570,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a03d2bed89c2ebb63fc881dc8fbcac45e52c3d47",
          "message": "feat: add a Babel plugin that replaces babel-plugin-istanbul (#318)\n\n* fix: read the npm 12 pack output in the package surface check\n\nnpm 12 prints the result of 'npm pack --json' as an object keyed by package name, not as an array. The check read element 0 and failed with a TypeError before it compared any file. It now accepts both forms.\n\n* feat: add a Babel plugin that replaces babel-plugin-istanbul\n\nShip oxc-coverage-instrument/babel as a subpath export of the npm package.\n@babel/core and test-exclude are optional peer dependencies, so the package\ngets no new runtime dependency.\n\nThe plugin instruments the source text in parserOverride, before Babel\nparses it, with the synchronous native instrument(). It then parses the\ninstrumented text with the parser options of the run and moves every node\nlocation back to the source text through the native source map. Babel then\ncomposes its output source map as usual. The coverage object stays out of\nthe AST until post(), so that other plugins do not visit it.\n\nThe coverage object matches babel-plugin-istanbul: the same entries, the\nsame key order, the same hash, the inputSourceMap from an inline or given\nmap, and the schema key that readInitialCoverage() reads. The coverage\nfunction has the Istanbul name, so babel-plugin-istanbul skips a file that\nthis plugin instrumented in the same run.\n\nOptions follow babel-plugin-istanbul: cwd, include, exclude, extension,\nexcludeNodeModules, useInlineSourceMaps, inputSourceMap, ignoreClassMethods,\ncoverageVariable, reportLogic, onCover and NYC_CONFIG. Two options are new:\ncompat (default 'istanbul') and onlyWithIstanbul, which instruments in\nProgram.enter only when babel-plugin-istanbul is in the run, for babel-jest.\n\nThe tests compare the coverage object with babel-plugin-istanbul on every\nconformance fixture and pin each option, the source map positions, and both\nplugin orders.\n\nRefs #39\n\n* docs: add a Jest and nyc example for the Babel plugin\n\nexamples/jest-babel runs Jest with coverageProvider 'babel' and nyc with\nmocha, once with oxc-coverage-instrument/babel and once with\nbabel-plugin-istanbul. scripts/verify-coverage.mjs compares the\ncoverage-final.json files: byte for byte for Jest, and without the nyc\ncontentHash field (a hash of the instrumented code) for nyc. One source file\nhas no test, so the untested-file path of both runners is also compared.\nThe example keeps its lockfile.\n\nThe root README no longer says that Jest keeps babel-plugin-istanbul. It\nnow points Jest and nyc users to the plugin and states the measured speed in\na Babel run. The npm package README documents the options, the Jest and nyc\nsetup, and the limits.\n\nRefs #39\n\n* fix: parse with the language of the Babel parser plugins\n\nThe native parser selects the language from the file extension. Babel\nselects it from its parser plugins. JSX in a .js file with the jsx parser\nplugin (preset-react) stopped the transform with a parse error, and\nbabel-plugin-istanbul instruments that file.\n\nThe plugin now gives the native parser the language of the Babel parser:\njsx, ts or tsx from the jsx and typescript parser plugins, and commonjs for\nallowReturnOutsideFunction. A parse error now names the file and the\nsyntax that the plugin does not support.\n\nOther changes:\n- An onCover option on babel-plugin-istanbul in the same run now gives a\n  clear error. babel-plugin-istanbul cannot read the coverage of a file that\n  this plugin instrumented.\n- babel.d.ts uses export =, as babel.js is CommonJS. A default import from\n  an ES module under nodenext is now callable.\n- The test-exclude peer range accepts version 8.\n- The optionalDependencies keep the order of main.\n- The READMEs list the syntax limits.\n\n* test: run the Jest and nyc Babel example in CI, with JSX in a .js file\n\nexamples/jest-babel now has src/badge.js, a JSX view in a .js file that\n@babel/preset-react parses. The coverage of Jest and of nyc with mocha is\nequal for both plugins.\n\nThe example also type-checks the plugin types with module nodenext, for an\nES module consumer and a CommonJS consumer.\n\nA new CI job runs the four coverage commands, the comparison and the type\ncheck against the binding of the commit.",
          "timestamp": "2026-10-27T11:31:56Z",
          "tree_id": "82fbb45b4ed032617a409238f0a61af132742646",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/a03d2bed89c2ebb63fc881dc8fbcac45e52c3d47"
        },
        "date": 1793100892941,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103225224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "d3733f67c069183f10d26b8246f71de7a40ca956",
          "message": "Merge pull request #324 from fallow-rs/chore/release-v0.19.0\n\nchore: release v0.19.0",
          "timestamp": "2026-10-27T12:56:41+01:00",
          "tree_id": "4a9e5b802c37bf93bea679018c641b67e2044086",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/d3733f67c069183f10d26b8246f71de7a40ca956"
        },
        "date": 1793102325905,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103215504,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a61216bb1c6e76cd2a16ba260e065d52ed42720b",
          "message": "feat(instrument): record the if consequent as arm 0 location (opt-in) (#325)\n\n* feat(instrument): record the if consequent as arm 0 location (opt-in)\n\nistanbul-lib-instrument records the whole IfStatement as the location of\narm 0 of an if branch. Arm 0 then also covers the condition and the else,\nso a consumer cannot read from branchMap which lines run only when the\ncondition is true.\n\nAdd the opt-in if_consequent_location option (npm and the Vitest adapter:\nifConsequentLocation). With it, arm 0 records the consequent block or\nstatement. Arm 1 keeps the alternate, or the zero-width location at the\nconsequent end when there is no else. The branch loc, the counters, and\nevery other map entry do not change. V8 conversion already resolves arm 0\nagainst the consequent body, so its counts do not change either.\n\nThe option is off by default, because reporters that highlight arm 0\nexpect the Istanbul range. The strict Istanbul profile ignores it.\nDocumented as difference 9 in the instrumenter README.\n\n* feat(karma): forward ifConsequentLocation to the instrumenter\n\nThe karma adapter forwards a fixed list of options to createOxcInstrumenter. Add ifConsequentLocation to that list, so instrumenterOptions in a Karma config can set it like the other instrumenter options.",
          "timestamp": "2026-10-27T22:31:02+01:00",
          "tree_id": "f18eb4773eb228b1fadd8a34d03656e4395e797a",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/a61216bb1c6e76cd2a16ba260e065d52ed42720b"
        },
        "date": 1793136778878,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103217352,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "baa92924ed14b38c579f95ce84290d0c9abe5dac",
          "message": "chore: update dependencies to their latest versions (#335)\n\nUpdate the oxc crates to 0.157 and the srcmap crates to 0.4.0. Run cargo update for the other crates.\n\nUpdate the npm dependencies of the N-API package and the examples. Add scoped overrides for glob and minimatch, and for uuid in the Storybook example, to fix advisories.\n\nThe jest-babel example stays on Babel 7. Under nyc, Babel 8 @babel/register starts worker threads, and memory and threads grow without limit.",
          "timestamp": "2026-11-03T12:02:24+01:00",
          "tree_id": "131497df2032cc61b1393331b3c01b1f1b297dc1",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/baa92924ed14b38c579f95ce84290d0c9abe5dac"
        },
        "date": 1793703891465,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103421960,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "9717b75c61c229dc733efe9105bb9c68c0ad047a",
          "message": "fix: declare Rust 1.97 as the MSRV (#336)\n\nThe oxc crates need rustc 1.97 since 0.153, but the workspace declared\n1.96. A build on 1.96 failed with a dependency error and not with a\nclear MSRV message.\n\nThe MSRV job did not see this, because rust-toolchain.toml overrides\nthe toolchain that the job installs. The job now sets RUSTUP_TOOLCHAIN,\nso it builds with the declared MSRV.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-11-03T12:14:06+01:00",
          "tree_id": "208c9971704aa294b8575c3035bd7647bc81bb99",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/9717b75c61c229dc733efe9105bb9c68c0ad047a"
        },
        "date": 1793704563119,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103421960,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "9b9634ff2b7382e370a87e2a721a598eab0ea611",
          "message": "chore(deps): pin Swatinem/rust-cache to the v2.9.3 release (#337)",
          "timestamp": "2026-11-03T19:27:14+01:00",
          "tree_id": "350a9d3b101110de7aae0f263509af73ed6bbc82",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/9b9634ff2b7382e370a87e2a721a598eab0ea611"
        },
        "date": 1793730548797,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103421960,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "1485c436c432988329ae6903003e2c92f7dc2ded",
          "message": "fix(instrument): keep coverage safe for hoisted calls in ESM cycles (#339)\n\n* fix(instrument): keep coverage safe for hoisted calls in ESM cycles\n\nA module in an import cycle can call a hoisted function of another module\nbefore the body of that module runs. The instrumented function then read\nthe `cov_*` variable before its initializer ran, and threw a TypeError.\n\nThe preamble is now a hoisted `function cov_*()`, as in\nistanbul-lib-instrument. The first call installs the coverage object and\nreplaces the function with a getter for that object. Every counter calls\n`cov_*()`, so a counter works before the module body runs. The setup runs\nonly once, so the cost fix of #34 stays.\n\nThe Babel plugin now finds the coverage function declaration instead of\nthe old variable.\n\nFixes #338\n\n* fix(babel): find a renamed coverage function\n\nThe instrumenter adds a `_<n>` suffix to the coverage function when the\nfile already declares `cov_<hash>`. The Babel plugin did not match the\nsuffix, so it emitted the file without counters and without coverage.",
          "timestamp": "2026-11-03T18:46:59Z",
          "tree_id": "2ae99ed294399b6acdd2e6ce15a9a93c94f1c346",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/1485c436c432988329ae6903003e2c92f7dc2ded"
        },
        "date": 1793731747865,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103416392,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "3d65ad39c9932df813c290c8a0a855cc79be5e68",
          "message": "chore: release v0.20.0 (#340)\n\nchore: release v0.20.0",
          "timestamp": "2026-11-03T21:14:42+01:00",
          "tree_id": "212c3cc779c73f247d7e4ea87ae882551460ea68",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/3d65ad39c9932df813c290c8a0a855cc79be5e68"
        },
        "date": 1793737012212,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103413224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f49efb86ef45686502d7d70046076313cb00799f",
          "message": "fix(napi): move @napi-rs/cli to 3.10.12 so the Linux cross toolchain resolves (#341)\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-11-03T22:54:15+01:00",
          "tree_id": "923e02d57d3659925f7d27baca9fb10c97c8a7c8",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f49efb86ef45686502d7d70046076313cb00799f"
        },
        "date": 1793742949811,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103413224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8f4948fce99b45675b79dd0e630c86e36db95d75",
          "message": "chore(deps): bump the emnapi group in /crates/oxc_coverage_instrument_napi with 3 updates (#351)\n\nBumps the emnapi group in /crates/oxc_coverage_instrument_napi with 3 updates: [@emnapi/core](https://github.com/toyobayashi/emnapi), [@emnapi/runtime](https://github.com/toyobayashi/emnapi) and [emnapi](https://github.com/toyobayashi/emnapi).\n\n\nUpdates `@emnapi/core` from 2.0.0-beta.2 to 2.0.0-beta.3\n- [Release notes](https://github.com/toyobayashi/emnapi/releases)\n- [Commits](https://github.com/toyobayashi/emnapi/compare/v2.0.0-beta.2...v2.0.0-beta.3)\n\nUpdates `@emnapi/runtime` from 2.0.0-beta.2 to 2.0.0-beta.3\n- [Release notes](https://github.com/toyobayashi/emnapi/releases)\n- [Commits](https://github.com/toyobayashi/emnapi/compare/v2.0.0-beta.2...v2.0.0-beta.3)\n\nUpdates `emnapi` from 2.0.0-beta.2 to 2.0.0-beta.3\n- [Release notes](https://github.com/toyobayashi/emnapi/releases)\n- [Commits](https://github.com/toyobayashi/emnapi/compare/v2.0.0-beta.2...v2.0.0-beta.3)\n\n---\nupdated-dependencies:\n- dependency-name: \"@emnapi/core\"\n  dependency-version: 2.0.0-beta.3\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: emnapi\n- dependency-name: \"@emnapi/runtime\"\n  dependency-version: 2.0.0-beta.3\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: emnapi\n- dependency-name: emnapi\n  dependency-version: 2.0.0-beta.3\n  dependency-type: direct:development\n  update-type: version-update:semver-patch\n  dependency-group: emnapi\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-11-11T04:11:41Z",
          "tree_id": "de56a5305fe589aa30faff6df41be5588e85a7fa",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/8f4948fce99b45675b79dd0e630c86e36db95d75"
        },
        "date": 1794370489779,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103413224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "30ea32a6756f4e3702653d7fcce4c63d83424f06",
          "message": "chore: move to Rust 1.100.0 (#352)\n\n* chore: move to Rust 1.100.0\n\nSet the rust-toolchain.toml channel to 1.100.0. The coverage job now installs the toolchain through setup-rust, which reads that file. Before, it used moving stable.\n\n* ci(bench): take the bench binary path from the cargo build output\n\nCargo 1.100 puts bench binaries in the build directory, not in target/release/deps. The CodSpeed shard step now reads the executable path from the JSON build output and moves that file.",
          "timestamp": "2026-11-16T22:17:08+01:00",
          "tree_id": "c05a5dac78ccd56cef9ad741f70e3f9a9f32fb45",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/30ea32a6756f4e3702653d7fcce4c63d83424f06"
        },
        "date": 1794864018403,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103379176,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c6d0e0f64695e80a98e276664ea62b3eacdb7232",
          "message": "chore(bench): run the HTML benchmark on the bench thread under CodSpeed (#353)\n\nThe HTML writer fans detail pages out over rayon. Under the CodSpeed CPU\nsimulation, the bench thread waited on a futex for the rayon worker, and\nCodSpeed counted the wait as system call time. Both html_report::write\nbenchmarks then read as dominated by system calls. Under cfg(codspeed),\nthe bench thread is now the only thread of the global pool and runs the\nwork inline.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-11-17T16:57:53+01:00",
          "tree_id": "d24275262494b72a972858b115d590aac407cc0d",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c6d0e0f64695e80a98e276664ea62b3eacdb7232"
        },
        "date": 1794931181504,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103379176,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f7094dda76266f57cd51271deb111259fab87ae0",
          "message": "chore(deps): move the srcmap crates to 0.6.0 (#354)\n\nMove srcmap-generator, srcmap-remapping and srcmap-sourcemap from =0.4.0 to =0.6.0. finalize_generated_source_map now calls remap_ref, which composes through a borrowed input map and does not copy it.\n\nsrcmap rejects a map with original column u32::MAX since 0.5.0. The test for that map now expects None, and a new test covers column u32::MAX - 1. A new test pins the composed mappings.",
          "timestamp": "2026-11-17T21:34:47+01:00",
          "tree_id": "af23669e6ae53e0e5e42946da58508394d58e3dd",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f7094dda76266f57cd51271deb111259fab87ae0"
        },
        "date": 1794947791072,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103443896,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "11a8dcf668dc8ee090710e3eca9862d0ce344283",
          "message": "chore(deps): bump the napi group with 2 updates (#358)\n\nBumps the napi group with 2 updates: [napi](https://github.com/napi-rs/napi-rs) and [napi-derive](https://github.com/napi-rs/napi-rs).\n\n\nUpdates `napi` from 3.16.1 to 3.16.2\n- [Release notes](https://github.com/napi-rs/napi-rs/releases)\n- [Commits](https://github.com/napi-rs/napi-rs/compare/napi-v3.16.1...napi-v3.16.2)\n\nUpdates `napi-derive` from 3.7.0 to 3.7.1\n- [Release notes](https://github.com/napi-rs/napi-rs/releases)\n- [Commits](https://github.com/napi-rs/napi-rs/compare/napi-derive-v3.7.0...napi-derive-v3.7.1)\n\n---\nupdated-dependencies:\n- dependency-name: napi\n  dependency-version: 3.16.2\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: napi\n- dependency-name: napi-derive\n  dependency-version: 3.7.1\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: napi\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-11-18T04:18:05Z",
          "tree_id": "4934958732a7d5f278ed1b53f0e6aa35d270877c",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/11a8dcf668dc8ee090710e3eca9862d0ce344283"
        },
        "date": 1794975652145,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103443896,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "69cadad2c6a5758991e0dcae30fd07e5bcc9217d",
          "message": "chore(deps): bump the oxc group with 11 updates (#357)\n\n* chore(deps): bump the oxc group with 11 updates\n\nBumps the oxc group with 11 updates:\n\n| Package | From | To |\n| --- | --- | --- |\n| [oxc_allocator](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_ast](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_ast_visit](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_codegen](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_parser](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_semantic](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_span](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_syntax](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_transformer](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_traverse](https://github.com/oxc-project/oxc) | `0.157.0` | `0.158.0` |\n| [oxc_sourcemap](https://github.com/oxc-project/oxc-sourcemap) | `9.0.0` | `10.0.0` |\n\n\nUpdates `oxc_allocator` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_ast` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_ast_visit` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_codegen` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_parser` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_semantic` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_span` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_syntax` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_transformer` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_traverse` from 0.157.0 to 0.158.0\n- [Release notes](https://github.com/oxc-project/oxc/releases)\n- [Changelog](https://github.com/oxc-project/oxc/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc/compare/crates_v0.157.0...crates_v0.158.0)\n\nUpdates `oxc_sourcemap` from 9.0.0 to 10.0.0\n- [Release notes](https://github.com/oxc-project/oxc-sourcemap/releases)\n- [Changelog](https://github.com/oxc-project/oxc-sourcemap/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/oxc-project/oxc-sourcemap/compare/v9.0.0...v10.0.0)\n\n---\nupdated-dependencies:\n- dependency-name: oxc_allocator\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_ast\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_ast_visit\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_codegen\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_parser\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_semantic\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_span\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_syntax\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_transformer\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_traverse\n  dependency-version: 0.158.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: oxc\n- dependency-name: oxc_sourcemap\n  dependency-version: 10.0.0\n  dependency-type: direct:production\n  update-type: version-update:semver-major\n  dependency-group: oxc\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\n\n* test(instrument): read nullable sources from oxc_sourcemap 10\n\noxc_sourcemap 10 returns each source as an Option. The composition test\nkeeps only the named sources.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: dependabot[bot] <support@github.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>\nCo-authored-by: fallow-dependabot[bot] <345233803+fallow-dependabot[bot]@users.noreply.github.com>\nCo-authored-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-11-19T09:26:32+01:00",
          "tree_id": "6e4a10c6e938bb4a7d8cd4bbf7201258ab761b8e",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/69cadad2c6a5758991e0dcae30fd07e5bcc9217d"
        },
        "date": 1795076910458,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103808032,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "43082f6a41b79846d50b2f41ad13ae008817e7b9",
          "message": "chore: release v0.21.0 (#360)\n\nchore: release v0.21.0",
          "timestamp": "2026-11-19T10:06:50+01:00",
          "tree_id": "54a960aa8ded93e074db7f65ffead99319905cd9",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/43082f6a41b79846d50b2f41ad13ae008817e7b9"
        },
        "date": 1795079369089,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103805472,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "85a68342d3da688f05c4793f40ab9dbdbb621e9f",
          "message": "fix(napi): pin the WASI packages to the emnapi version of the root package (#361)\n\nnapi pre-publish rejects a WASI platform package whose emnapi runtime\nversion differs from the root package. The pins check now finds this\ndrift on every pull request.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-11-19T11:22:03+01:00",
          "tree_id": "92ca96fe52e701b34db6471a02149d31d78ee5c1",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/85a68342d3da688f05c4793f40ab9dbdbb621e9f"
        },
        "date": 1795083847115,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103805472,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8d690bdff95bd6ed042c5de312a63740dd7c4bcd",
          "message": "chore: release v0.21.1 (#362)\n\nchore: release v0.21.1",
          "timestamp": "2026-11-19T11:42:24+01:00",
          "tree_id": "10c595c4d8bb53420d004549a102eb4227d12463",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/8d690bdff95bd6ed042c5de312a63740dd7c4bcd"
        },
        "date": 1795085065247,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103812680,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8b68f2880e7ac1a8a4721282aa5dbf9f31311f92",
          "message": "fix(vitest): do not embed the input source map for Vitest 5.1 (#363)\n\n* chore(bench): move the comparison packages to their latest versions\n\n* chore(bench): let the Vitest project benchmark set the Vitest version\n\n* chore(bench): keep the separately released Vitest packages at their version\n\n* chore(bench): add vite when a project moves to Vitest 5\n\n* fix(vitest): do not embed the input source map for Vitest 5.1 and newer\n\n@vitest/coverage-istanbul 5.1 keeps the input source maps in the provider\nand remaps with them. The adapter still embedded each map, with its\nsourcesContent, in the file coverage. That copy went into the code of each\nmodule and into each coverage dump, which made browser-mode runs slower.\n\nThe adapter now embeds the map only when Vitest 5.0 or an unknown caller\nneeds it. The new embedInputSourceMap option overrides the detection.\n\n* chore(bench): measure a local adapter and a subset of the Vitest projects\n\n* fix(vitest): keep the input map for a prerelease before Vitest 5.1.0\n\n* chore(bench): load a local adapter from a copy in the project\n\n* docs: measure the Vitest projects with Vitest 5.1.1",
          "timestamp": "2026-11-19T14:31:09+01:00",
          "tree_id": "33f67641bde6e920137036cd267b91e3919afc38",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/8b68f2880e7ac1a8a4721282aa5dbf9f31311f92"
        },
        "date": 1795095192087,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103812680,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "2e80538612dba0d49ab8a9ab05fce691523c81a8",
          "message": "Merge pull request #364 from fallow-rs/chore/release-v0.21.2\n\nchore: release v0.21.2",
          "timestamp": "2026-11-19T15:07:24+01:00",
          "tree_id": "19f3c1f1e8e138433c7d37498e8c6b3b6702be9c",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/2e80538612dba0d49ab8a9ab05fce691523c81a8"
        },
        "date": 1795097388328,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 103811064,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a9ed678a57ab4fa3193c48321de334dec86e66b0",
          "message": "feat(instrument): add opt-in per-function wall-time instrumentation (#377)\n\n* feat(instrument): add opt-in per-function wall-time instrumentation\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* chore(deps): update url to resolve RUSTSEC-2026-0592\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(instrument): use deterministic virtual clock in wall-time timing tests\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-06T09:08:50+01:00",
          "tree_id": "2d9d37df7bb9f62cc83850c6c891c01751ab9aff",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/a9ed678a57ab4fa3193c48321de334dec86e66b0"
        },
        "date": 1796544723999,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 105996048,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bartwaardenburg@gmail.com",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "481bd546020b494b0556f7b15b5928684fc182b7",
          "message": "Merge pull request #378 from fallow-rs/chore/release-v0.22.0\n\nchore: release v0.22.0",
          "timestamp": "2026-12-06T09:16:55+01:00",
          "tree_id": "24087476e1112f101ba9620eabf7cb60e5853650",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/481bd546020b494b0556f7b15b5928684fc182b7"
        },
        "date": 1796545141127,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 105994976,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "7f243eb8c7e451a1b208f7197e2b9f1b728ef705",
          "message": "test: prune low-value tests, speed up test harness, and codify keep bar (#379)\n\n* test: prune redundant tests and speed up test harness\n\nRemove redundant sibling tests, duplicate-layer tests covered by owning\ncrates, trivial option-default assertions, and cosmetic markup checks.\nKeep every sole guard for AST instrumentation, counter placement,\nsource-map remap and compose, public APIs, ignore hints, HTML path\nsafety, CSP, accessibility, and workflow test targets.\n\nRemove test-harness bottlenecks:\n- Share a persistent Node vm worker with a 10-second timeout and crash\n  recovery across `oxc_coverage_instrument` runtime integration tests.\n- Replace wall-clock sleeps in `wall_time` and N-API tests with\n  deterministic `setImmediate` turns and a fake `performance.now` clock.\n- Optimize `miniz_oxide`, `flate2`, `bincode`, and `syntect` in dev and\n  test profiles so grammar loading runs fast in `oxc_coverage_reports`.\n- Cache manifest file lists atomically in `prepare-package-surface.sh`\n  and parallelize isolated fixture checks with `Promise.allSettled`.\n\n* docs: codify permanent-test keep bar and workflow target guard\n\nDocument the permanent-test keep bar across `AGENTS.md`,\n`CONTRIBUTING.md`, `crates/oxc_coverage_instrument/AGENTS.md`, and\n`.github/pull_request_template.md`. Separate ephemeral fix proof\n(`Tests kept: none` is valid for narrow fixes covered by existing\nsuites) from permanent CI tests while keeping real-project validation\nmandatory for bug fixes.\n\nExtend `scripts/release-workflow-policy.test.mjs` to validate every\nNode script, shell script, `check.sh` profile, and Cargo test target or\n`--exact` test referenced by `.github/workflows/*.yml`.\n\n* chore: update serde_json to 1.0.157 for RustSec advisories\n\nBump serde_json from 1.0.154 to 1.0.157 in Cargo.lock to resolve RUSTSEC-2026-0649 and RUSTSEC-2026-0650.",
          "timestamp": "2026-12-07T23:52:46+01:00",
          "tree_id": "be681bc12cf7ca3dcd0af6f24bb516984b4d1c5b",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/7f243eb8c7e451a1b208f7197e2b9f1b728ef705"
        },
        "date": 1796684101624,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106053504,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f18f7ddfa9246be865c33542d5773e22fc189628",
          "message": "chore(deps): bump two-face from 0.5.2+bat-0.26.1 to 0.5.3+bat-0.27.0 (#384)\n\nBumps two-face from 0.5.2+bat-0.26.1 to 0.5.3+bat-0.27.0.\n\n---\nupdated-dependencies:\n- dependency-name: two-face\n  dependency-version: 0.5.3+bat-0.27.0\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-09T04:15:28Z",
          "tree_id": "6a1220a7fbd78207ffd8fb3bc17a40409dc09b33",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f18f7ddfa9246be865c33542d5773e22fc189628"
        },
        "date": 1796789879272,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106054808,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "90135a89c0f5c3a97562e5511a3b775bfa70aa1d",
          "message": "docs: shorten AGENTS.md and import it for Claude (#387)\n\nAGENTS.md loads for each task, but about a quarter of it was reference\ntext or setup that other sections already gave.\n\n- Move the helper script table to scripts/README.md.\n- Remove the Node binding block and the reference regeneration block.\n  The build steps and the crate guide already give them.\n- Point to the crate guide before a change in that crate.\n- CLAUDE.md imports AGENTS.md, so Claude gets the same rules.\n- CONTRIBUTING.md: run the profiles that the change touches. all-local\n  is for the N-API binding, the package surface or a change in more\n  than one crate. The pre-push hook runs pre-push.\n- Name the command for the real-project check, the commit signing\n  command and the commitlint check. Run the corpus gates after a change,\n  not before it.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-09T20:06:35Z",
          "tree_id": "33eed563e153c7951058eff3c677f2442aaba0bc",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/90135a89c0f5c3a97562e5511a3b775bfa70aa1d"
        },
        "date": 1796846915403,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106054808,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "4e0cd90d9bef679e537b445766cd9734e1428588",
          "message": "chore(deps): bump rustc-hash from 2.1.3 to 2.1.4 (#390)\n\nBumps [rustc-hash](https://github.com/rust-lang/rustc-hash) from 2.1.3 to 2.1.4.\n- [Release notes](https://github.com/rust-lang/rustc-hash/releases)\n- [Changelog](https://github.com/rust-lang/rustc-hash/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/rust-lang/rustc-hash/compare/v2.1.3...v2.1.4)\n\n---\nupdated-dependencies:\n- dependency-name: rustc-hash\n  dependency-version: 2.1.4\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-16T04:13:26Z",
          "tree_id": "a24ad3d4b2f8b14396403315c6df35cd2c353e1f",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/4e0cd90d9bef679e537b445766cd9734e1428588"
        },
        "date": 1797394611944,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106057528,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "437255eccb1929c31dff6c014c535d284bde7174",
          "message": "chore: update funding metadata to fallow-rs and thanks.dev (#394)",
          "timestamp": "2026-12-16T14:17:09+01:00",
          "tree_id": "c878dc52f4f2ef1e8ed61e5967621c46f5cc3e38",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/437255eccb1929c31dff6c014c535d284bde7174"
        },
        "date": 1797427117068,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106057528,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "493737517b9f166fd2b3606167dd70e7f7637df6",
          "message": "feat(instrument): add a log2 histogram to wall-time entries (#399)\n\n* feat(instrument): add a log2 histogram to wall-time entries\n\nEach `f[id]` entry on `__fallow_wall_time__` now has a `histogram` field. It is an array of 16 monotonic call counts by total wall time. Consumers can estimate percentiles from it.\n\nThe array is part of the entry literal, and `Math.clz32` gives the bucket index. A check before the shift keeps calls of 4096 ms or more in the last bucket.\n\nCloses #388\n\n* fix(instrument): keep histogram errors out of instrumented functions\n\nThe recorder threw a `TypeError` into the instrumented call in two cases. A store entry from an instrumenter without histograms had no array. A module binding named `Math` had no `clz32`.\n\nThe recorder now creates a missing array. The preamble selects a fallback when `Math.clz32` is absent.",
          "timestamp": "2026-12-22T08:07:25+01:00",
          "tree_id": "9a48e6f458873da597bd4c171e82a0c7aa21c493",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/493737517b9f166fd2b3606167dd70e7f7637df6"
        },
        "date": 1797923369110,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106058288,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "39195b6e9aa46f2aa2db4a2b0e717976dde1eb9a",
          "message": "feat(v8): add merge_script_functions to combine V8 coverage across runs (#400)\n\n* feat(v8): add merge_script_functions to combine V8 coverage across runs\n\nPort of @bcoe/v8-coverage 1.0.2 mergeScriptCovs, with fixtures generated by the JavaScript original (scripts/generate-v8-merge-fixtures.mjs).\n\n* fix(v8): harden merge_script_functions against invalid and deep inputs\n\nValidate range nesting before building range trees so zero-width, inverted, out-of-root, or crossing children cannot trigger infinite recursion or u32::MAX overflow.\n\nConvert tree normalization, splitting, and merging to iterative traversals so deeply nested V8 coverage trees do not overflow the thread stack. Clamp negative counts defensively to 0, avoid cloning child lists during split, document block precedence and Node 22 class initializer behavior, and add edge-case fixtures and tests.\n\n---------\n\nCo-authored-by: stanlrt <63193889+stanlrt@users.noreply.github.com>",
          "timestamp": "2026-12-22T09:06:50+01:00",
          "tree_id": "e39f12b66d345b8cf74e20da6e1f1a091bdfe567",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/39195b6e9aa46f2aa2db4a2b0e717976dde1eb9a"
        },
        "date": 1797926938989,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106080784,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a0151594cd21121f9c96ccabe1d724c8c2eb9d1f",
          "message": "chore(deps): bump the napi group with 3 updates (#375)\n\nBumps the napi group with 3 updates in the / directory: [napi](https://github.com/napi-rs/napi-rs), [napi-build](https://github.com/napi-rs/napi-rs) and [napi-derive](https://github.com/napi-rs/napi-rs).\n\n\nUpdates `napi` from 3.16.2 to 3.17.0\n- [Release notes](https://github.com/napi-rs/napi-rs/releases)\n- [Commits](https://github.com/napi-rs/napi-rs/compare/napi-v3.16.2...napi-v3.17.0)\n\nUpdates `napi-build` from 2.6.0 to 2.7.0\n- [Release notes](https://github.com/napi-rs/napi-rs/releases)\n- [Commits](https://github.com/napi-rs/napi-rs/compare/napi-build-v2.6.0...napi-build-v2.7.0)\n\nUpdates `napi-derive` from 3.7.1 to 3.8.0\n- [Release notes](https://github.com/napi-rs/napi-rs/releases)\n- [Commits](https://github.com/napi-rs/napi-rs/compare/napi-derive-v3.7.1...napi-derive-v3.8.0)\n\n---\nupdated-dependencies:\n- dependency-name: napi\n  dependency-version: 3.16.3\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: napi\n- dependency-name: napi-build\n  dependency-version: 2.7.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n  dependency-group: napi\n- dependency-name: napi-derive\n  dependency-version: 3.7.2\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n  dependency-group: napi\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-22T09:13:22+01:00",
          "tree_id": "8f9e178cc8b620d03fe1e5d0aaeb664badc0d26e",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/a0151594cd21121f9c96ccabe1d724c8c2eb9d1f"
        },
        "date": 1797927375120,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106080784,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "645d31a3ea56cd1190b5c8b4fdec364ce8ff5bd6",
          "message": "feat(types): add merge_coverage_map with istanbul-lib-coverage semantics (#401)\n\n* feat(types): add merge_coverage_map with istanbul-lib-coverage semantics\n\nFixtures are generated by @vitest/istanbul-lib-coverage 2.1.1 (scripts/generate-types-merge-fixtures.mjs).\n\n* fix(types): handle placeholder files, harden merge edge cases, and cache container scan\n\n- Preserve all: true placeholder files in MergeableCoverageMap and match @vitest/istanbul-lib-coverage merge rules.\n- Traverse statementMap, fnMap, and branchMap positions explicitly so entries keyed start or end keep unknown columns.\n- Use checked arithmetic when renaming colliding (anonymous_N) functions to prevent overflow on u64::MAX.\n- Precompute ordered container candidates once per side in merge_prop on unmatched entries.\n- Move the merge contract and intentional differences into public rustdoc on merge_coverage_map with a doctest example.\n- Compare tests/merge.rs output directly against raw fixture JSON values and add regression tests and the all-placeholder fixture.\n\n---------\n\nCo-authored-by: stanlrt <63193889+stanlrt@users.noreply.github.com>",
          "timestamp": "2026-12-22T09:17:23+01:00",
          "tree_id": "7d3dd75cd8a56f3e146fe6f674fef5a84ee3730a",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/645d31a3ea56cd1190b5c8b4fdec364ce8ff5bd6"
        },
        "date": 1797927536407,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106081856,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "b5c835884673fbf2e50ae078ae805010f7725722",
          "message": "chore(deps): bump serde from 1.0.229 to 1.0.230 (#389)\n\nBumps [serde](https://github.com/serde-rs/serde) from 1.0.229 to 1.0.230.\n- [Release notes](https://github.com/serde-rs/serde/releases)\n- [Commits](https://github.com/serde-rs/serde/compare/v1.0.229...v1.0.230)\n\n---\nupdated-dependencies:\n- dependency-name: serde\n  dependency-version: 1.0.230\n  dependency-type: direct:production\n  update-type: version-update:semver-patch\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-22T09:28:07+01:00",
          "tree_id": "0b9e85cc1f73007c12482e9b284f88e07bfe7b6e",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/b5c835884673fbf2e50ae078ae805010f7725722"
        },
        "date": 1797928246908,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 106085936,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "fc86af92395d3764c9d14a8f8d95b99cb8228ddc",
          "message": "feat(reports): show wall-time samples in the HTML report (#405)\n\n`HtmlOptions::with_wall_time` accepts the samples that instrumented code\nwrites to `globalThis.__fallow_wall_time__`. Pages with sampled functions get\na table with self time, total time, mean, p95, maximum, samples and an inline\nlog2 histogram. A script adds sort buttons, a filter and a toggle for hot\nfunctions.\n\nThe samples use the `fnMap` ids of the collected coverage map. The report\nfinds each function again after the source-map remap, and adds the samples of\nfunctions that the remap folds together.\n\nA report without a matching sample keeps the same bytes as before. The\n`wall-time.css` and `wall-time.js` files exist only in a report with samples.\n\nThe command line reads the samples from `report --wall-time-file <file>`.",
          "timestamp": "2026-12-22T13:00:20+01:00",
          "tree_id": "fd03a6d28632b01a21997bc3595513d77687c3b0",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/fc86af92395d3764c9d14a8f8d95b99cb8228ddc"
        },
        "date": 1797941022820,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 109289456,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "608e0376703d7dde779f5d26782d6e0ce1a88975",
          "message": "feat(napi): add Vitest coverage providers with a native merge (#404)\n\n* fix(v8): count a statement from the range at its start\n\nV8 can end a range inside a statement, for example before the last arm of a conditional return after a throw. The count then came from the outer range. A statement whose value is a function took the number of calls.\n\n* feat(source-maps): add exact range ends\n\nRangeEnds::Exact follows @vitest/istanbul-lib-source-maps 2. The default stays the rule of istanbul-lib-source-maps 5.\n\n* feat(instrument): add options for a Vite host\n\nAdd v8_to_istanbul_with_options, compose_output_source_map, range_ends, and the coverage hash in the result. An eager composition now numbers anonymous functions as the deferred remap does, and it drops an if that has only its implicit else left.\n\n* feat(napi): add the Vitest coverage providers and a native collector\n\n* test: compare the coverage providers with the Vitest providers\n\nThe example runs in CI. The real-project benchmark can install a packed branch build and measure both providers.\n\n* test: fix the provider checks for CI\n\n* fix(v8): count a curried arrow from its own range\n\nThe body of (a) => (b) => a + b has the range of the inner arrow, so the outer function took the count of the inner one. Also keep synthetic nodes out of the ignored Vite code, and use the HTML report of Vitest by default.\n\n* fix(v8): count both arms of a conditional that awaits\n\nV8 gives one range for both arms when the first arm ends with an await and\nthe arms ran equally often. The first arm got the count of the parent, and\nthe second arm got 0. Each arm now gets the count of that range.\n\nA script that is one statement gets the count of the script range again.\n\n* test: compare lcov branches by order and install the provider peers\n\n* docs: describe the Vitest coverage providers in the README\n\n* refactor(instrument): name the line and column span type\n\n* fix(v8): count a default function value from its own calls\n\nA default value that is a function got the call count of the outer function,\nalso when no call used the default. It now gets its own call count, which is\nwhat @vitest/coverage-v8 reports.\n\n* fix(napi): use new ignore comments and file URL sources in the providers\n\n- A watch rerun uses the ignore comments of the changed source, also when\n  the code around them is the same.\n- A source map can name its sources by file URL or with a sourceRoot.\n- A report with the file name \"-\" goes to the terminal.\n\n* test: compare thresholds with Vitest and measure the JSON time\n\n* test: build the collector options in one expression\n\n* docs: add the measurements of the Vitest coverage providers\n\n* perf(v8): find the range of a location with an index\n\nEach statement, function and branch arm scanned the list of all V8 ranges.\nThe rules for a statement and for a function read more of that list, so the\nconversion of a large script became up to 3 times slower. A segment tree over\nthe range offsets now gives the first match without a scan.\n\n* perf(v8): find ranges by their start instead of with a segment tree\n\nThe segment tree made small scripts slower, because it took longer to build\nthan the lookups took. The ranges are now in order of their start. A lookup\ngoes back from the offset and skips the ranges that end before it.",
          "timestamp": "2026-12-22T13:11:07+01:00",
          "tree_id": "16b8763b706cf2742992e003d5855f126d0fe3c6",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/608e0376703d7dde779f5d26782d6e0ce1a88975"
        },
        "date": 1797941579868,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 109314112,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "17ea416a09d7f91171d6a9e7d9acba263830cec3",
          "message": "chore(deps): batch the failing Dependabot updates (#402)\n\n* chore(ci): bump five pinned GitHub Actions\n\nBump these actions to their latest releases:\n\n- EmbarkStudios/cargo-deny-action 2.1.1 to 2.1.4 (#369)\n- CodSpeedHQ/action 5.6.3 to 5.8.0 (#370)\n- ossf/scorecard-action 2.5.0 to 2.6.0 (#371)\n- astral-sh/setup-uv 10.3.3 to 10.4.0 (#372)\n- taiki-e/install-action 2.90.3 to 2.90.8 (#373)\n\n* chore(deps): bump the napi toolchain, emnapi, and Babel preset\n\nBump the N-API npm dependencies:\n\n- @napi-rs/cli 3.10.12 to 3.12.0 (#391)\n- @napi-rs/wasm-runtime 1.2.7 to 1.3.0 (#391)\n- emnapi, @emnapi/core and @emnapi/runtime 2.0.0-beta.3 to 2.0.0-beta.5 (#383)\n- @babel/preset-typescript 8.0.7 to 8.1.8 (#392)\n\nThe WASI platform manifests now pin the same emnapi versions and\n@napi-rs/wasm-runtime ^1.3.0, so version-sync passes.\n\n@napi-rs/wasm-runtime 1.3.0 bundles emnapi plugins that use the emnapi 2\naddonModule field. The patch-wasi-emnapi-plugins script is no longer\nnecessary, and the new napi CLI template does not match its patterns.\nThis commit removes the script, its test, and its CI and release steps.\n\nCloses #369\nCloses #370\nCloses #371\nCloses #372\nCloses #373\nCloses #383\nCloses #391\nCloses #392",
          "timestamp": "2026-12-22T12:20:07Z",
          "tree_id": "0027750d989c91b2889c5ccce9b37c4d5164275c",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/17ea416a09d7f91171d6a9e7d9acba263830cec3"
        },
        "date": 1797942134285,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 109314112,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f4d0feced78691a5f0bd34146ece58aa5724df4c",
          "message": "refactor(instrument)!: put the Fallow extensions behind Cargo features (#408)\n\n* refactor(instrument)!: put the Fallow extensions behind Cargo features\n\nThe default build of `oxc_coverage_instrument` is now core coverage. It has\nno `sha2` dependency and no wall-time transform.\n\n- The `function-identity` feature adds\n  `InstrumentOptions::function_identity_overlay`. `sha2` is an optional\n  dependency of this feature.\n- The `wall-time` feature adds `InstrumentOptions::wall_time`,\n  `WallTimeOptions`, `WALL_TIME_VARIABLE` and\n  `InstrumentError::InvalidWallTimeSampleRate`.\n- The `fallow` feature enables both.\n\nThe CLI enables `wall-time`. The N-API binding enables `fallow`. The behavior\nof both does not change.\n\nOne `cfg` attribute gates each extension module. A core build compiles\n`wall_time_disabled.rs`, which has the same items with empty bodies. The\ntraverse thus has no wall-time field and no wall-time branch.\n\n`FileCoverage::x_fallow_function_map` stays in `oxc_coverage_types` without a\ngate. A gated public field breaks each struct literal in a build that enables\nthe feature, and a build without the field loses the overlay of a coverage\nfile that it reads and writes.\n\nBREAKING CHANGE: a consumer of the function identity overlay or of wall-time\nsampling must enable the `function-identity`, `wall-time` or `fallow` feature.\n\n* ci: add the feature-matrix profile and the boundary check\n\nA workspace build enables the Fallow extensions, because the CLI and the\nbinding enable them. No workspace profile compiles the core build of the\ninstrumenter.\n\n`./scripts/check.sh feature-matrix` tests and lints the instrumenter with no\nfeature, with each extension, and with all features. It then runs\n`scripts/check-feature-boundaries.mjs`:\n\n- The dependency check reads `cargo tree` for each feature set. A core build\n  must not reach `sha2`. No instrumenter build may reach a reporter crate or\n  an `html` dependency. No reporter build may reach the instrumenter.\n- The binary check builds the `instrument` example with and without the\n  `fallow` feature and searches the executable for extension text. The build\n  with the feature must contain the text, which proves that the search works.\n\nThe Linux `check` job runs the profile. The Binary Size workflow now also\ntracks the size of the instrumenter example for both builds.\n\nARCHITECTURE.md and AGENTS.md describe the boundary and its rules. The README\nof `oxc_coverage_reports` said that the `html` feature is opt-in. The feature\nis on by default, and the README now says so.\n\n* fix(instrument): reserve the `_clz` wall-time helper binding\n\nThe wall-time helper text declares `<cov_fn>_clz` for the histogram bucket.\nThe list of reserved suffixes did not contain `_clz`. A program that declares\na binding with that name got a second declaration of it in the instrumented\noutput.\n\nA unit test now reads each helper name from the helper text and fails when\nits suffix is not reserved.\n\n* perf(source-maps): clone the function id only for an overlay entry\n\n`fan_out_functions` cloned the function id for each function, also when\nthe coverage had no `x_fallow_functionMap` overlay. The `f` insert now\ntakes the id by value. Only an overlay entry clones it.\n\nFor coverage without an overlay, the remap does one `Option` check for\neach function and no allocation.\n\n* test(instrument): check each wall-time helper binding in the output\n\nThe test reads the helper names from the instrumented output. It then\ndeclares each name in the source and checks that the instrumenter picks\nanother coverage function name. A helper that is not in the reserved\nlist fails the test.\n\nThe test replaces the unit test that read the private suffix list.\n\n* ci: tighten the boundary check and name the matrix features\n\nThe boundary check now reads build dependencies also, and has rules for\neach extension alone and for `ast-api`. A leak through one feature or\nthrough a build script fails the check.\n\nThe feature matrix uses `--features fallow,ast-api` and not\n`--all-features`. `--all-features` enables `codspeed`, and that\nbenchmark target runs only under `cargo codspeed`.\n\n`ARCHITECTURE.md` and the agent guides state what the matrix tests and\nwhat it only lints.",
          "timestamp": "2026-12-22T13:33:42+01:00",
          "tree_id": "ad1f11c208078b494a7b5aff531aeed2e60c98ae",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f4d0feced78691a5f0bd34146ece58aa5724df4c"
        },
        "date": 1797943055135,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 108766056,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 70421848,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 73205264,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c26f88d18cb4617a2a4ba64d5139a901af9df854",
          "message": "fix: match the JavaScript references for remaps, merges and JSON counts (#406)\n\nDifferential tests against the JavaScript implementations found these\ndifferences.\n\n- V8 conversion: a statement whose value is a function gets 0 when V8 leaves\n  out the script record, which occurs after a counter reset. Before, it got\n  the call count of the function.\n- Coverage JSON: an integer outside the `u32` range is clamped. Before, one\n  such counter or a `column: -1` rejected the full map. V8 range counts\n  above `u32::MAX` are clamped too.\n- `drop_unmapped`: an `if` is dropped when only its implicit `else` is left.\n  Before, the single-file remap and the eager compose kept it.\n- Eager compose: `if` branches with an implicit `else` that map to the same\n  span are merged.\n- `merge_script_functions`: a valid range after a crossing range is kept.",
          "timestamp": "2026-12-22T13:50:24+01:00",
          "tree_id": "02e798debcd06ba0e865707303b961488c76b21c",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c26f88d18cb4617a2a4ba64d5139a901af9df854"
        },
        "date": 1797944078693,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 108809064,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 70428216,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 73211640,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "64357c037d1ff3ad206365e8cbfea547fca8114c",
          "message": "feat(instrument)!: insert the coverage setup as AST and isolate the transform kernel (#409)\n\n* feat(instrument)!: insert the coverage setup as AST and isolate the transform kernel\n\nThe transform kernel is now in `crates/oxc_coverage_instrument/src/kernel/`.\nThe kernel uses only Oxc crates. The new unpublished crate\n`oxc_coverage_transform` compiles the same sources alone, and its tests\nenforce that dependency boundary.\n\nKernel:\n\n- `instrument_counters` adds the counters to a host program and returns the\n  statements, functions and branches as byte spans.\n- `insert_coverage_setup` adds the coverage setup as AST statements at the\n  start of the program. The code generator prints the setup. The text\n  marker, the replacement of the marker, and the source-map line shift are\n  gone. The coverage data is one `JSON.parse` call on a template literal, or\n  an object literal when the program declares a binding named `JSON`.\n- The returned scoping describes the instrumented program, so a host needs\n  no second semantic pass.\n- A `TransformHooks` value carries the host extensions. The kernel has no\n  Cargo feature and no Fallow extension code.\n\nAdapter:\n\n- `src/adapter.rs` converts the kernel records to the Istanbul coverage map\n  and holds the input-map gate.\n- The wall-time wrapper and the function identity overlay stay behind the\n  `wall-time` and `function-identity` features, outside the kernel.\n- A JSON writer for the coverage map and key-ordered map construction\n  replace the generic serializer on the hot path.\n\n`crates/oxc_coverage_transform/tests/bundler_pipeline.rs` is a prototype of\na bundler host: one parse, one semantic pass, `oxc_transformer`, the kernel,\nand one print.\n\nBREAKING CHANGE: `InstrumentProgramResult` of the `ast-api` feature has no\n`preamble` field. The program already contains the setup, and the new\n`instrumented` field is `false` for a file with an ignore-file hint.\n`InstrumentError::PreambleError` is deprecated because no code path returns\nit.\n\n* test(transform): read the manifest with either line ending\n\nA Windows checkout has CRLF line endings in Cargo.toml. The dependency policy test split the manifest on LF only and found no dependencies table there.",
          "timestamp": "2026-12-22T14:58:49+01:00",
          "tree_id": "39bc48cfb21a468ea88bd62dc87901a6035e4cbb",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/64357c037d1ff3ad206365e8cbfea547fca8114c"
        },
        "date": 1797948410673,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110217240,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71436784,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 74596968,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "360823a16882aa49b874bbce0085159891b6da08",
          "message": "test(instrument): instrument each conformance fixture once (#413)\n\nThe seven tests of a conformance fixture each instrumented the fixture and\nmost of them parsed the Istanbul reference again.\n\nStore both in one `OnceLock` per fixture. The seven tests read the shared\nvalue. The test names and the assertions stay the same.\n\nA panic in the initializer leaves a `OnceLock` empty. Each test then loads\nthe fixture again and reports the path of the missing file.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-22T23:56:41Z",
          "tree_id": "a867655989163c5c94f77c0ee5d29bd55c7006d8",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/360823a16882aa49b874bbce0085159891b6da08"
        },
        "date": 1797984078881,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110217240,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71436784,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 74596968,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "bd548b71e9898b7139375b50a2bec24d8f663a08",
          "message": "refactor(source-maps)!: collapse the remap API to three functions (#417)\n\nThe remap API had 18 entry points: three result shapes, three places to find\na source map, and an options twin for each. Three functions replace them. A\n`SourceMaps` argument selects the place, and a `RemapOptions` argument holds\nthe behavior switches.\n\n- `SourceMaps::Embedded` uses only the embedded `inputSourceMap`.\n- `SourceMaps::Loader` uses the embedded map first, then the loader.\n- `SourceMaps::Store` uses the store entry first, then the embedded map.\n- `SourceMapStore` is a container without remap methods.\n- `RemapOptions` is `#[non_exhaustive]` and has `new` and\n  `with_drop_unmapped`.\n- `oxc_coverage_instrument` also re-exports `SourceMaps` and\n  `remap_coverage_to_map`.\n\nThe remap results and the JavaScript API do not change. The README of\n`oxc_coverage_source_maps` has a migration table.\n\nBREAKING CHANGE: `remap_coverage`, `remap_coverage_to_map` and\n`remap_coverage_map` take a `SourceMaps` and a `RemapOptions` argument.\nThese functions are removed: `remap_coverage_with_options`,\n`remap_coverage_with_loader`, `remap_coverage_with_loader_and_options`,\n`remap_coverage_to_map_with_options`, `remap_coverage_to_map_with_loader`,\n`remap_coverage_to_map_with_loader_and_options`,\n`remap_coverage_map_with_options`, `remap_coverage_map_with_loader` and\n`remap_coverage_map_with_loader_and_options`. These `SourceMapStore` methods\nare removed: `transform_coverage`, `transform_coverage_with_options`,\n`transform_coverage_to_map`, `transform_coverage_to_map_with_options`,\n`transform_coverage_map` and `transform_coverage_map_with_options`.\n`GeneratedLineShift` and the `shift` argument of\n`finalize_generated_source_map` are removed. A struct literal of\n`RemapOptions` does not compile outside `oxc_coverage_source_maps`.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:07:16Z",
          "tree_id": "da5f314f2fd6caffea508ac687361f5a859d7ec8",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/bd548b71e9898b7139375b50a2bec24d8f663a08"
        },
        "date": 1797984711497,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110225384,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71499392,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 74661064,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "7a4b2b53bfb97f39030253f59ca0d5aa1362203b",
          "message": "fix: keep every file in the report tree and gate on the rendered html summary (#416)\n\n* fix(report): keep each coverage key as its own file in the report tree\n\nThe report tree stores files by leaf name and drops empty path segments.\nThe keys /src/x.js and src/x.js therefore gave one node, and the second\nfile replaced the first. The totals and every report lost a file.\n\nThe common prefix also used only the first path as its limit. A shorter\npath, such as a/b next to /a/b/x.js, lost all its segments and its file.\n\nEach key now gives one leaf. Files with the same normalized path get a\nnumber: x.js and x.js (2). The json-summary report applies the same rule\nto files that record the same path.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(cli): judge --fail-under on the summary that the html report shows\n\nThe html reporter remaps a coverage map with inputSourceMap entries and\nthen summarizes it. The CLI summarized the raw map for --fail-under. The\ngate could report 50% for a page that showed 100%.\n\nhtml::write and Format::write_to_dir now return the report tree that the\npages show. The CLI gate reads that tree and does not summarize again.\nwriteHtmlReport of the npm package returns the total metrics of the same\ntree, because summarizeCoverage does not remap.\n\nThe CLI usage text and README state which formats remap.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(report): keep numbered file names unique and in path order\n\nA numbered file could take the name of a subfolder in the same folder.\nThe keys /x.js, x.js and x.js (2)/y.js gave two children with the name\nx.js (2). The number now also skips the names of subfolders.\n\nThe files of a folder now sort by their final name, so x.js (3) follows\nx.js (2).\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(reports): reserve the total key of json-summary for the aggregate\n\nA file with the recorded path total gave a second total key. A JSON\nparser keeps the last one, so the file replaced the aggregate. Such a\nfile now gets the key total (2).\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:13:28Z",
          "tree_id": "ed042ac8410cdbd528214b7edba5a26d9ad2fa05",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/7a4b2b53bfb97f39030253f59ca0d5aa1362203b"
        },
        "date": 1797985047796,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110563960,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71499392,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 74661064,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c87af70b85926440db757f2c0065d62e0eca03d4",
          "message": "perf(instrument): cut the cost of the Istanbul adapter (#418)\n\n* perf(instrument): look up positions without a walk over the source line\n\n`LineIndex` walked each character from the line start for every position\nof a source that is not pure ASCII. One non-ASCII character in the file was\nenough, and the cost was quadratic in the length of a line.\n\nThe index now records the multi-byte characters once. A position reads the\nline from a block table and searches only the multi-byte characters of that\nline. The scan for line ends tests eight bytes at a time.\n\n`instrument` builds one index for each file. The unhandled pragmas use the\nsame index as the coverage map.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* perf(instrument): build and serialize the coverage map with fewer copies\n\nThe adapter converted each kernel record to a location list, then to a list\nof optional entries, and then to the maps of `FileCoverage`. It now converts\neach record directly in the key order of the map.\n\nThe coverage JSON writer appended each number as a sequence of `char`\nvalues, with a UTF-8 encode step for each digit. It now writes bytes, and\ntwo digits at a time. One UTF-8 check covers the complete text.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* perf(instrument): parse the input source map only for a composition\n\n`instrument` parsed the input source map for each call that emits a source\nmap. With `compose_output_source_map` and `compose_input_source_map` both\noff, no later step reads the parsed map. The Vitest provider uses these\noptions.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* perf(instrument): hash the coverage json eight bytes at a time\n\nThe hash guard of the coverage object is the DJB31 hash of the coverage\nJSON. The hash multiplied once for each byte, and each multiplication\nwaited for the one before it. That loop was the most expensive function of\nthe adapter for a large file.\n\n`djb31_hex` now adds eight bytes with one step. The hash value does not\nchange.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(instrument): build no line index for an ignored file\n\nA file with an ignore-file pragma has no coverage location. `instrument`\nstill built the line index for it, which uses 8 bytes for each line. A\ngenerated file with millions of lines then needed tens of megabytes.\n\nThe ignore-file path now builds the index only to locate an unhandled\npragma. Every other path builds one index for each file.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(instrument): cover a line end at the end of the source\n\nThe position test had no source that ends in a carriage return, so it did\nnot detect an index that ignores this line end. The doc comment of\n`LineIndex` now states the memory cost of multi-byte characters.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:27:37Z",
          "tree_id": "3c2a13ca1085c7f153bca7c818cd2018c0bdf261",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c87af70b85926440db757f2c0065d62e0eca03d4"
        },
        "date": 1797985883650,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111012624,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71439504,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 75063184,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "71c710afdd7350d3283002d05a9d98f3f8f67f4f",
          "message": "feat(transform): publish the transform kernel as a crate (#419)\n\n* refactor(instrument): move the transform kernel to the oxc_coverage_transform crate\n\n`crates/oxc_coverage_transform/src/` owns the kernel sources, and\n`oxc_coverage_instrument` depends on that crate. The kernel files have no\ncontent change. Only the import paths of the adapter change, so the\ninstrumented output is the same.\n\nThe commit deletes `tests/dependency_policy.rs`. The test read the kernel\nfiles as text to find a path or a crate name from outside the kernel. The\ncrate boundary now makes the compiler reject them.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* feat(transform): publish the transform kernel as a crate\n\nA bundler or a test runner can now depend on the kernel alone. Before, it\nhad to take `oxc_coverage_instrument` with the parser, the printer, the\nsource-map crates, and the Istanbul data model.\n\n- The manifest has version 0.1.0 and no `publish = false`. The package\n  contains the sources and the README.\n- The README and the crate docs describe the host contract. The README\n  example is a complete host, and the doctests compile and run it.\n- The release workflow publishes the crate before\n  `oxc_coverage_instrument`.\n- The manifest has no cargo-shear exception. cargo-shear can read the\n  imports in the package directory.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(transform): check the kernel dependencies in the feature matrix\n\n`scripts/check-feature-boundaries.mjs` has two rules for\n`oxc_coverage_transform`:\n\n- The full tree must not contain the parser, the printer, the transformer,\n  `serde_json`, a source-map crate, or another crate of the workspace.\n- The direct dependencies must contain the seven Oxc crates and must not\n  contain `serde`. The full tree contains `serde` through `oxc_index`.\n\nThe reporters and the data crates must not reach the kernel.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: describe oxc_coverage_transform as the owner of the kernel\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* refactor(transform): use the visibility that clippy requires at a crate root\n\nThe parent of each kernel module is the crate root, so `pub(super)` on an\nitem has the meaning of `pub(crate)`. `clippy::redundant_pub_crate` rejects\nthat in a private module. The modules stay private and the crate root exports\nthe same items, so the public API is the same.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* feat(transform): export IgnoreType and document the bT counters\n\n`PragmaMap::get` and `PragmaMap::get_for_node` return `IgnoreType`, but a\nhost could not name that type. The crate root now exports it.\n\nWith `TransformOptions::report_logic`, the setup increments\n`bT[id][arm]`. The README and the item docs state which entries the\ncoverage data of the host needs. Without them, the instrumented program\nthrows a `TypeError`.\n\nThe README links to files outside the package use full repository URLs, so\nthey resolve on crates.io.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(transform): compare the kernel manifest with an exact list\n\n`scripts/check-feature-boundaries.mjs` rejects each dependency of\n`oxc_coverage_transform` that is not one of the seven Oxc crates. It reads\n`cargo metadata`, so it also sees optional, target-specific and build\ndependencies.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* ci: publish oxc_coverage_transform before the other crates\n\nTrusted publishing cannot create a crate on crates.io. When the manual first\npublication is absent, the job now fails before it publishes another crate.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:39:21Z",
          "tree_id": "5f70696c5a7b19fa36dccf461ea62628d362c270",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/71c710afdd7350d3283002d05a9d98f3f8f67f4f"
        },
        "date": 1797986622663,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111359096,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71723160,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 75452808,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "8b06f087ae3e935052095852f4cf787b96a8fbf6",
          "message": "refactor(reports)!: merge the reporter crates and make html and highlight opt-in (#420)\n\n* refactor(reports)!: merge oxc_coverage_report into oxc_coverage_reports\n\nThe two crates had no user that takes one without the other. The split copied\nthe npm layout of Istanbul. `oxc_coverage_reports` now owns the summary\nmetrics, the report tree, the visitor and the reporters.\n\n- `summary.rs` and `projection.rs` read branch arms and line hits through the\n  same functions. The doc comment of `CoverageSummary` states which map sets\n  each total. No number in a report changes.\n- `CoverageMap` is the alias of `oxc_coverage_types`. The reporter crate\n  re-exports it.\n- The release workflow and the feature boundary rules no longer name the\n  removed crate.\n\nThe README of `oxc_coverage_reports` has a migration table.\n\nBREAKING CHANGE: the crate `oxc_coverage_report` is removed. Import\n`summarize`, `walk`, `Visitor`, `ReportNode`, `NodeKind`, `CoverageSummary`,\n`Metric` and `CoverageMap` from `oxc_coverage_reports`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* refactor(reports)!: make Format a stream format and html a separate entry point\n\n`Format::Html` made half of the calls on `Format` illegal: `write` returned an\nerror for `Html`, and `write_to_dir` returned an error for each other variant.\n\n- `Format` has only the five formats that write one stream. `write` returns\n  only the errors of the output.\n- `html::write` is the entry point of the HTML reporter. The module `html`\n  exists only with the `html` feature. The stub module is gone.\n- The CLI has its own `ReportTarget` for the choice between a stream format\n  and HTML. Its flags, messages and output do not change.\n- The N-API binding calls `html::write`. The WebAssembly binding keeps its\n  error for a threshold that is out of range.\n\nThe removed tests covered the runtime errors, which the types now exclude.\n\nBREAKING CHANGE: `Format::Html`, `Format::is_multi_file` and\n`Format::write_to_dir` are removed. Call `html::write`. `Format::parse(\"html\")`\nreturns `None`. `Format` is `#[non_exhaustive]`. `html::HtmlOptions` needs the\n`html` feature.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* feat(reports)!: make html opt-in and add the highlight feature\n\n`html` was a default feature, and it always built the syntax highlighter. The\nhighlighter is the largest part of a build with the HTML reporter.\n\n- `default` is empty.\n- `html` adds the HTML reporter. The source view is escaped text in the same\n  table, with the same gutter, hit counts and coverage classes.\n- `highlight` adds `html` and the token spans of the source view.\n- The CLI and the native N-API binding enable both features. Their output does\n  not change.\n- `check-feature-boundaries.mjs` rejects `syntect` and `two-face` in a build\n  with `html` and without `highlight`. CI tests that build.\n- docs.rs builds the crate with `highlight`.\n\nBREAKING CHANGE: the default build of `oxc_coverage_reports` has no HTML\nreporter. Enable `highlight` for the previous HTML report, or `html` for a\nreport without highlighted source.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* perf(reports): build the file names of a folder without a second map\n\n`name_files` moved each `FileCoverage` into a new `BTreeMap`, also in a folder\nwithout colliding names. CodSpeed reported `report_summarize/coverage_map[small]`\n10.39% slower for it.\n\n- The tree builder borrows each `FileCoverage`. The one clone goes into the\n  leaf node.\n- The files of a folder arrive in name order, so the names go into a `Vec`. A\n  sort runs only when a file got a numbered name.\n\nThe names and their order do not change.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs(reports): state the real file order of the json-summary report\n\nThe files follow `total` in the order of their keys, not in tree-walk order.\nThe collector is a `BTreeMap`, so `a.js` comes before `z/b.js`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:44:48Z",
          "tree_id": "0d7c188918fc4a7ee539efa3e7ac1450502621ee",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/8b06f087ae3e935052095852f4cf787b96a8fbf6"
        },
        "date": 1797986918015,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110893832,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71723160,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 75452808,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "da57ef653d96fb9d35b64ec6369692e4b49be581",
          "message": "feat(cli): accept options before the file and add --compat and --strip-typescript (#421)\n\n* feat(cli): accept instrument options before the file\n\nThe instrument command takes one file. Options can come before it, after\nit, or both. `--` ends the options, so a file name can start with `-`.\n\nA second positional argument fails with \"unexpected argument\" and exit\ncode 1. A first argument that starts with `-` goes to the instrument\nparser. An unknown option in that position prints the instrument usage.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* feat(cli): add --compat and --strip-typescript\n\n`--compat istanbul` selects the strict Istanbul profile. The error for an\nunknown profile and the usage text take the names from one table.\n\n`--strip-typescript` turns the TypeScript strip pass on with its default\noptions. Without the flag, the output keeps TypeScript syntax.\n\nThe usage text lists the wall-time options last, as the Fallow extension.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs(cli): state how --strip-typescript changes the coverage map\n\nThe strip pass removes syntax inside expressions before the instrumentation,\nso an entry can have a shorter span. An `enum`, or a `namespace` with runtime\ncode, gets its own entries. Type-only declarations have no entries.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(cli): cover a double dash as the value of an option\n\nAn option that takes a value consumes `--`. The options do not end there.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T00:59:43Z",
          "tree_id": "0292821892961fd0413a97cb9cb777c75d4b4eac",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/da57ef653d96fb9d35b64ec6369692e4b49be581"
        },
        "date": 1797987816872,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110930184,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage)",
            "value": 71723160,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions)",
            "value": 75452808,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "2f28d44b0ed60c4189b19bada16fa348a2001f5b",
          "message": "refactor(instrument)!: group the options into types and gate the TypeScript strip pass (#422)\n\n* refactor(instrument)!: group the source-map and TypeScript options into types\n\n`InstrumentOptions` had flat fields that mean nothing without another\nfield, and a struct literal stopped to compile when another crate in the\nbuild enabled a feature.\n\n- `InstrumentOptions` is `#[non_exhaustive]`. Callers start from `default()`\n  and chain the `with_*` methods, so a feature can add a field.\n- `InputSourceMap` holds the JSON of the input map, what the coverage map\n  does with it (`InputMapCoverage`), and whether the output map chains\n  through it.\n- `TypeScriptOptions` holds the decorator mode. `strict_null_checks` is a\n  field of `DecoratorMode::ExperimentalWithMetadata`, the only mode that\n  reads it.\n\nThe output and the JavaScript API do not change. The README of\n`oxc_coverage_instrument` has a migration table.\n\nBREAKING CHANGE: `InstrumentOptions` and `DecoratorMode` are\n`#[non_exhaustive]`, so a struct literal of `InstrumentOptions` does not\ncompile outside the crate. `input_source_map` is an\n`Option<InputSourceMap>`. These fields and their `with_*` methods are\nremoved: `compose_input_source_map`, `compose_output_source_map`,\n`range_ends`, `strip_typescript`, `decorator_mode` and\n`strict_null_checks`. `DecoratorMode::ExperimentalWithMetadata` has a\n`strict_null_checks` field.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* refactor(instrument)!: expose the coverage map JSON through an accessor\n\n`InstrumentResult` and `InstrumentProgramResult` had two public fields for\none datum: the typed `coverage_map` and its JSON text. A caller could\nchange one and not the other.\n\nThe JSON text is private now. `coverage_map_json()` returns the exact text\nthat the instrumented code embeds, whose hash is `coverage_hash`.\n`InstrumentResult::into_coverage_map_json()` returns the owned text without\na copy, for the N-API binding. The instrumenter still serializes the map\none time.\n\nBREAKING CHANGE: the `coverage_map_json` field of `InstrumentResult` and\n`InstrumentProgramResult` is a method.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* feat(instrument)!: put the TypeScript strip pass behind the typescript feature\n\n`oxc_transformer` and the crates below it were an unconditional dependency\nfor a strip pass that is off by default.\n\n- The `typescript` feature owns the `oxc_transformer` dependency. It is a\n  default feature.\n- The strip pass and its options are in `src/typescript.rs`, which one `cfg`\n  attribute gates.\n- The CLI and the N-API binding enable the feature explicitly.\n- The feature matrix also tests and lints the core build, which has no\n  default feature. The boundary check proves that the core build and the\n  extensions do not reach `oxc_transformer`, and that the default build does.\n- The Binary Size workflow measures the core example without the feature.\n\nBREAKING CHANGE: a dependency on `oxc_coverage_instrument` with\n`default-features = false` has no `InstrumentOptions::typescript`,\n`TypeScriptOptions` or `DecoratorMode`. Enable the `typescript` feature to\nkeep them.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(instrument): compile the ast-api tests without the typescript feature\n\nThe `ast_api` test module imported `oxc_transformer`, which only the\n`typescript` feature supplies. The tests did not compile with\n`--no-default-features --features ast-api`.\n\nThe tests that run a later transform are in one gated module. The scoping\nassertions run in both builds. The feature matrix tests and lints this\nfeature set.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs(instrument): correct the setup text and input map fallback claims\n\n- The setup does not always hold the exact text of `coverage_map_json()`.\n  It can hold an object literal, and an ignored file has no setup.\n- Text that is not JSON gives no `inputSourceMap`. Only valid JSON that\n  cannot compose stays embedded.\n- The fallback for a map with several sources drops unmapped entries.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* ci: name the size series of the examples without the TypeScript pass\n\nThe two instrumenter examples now build without the `typescript` feature.\nThe old series names joined two different builds in one chart line. The new\nnames start a new series for each example.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T01:09:26Z",
          "tree_id": "ff0c34b909efa5737dd4c12ec5bbc3e1a7cacc98",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/2f28d44b0ed60c4189b19bada16fa348a2001f5b"
        },
        "date": 1797988432062,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110923592,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43218808,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49268976,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f909bc82255d536c283805c9669debf7bee6d3df",
          "message": "docs: make each doc say what the code does (#423)\n\n* refactor(transform): make the source_text module private\n\nNo crate outside oxc_coverage_transform uses the module. Its one function is\nan internal helper of the ignore-hint reader.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n* chore: remove the justfile\n\nscripts/check.sh is the task runner of the repository. Each check recipe of\nthe justfile called one of its profiles.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n* chore: remove the redundant package homepage key\n\nCargo warns that package.homepage is redundant with package.repository in each\ncrate. Both keys had the same URL.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n* docs: state what the parity checks and the feature matrix prove\n\nThe Istanbul parity check compares the coverage-map fields, not bytes and\nnot the instrumented code. The feature matrix proves that the core build\ndoes not reach the extension dependencies and that its binary has no\nextension text. The docs now name the extension code outside the gated\nmodules.\n\nCorrect the Oxc version, the re-exports of the instrumenter, and the\ndescription of the remapped overlay in the same files.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n* docs: correct the remap and instrument API docs\n\n- `SourceMaps` is not `Send` and not `Sync`.\n- `remap_coverage_to_map` returns only the sources with surviving coverage.\n  It returns an empty map when no coverage survives.\n- `remap_coverage_map` sets the path of a pass-through entry to its key and\n  removes function identities without a function.\n- The N-API `instrument` docs do not list an error that no code returns.\n- The function identity comes from the path, the name, and the start line.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n* docs: correct the contributor guide, script list and zizmor comments\n\n- The clone directory is `oxc-coverage`, and CI does not run `actionlint`.\n- The zizmor comments describe trusted publishing, the cargo cache, and the\n  npm version check of `release-npm.yml`. No rule changes.\n- The script list has a row for each helper script.\n- The Node.js benchmark table runs each tool in its own process.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T01:27:50Z",
          "tree_id": "7eda7ff9a2140257c62007e20a2960743225fe52",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f909bc82255d536c283805c9669debf7bee6d3df"
        },
        "date": 1797989458152,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110923592,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43218808,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49268976,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "49699333+dependabot[bot]@users.noreply.github.com",
            "name": "dependabot[bot]",
            "username": "dependabot[bot]"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "aed8dbe2811c21977d6ff5c524fb9977db6769df",
          "message": "chore(deps): bump criterion2 from 3.0.5 to 3.2.0 (#429)\n\nBumps [criterion2](https://github.com/Boshen/criterion2.rs) from 3.0.5 to 3.2.0.\n- [Release notes](https://github.com/Boshen/criterion2.rs/releases)\n- [Changelog](https://github.com/Boshen/criterion2.rs/blob/main/CHANGELOG.md)\n- [Commits](https://github.com/Boshen/criterion2.rs/commits/v3.2.0)\n\n---\nupdated-dependencies:\n- dependency-name: criterion2\n  dependency-version: 3.2.0\n  dependency-type: direct:production\n  update-type: version-update:semver-minor\n...\n\nSigned-off-by: dependabot[bot] <support@github.com>\nCo-authored-by: dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
          "timestamp": "2026-12-23T06:31:51Z",
          "tree_id": "88026c2c031d2556bf491c69d90e4e6cbb365095",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/aed8dbe2811c21977d6ff5c524fb9977db6769df"
        },
        "date": 1798007754777,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110923592,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43224544,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49277528,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "ec6238fe2f9128b5e9bb1a6c84ee93c34e686a20",
          "message": "chore: give every crate and npm package version 0.23.0 (#432)\n\n* chore: give every crate and npm package version 0.23.0\n\nThe root manifest has one version in `[workspace.package]`, and each crate\ninherits it. `scripts/version.py` sets that version in every place and checks\nthat no place has another one. It replaces `check-version-sync.sh` and\n`sync-npm-versions.sh`.\n\nThe release workflow publishes the crates with one step that loops over the\ncrates in dependency order. The prepublication job fails when the tag is not\nthe workspace version. That rule replaces the comparison of each crate with\nits published source, and the step that wrote the tag into the npm manifests.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: describe the version policy and the release steps\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* ci: compare published crates with the tag before a release\n\nThe publish loop skipped a crate when the error text of `cargo publish`\ncontained \"already exists\". An unrelated error, or a crate from another\ncommit, also gave a skip. `version.py unpublished` now asks crates.io for each\ncrate at the workspace version and compares the archive with the checkout. A\ndifference fails the job before the first publish. Each `cargo publish` error\nfails the job.\n\n`version.py` accepts `MAJOR.MINOR.PATCH` only. It reads the complete publish\nlist, and it covers the platform package pins of each platform manifest.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: scope the version policy and describe the release guard\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T06:42:29Z",
          "tree_id": "fd4e7b57589101dd86bb600cbe823e275393fd40",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/ec6238fe2f9128b5e9bb1a6c84ee93c34e686a20"
        },
        "date": 1798008347013,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110867704,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43218648,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49263768,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c444c6e278c18f51ce000c886bee85501e4942d7",
          "message": "feat(napi)!: write the html report without the syntax highlighter (#433)\n\n* feat(napi)!: write the html report without the syntax highlighter\n\nThe native bindings of the npm package use the `html` feature of\n`oxc_coverage_reports` without `highlight`. The binary does not contain\n`syntect` or `two-face`. The source view shows escaped text without token\nspans. The CLI keeps both features.\n\n`check-feature-boundaries.mjs` checks the dependencies of the npm binding\nand of the CLI.\n\nBREAKING CHANGE: `writeHtmlReport` and `native-html` write source code\nwithout syntax colors. The CLI writes the report with syntax colors.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs(napi): give a complete command for the report with syntax colors\n\nThe migration table of the npm README lists only `writeHtmlReport`, the\nAPI of version 0.22. The README gives a complete command, and says that\nthe npm package does not contain the command line.\n\nThe comments of the HTML reporter say which text depends on the\n`highlight` feature.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T06:46:06Z",
          "tree_id": "215b592d31204f54b180f9e7f977df6370c385a9",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c444c6e278c18f51ce000c886bee85501e4942d7"
        },
        "date": 1798008551913,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 110867832,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43218648,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49263768,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "16de88ecb782f91b6f8739e89ec1bec6877e754d",
          "message": "refactor!: move the Fallow extensions to their own crate (#434)\n\n* feat(instrument): add an extension API behind the ast-api feature\n\nAn extension takes part in one instrumentation run through the trait\n`InstrumentExtension`. `instrument_with` takes source text and\n`instrument_program_with` takes a parsed program. `instrument` and\n`instrument_program` are the same code without an extension.\n\nThe host is generic over the extension. A run with `()` has no call and no\nbranch for one.\n\nThe wall-time and function-identity code of this crate now implements the\ntrait, so the stand-in module for a build without wall time is gone. The\ninstrumented code and the coverage maps do not change.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* refactor!: move the Fallow extensions to their own crate\n\nThe new crate `fallow_coverage_extensions` has the wall-time sampling and the\n`x_fallow_functionMap` overlay. It uses only the public API of\n`oxc_coverage_instrument`, with the `InstrumentExtension` trait of the\n`ast-api` feature. The crate is not published. The CLI and the N-API binding\ndepend on it. Their flags, options, messages and output do not change.\n\n`./scripts/check.sh feature-matrix` now proves that no feature set of the\ninstrumenter reaches the new crate or `sha2`.\n\n`scripts/version.py` also reads and writes the version of a crate with the\nprefix `fallow_coverage_`.\n\nBREAKING CHANGE: `oxc_coverage_instrument` has no `fallow`,\n`function-identity` or `wall-time` feature. It has no\n`InstrumentOptions::function_identity_overlay`, no\n`InstrumentOptions::wall_time`, no `WallTimeOptions` and no\n`WALL_TIME_VARIABLE`. `InstrumentError` has no `InvalidWallTimeSampleRate`\nvariant. Use `fallow_coverage_extensions::instrument` with\n`ExtensionOptions`, or implement `InstrumentExtension`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* chore(instrument): make oxc_syntax a development dependency\n\nOnly the `ast-api` integration tests of `oxc_coverage_instrument` use\n`oxc_syntax`. The unused dependency check of CI rejects it as a normal\ndependency.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(instrument): give an extension the global object through the api\n\nAn extension had to copy an initializer from the coverage setup to read the\nglobal object. That expression can start with `this`. At the top level of a\nCommonJS file, a copy of it gives `module.exports`.\n\n`SetupSite::global_object` builds the expression and documents the context in\nwhich it is correct. `SetupSite::program_declares_global_this` tells the\nextension that it cannot read the name `globalThis`. The transform kernel has\nthe code of both, and the setup uses the same code. The wall-time helpers do not\nread the statements of the setup.\n\nThe trait now says that an extension must not change `ctx.state`. The host\nrejects the empty binding suffix, which names the coverage function itself.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test: compare the semantic data of each wall-time node\n\nThe test compared totals and unresolved names only. A reference that resolves to\nthe wrong symbol can keep these values. The test now compares each scope,\nbinding and reference with a new semantic pass, for each kind of wrapper.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(scripts): check the lock version of a crate name with a hyphen\n\nThe pattern for the crate names of the suite accepted word characters only, so\n`version.py check` ignored a name such as `oxc_coverage_types-extra`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* ci: track the binary size of the Fallow extensions\n\nThe series measures the example of `fallow_coverage_extensions` without default\nfeatures. Its difference from the core example is the cost of the extensions.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: correct the migration and the extension descriptions\n\nVersion 0.22 had the extensions in each build and had no feature for them. The\nmigration table now says this, and it has the two builder methods and\n`instrument_program`. The other files state what the boundary check covers,\nwhich functions the wall-time sampling skips, and which ids a caller discards.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T07:10:51Z",
          "tree_id": "2770104425b2b1d04062616d6b5efeaff3b126c9",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/16de88ecb782f91b6f8739e89ec1bec6877e754d"
        },
        "date": 1798010151397,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111819056,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43235808,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48751624,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "858305b195e19464abe0a3e6b931784246006cd1",
          "message": "fix(napi): install the threaded WASI package on each host (#437)\n\n* fix(scripts): keep source directories in prepare-package-surface\n\nThe npm manifest lists the source directory `vitest-provider` in `files`.\nThe restore step ran `rm -f` on each entry, so it failed on the directory.\nThe step now skips directories, because the build does not write them.\nThe self-test fixture now contains the directory.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(napi): install the threaded WASI package on each host\n\n`napi pre-publish` wrote `cpu: [\"wasm32\"]` to the manifest of\n`@oxc-coverage-instrument/binding-wasm32-wasi`. npm then skipped the package\non ordinary hosts. The browser entry and the Node.js WASI fallback import\nthat package, so both failed.\n\n`napi.wasm.cpu: false` keeps the field out of the published manifest. The\npackage surface check rejects a WASI package that has a `cpu`, `os`, or\n`libc` field. The release workflow runs this check after `napi pre-publish`.\n\nCloses #407\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(scripts): report a build output that became a directory\n\nThe restore step now fails when a directory replaced a file of the snapshot.\nThe script then keeps the recovery snapshot. The README states the Node.js\nversions that the WASI packages require.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T10:58:14Z",
          "tree_id": "95dcbd464320a14461923bacbbe3c3956e96ee91",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/858305b195e19464abe0a3e6b931784246006cd1"
        },
        "date": 1798023741957,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111819056,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43235808,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48751624,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "63193889+stanlrt@users.noreply.github.com",
            "name": "Stanislas Laurent",
            "username": "stanlrt"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "d5a3ec556306a2044ed928c1c81c84a990fb0e12",
          "message": "fix(v8): do not give a logical operand the count of its optional chain (#410)\n\n* fix(v8): do not give a logical operand the count of its optional chain\n\nThe first operand of &&, || and ?? has no V8 range, and a range inside an\noperand, such as the one of ?., is not the range of the operand.\n\n* fix(v8): count the first logical operand only from its own runs\n\nA function that is the first operand gave its call count to the operand.\nWhen a pragma removed the first operand, the next operand got the count of\nthe expression. After a reset of the V8 counters, a statement that did not\nrun again gave 0 to an expression in the parameters of a function inside it.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T12:29:48+01:00",
          "tree_id": "ab29d55ff86ca0813bc58773d7c40abfcde65927",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/d5a3ec556306a2044ed928c1c81c84a990fb0e12"
        },
        "date": 1798025570843,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111819064,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43235816,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48751640,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "2067c80b7c1c780296aa040c8a7e669fdf63a87c",
          "message": "docs: align the claims in the docs with the code (#439)\n\nThe docs described more than the code does in some places, and described\nan earlier state in others. Each changed claim now agrees with the code:\n\n- The Vitest coverage provider writes some of the reports in Rust, not\n  most of them. Its fallback cases and its limits are complete.\n- The command and the npm binding call the instrumenter through\n  fallow_coverage_extensions.\n- oxc_coverage_transform is on crates.io, so the steps for a first\n  publish now apply to each new crate.\n- The runtime matrix names the platforms that have a native binding.\n- Each speedup names the Vitest version or the corpus that it is from.\n\nNo runtime code changes.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T12:45:00+01:00",
          "tree_id": "12681ceda607b845f805e9c81e6117589f864c9e",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/2067c80b7c1c780296aa040c8a7e669fdf63a87c"
        },
        "date": 1798026514894,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111819072,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43235824,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48751648,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c36ebd0d6536392c2e58781a649bb7f6ce910fec",
          "message": "fix(instrument): match istanbul hint owners and count nested logical assignments (#440)\n\n* fix(instrument): match istanbul hint owners and count nested logical assignments\n\n- Count the left arm of a logical assignment in each expression position.\n  Only an assignment at the start of a statement had this counter.\n- Apply an ignore hint before a variable declaration in an export or in a\n  loop head to each initializer.\n- Apply an ignore hint before a decorator to an exported class, and to the\n  decorators that the decorator pass moves.\n- Record a branch for an optional chain to a private field.\n- Do not count `declare global` as a statement.\n- Keep the branch ids of istanbul after a branch with a hint on each arm.\n- In the strict profile, give no effect to a hint that istanbul does not\n  read: before a JSX attribute or child, before a wrapped initializer or\n  superclass, before type parameters, and before a namespace.\n- In the strict profile, compare `ignoreClassMethods` with identifier keys.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(napi): read the coverage from the scope of the test program\n\nSimplify the condition for a statement pragma, as clippy asks.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(instrument): keep a hint on the arrow after its type parameters\n\nBabel starts an arrow such as `<T>(x: T) => x` at its parameters. The hint\nbefore the parameters applies to the arrow only, not to a statement that\nstarts at the same offset. A hint before the parentheses around such an\narrow also applies to the arrow.\n\nAn ignored class or member also ignores each decorator in it, because the\ndecorator pass moves the decorators out of the class. `ignoreClassMethods`\nreads a computed key through parentheses.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(instrument): do not ignore a case that starts with a created statement\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T12:54:08+01:00",
          "tree_id": "03d660273eec0cbea6e43f068fd6d245d1d7de27",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c36ebd0d6536392c2e58781a649bb7f6ce910fec"
        },
        "date": 1798027044171,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 111899624,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43384008,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48901272,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "29ac375bd603b496c1dc367b80ac6de42bdf0c22",
          "message": "fix: keep files apart by path in the remap and in each report (#438)\n\n* test: pin the path and key rules of the reports and the remap\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix: keep files apart by path in the remap and in each report\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(reports): pass the line breaks as a char slice\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix: keep the host and the share of a generated path in the remap\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T12:58:07+01:00",
          "tree_id": "253d98cd5ee607491de8ca18348919440e7564e3",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/29ac375bd603b496c1dc367b80ac6de42bdf0c22"
        },
        "date": 1798027334394,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112020808,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43469560,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 48987376,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "23039f69ff6a7a8c7fc35b5c551e21a3efbcdcdb",
          "message": "fix(instrument): keep source locations through the TypeScript strip pass (#441)\n\n* fix(instrument): keep source locations through the TypeScript strip pass\n\nThe strip pass replaces a type wrapper such as `x as T` by the expression in\nit. Istanbul records the wrapper as the location, and does not flatten a\nlogical chain in a wrapper. The pass before the strip now records the\nwrappers, and the counters use their locations.\n\nThe strip pass also lowers an enum and a namespace to a function call. The\ngenerated function and the generated `A || {}` are no longer in the coverage\nmap. An exported variable of a namespace has its statement again.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(instrument): handle enum operands, wrapped pragmas, and namespace exports\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T13:05:45+01:00",
          "tree_id": "b180cddc55c9e70e5170bab4b09112a7050b2563",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/23039f69ff6a7a8c7fc35b5c551e21a3efbcdcdb"
        },
        "date": 1798027783176,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112421944,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43642272,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49163080,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "ba6715b3c6e2fcd79f1c8f9ca3fdfe3545f80724",
          "message": "fix: preserve runtime semantics for core, report_logic, and wall-time inputs (#444)\n\n* test: reproduce runtime breakages in core and wall-time\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(transform): preserve runtime semantics for with calls, logical assignments, and report_logic\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(wall-time): harden helpers against shadowed globals, proxy traps, and if-arm functions\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix: address review findings for parenthesized targets, proxy traps, and clock capture\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test(instrument): update ast_api assertion for Object.keys in truthy helper\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-23T13:20:33+01:00",
          "tree_id": "4b44df8942d8523c364382dab54f4ec7e9f1f3fd",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/ba6715b3c6e2fcd79f1c8f9ca3fdfe3545f80724"
        },
        "date": 1798028663916,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112691984,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785576,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49432904,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "029d2b4634a3ee99f8530f5316f4ad2445bc44cf",
          "message": "fix(napi): complete the browser exports and correct the source maps (#442)\n\n- `browser.js` exports each name that `index.js` exports. An import of\n  `createReport`, `summarizeCoverage`, `mergeCoverageMaps` and others did\n  not link in a browser or Workers bundle, although `index.d.ts` declares\n  them.\n- `lastSourceMap()` returns `null` after a file with\n  `istanbul ignore file`. It returned the map of the file before it.\n- The Vitest V8 provider gives a JSON module an entry without statements,\n  as `@vitest/coverage-v8` does. It reported the positions of the\n  generated code as positions in the JSON file.\n- The Vitest providers remove the query of a module id before they resolve\n  the sources of its map. A source could get a path that is not a file, and\n  the report then left it out.\n- The Karma types and the README state that `embedInputSourceMap` has no\n  effect there.\n- The single-threaded WASI patch finds the `SharedArrayBuffer` guard again,\n  and it runs from a path with a space and on Windows.",
          "timestamp": "2026-12-23T12:26:16Z",
          "tree_id": "4f7529e80f98db6ffef9ee05c56a349c3a4584c8",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/029d2b4634a3ee99f8530f5316f4ad2445bc44cf"
        },
        "date": 1798028989017,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112691984,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785576,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49432904,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "3bdc80364c319cb1302e996d0e444f4cf2136ce3",
          "message": "docs(wall-time): describe sampled functions that return a promise (#445)\n\n* docs(wall-time): describe sampled functions that return a promise\n\nA sampled non-async function that returns a plain `Promise` measures until\nsettlement and returns the promise of a `then` call. The docs did not state\nwhich values obey this rule, when the helpers record the sample, or what a\ncaller can observe.\n\nThe README now lists the conditions, the end of `totalMs` for each result, and\nthe effects of the new promise. The rustdoc, the npm types, and the CLI and npm\nREADMEs agree with it.\n\n* docs(wall-time): correct the timing and the conditions of promise returns\n\nThe settlement callback records the sample, so an earlier reaction does not see\nit. The timer starts after the default parameters. The text now also covers a\n`return` in a `finally` block, a cleanup that throws, a check that throws, and\nthe Node.js versions that add own symbols or stop the process.",
          "timestamp": "2026-12-23T13:50:55Z",
          "tree_id": "289375bc468eb4b481a51bb70ffbd970cdfb9893",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/3bdc80364c319cb1302e996d0e444f4cf2136ce3"
        },
        "date": 1798034099136,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112691992,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785576,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49432912,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "2a0fec6e180fed65f54c9e220e3625f07d162726",
          "message": "fix(v8): count short branch arms and optional chains from their own ranges (#443)\n\n* fix(v8): count short branch arms and optional chains from their own ranges\n\nA range near an `if` body or a default value gave its count to that arm, although it belongs to other code: `if (a||b)c()` minified gave the `if` the count of `||b`. An `if` in a loop could also take the count of the loop body.\n\nA ternary arm with no range now gets the count of the smallest range around it. The parent count minus the other arm is wrong in a loop clause and when V8 joins the ranges of both arms.\n\nAn optional-chain link now counts both arms. V8 has one range for each link, and it removes that range when the link runs on every call.\n\n* fix(v8): match an else range that starts at the else block\n\nThe body span of an `else` starts at the end of the `if` body. A producer can start the range at the `else` block instead, more than the tolerance away. The arm location then finds the range.\n\n* fix(v8): find a joined ternary range that starts after a space\n\nV8 joins the ranges of both ternary arms when they touch and have the same count. In `x ? 123:45678`, that range starts at the `?`, inside the body span of the first arm. The arm now inherits from the range around its expression.\n\nA reversed class member span no longer overflows, and only the first arm of an optional chain takes the remainder.",
          "timestamp": "2026-12-23T14:55:23+01:00",
          "tree_id": "e3a031ee192388a28a999ffff6c0b6b9afe0f442",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/2a0fec6e180fed65f54c9e220e3625f07d162726"
        },
        "date": 1798034323812,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112692032,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785616,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49432952,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "1dc2d8be473ee69cfdddad7e03b4b7e51ff58756",
          "message": "fix(wall-time): keep the then behavior of a value that an async function returns (#452)\n\n* test(wall-time): reproduce the wrong value of a promise with an own then\n\n* fix(wall-time): use the own then of a promise that an async function returns\n\nA sampled `async` return used `await` on each value with a callable `then`. An\n`await` of a plain `Promise` ignores the own `then` of that promise, but a\n`return` calls it. The caller thus received another value on sampled calls.\n\nThe helper no longer awaits such a promise. The call measures until the return.\n\n* fix(wall-time): resolve a returned value as the return statement does\n\nAn `await` of a promise can ignore an own or inherited `then`, but a `return`\ncalls it. A sampled `async` return now waits for a new promise that resolves\nwith the value, so it reads `then` as the `return` does.\n\nA `then` getter ends the measurement at the return, because the `await` and the\n`return` can both read it.",
          "timestamp": "2026-12-23T14:06:48Z",
          "tree_id": "bc2a90479ea55e0a68d1e29d8b7487064000ffa5",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/1dc2d8be473ee69cfdddad7e03b4b7e51ff58756"
        },
        "date": 1798035049498,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112700504,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785616,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49436752,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "59027cb9afdf1a4005225eb02940d666e7374013",
          "message": "fix(wall-time): keep the name of a returned function with type syntax (#451)\n\n* fix(wall-time): keep the name of a returned function with type syntax\n\nThe wrapper moved an anonymous function with a type assertion to a variable. The variable gave its name to the function when a later step removed the type.\n\n* fix(wall-time): measure a returned class with a static then method\n\nSuch a class is a thenable. A class without a name stays in the return,\nbecause a variable gives its name to the class.",
          "timestamp": "2026-12-23T15:25:31+01:00",
          "tree_id": "9860c947c872cf52624ba3ed4f533083d8c31447",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/59027cb9afdf1a4005225eb02940d666e7374013"
        },
        "date": 1798036170506,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112703952,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785648,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49440552,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "fad3357a0fde81fc67aa2f31eb7b2ea5940ffb53",
          "message": "fix(cli): exit with 1 when a write to stdout fails (#448)\n\n* fix(cli): exit with 1 when a write to stdout fails\n\nA closed pipe made print! panic with exit code 101. A json-summary report has no last newline, so its write error was lost at the exit and the exit code was 0.\n\n* fix(cli): write the coverage map to stdout without a second copy\n\nThe test also checks that the reported error is a write error.",
          "timestamp": "2026-12-23T15:30:53+01:00",
          "tree_id": "25caed56eeb83385408bd441b0787f84a92fbfba",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/fad3357a0fde81fc67aa2f31eb7b2ea5940ffb53"
        },
        "date": 1798036984696,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112730792,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43785648,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49440552,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "c4bf67d115d45b1f7ed6c33cfb4e53ff69524602",
          "message": "fix(source-maps): accept a source map with unusable names (#457)\n\nA source map with `null` as `names`, or with a name index that is out of range,\nwas rejected. The file then stayed without its original positions.\n\nCoverage does not read the names, and `@jridgewell/trace-mapping` accepts these\nmaps. The remap now accepts them too.",
          "timestamp": "2026-12-23T15:32:10Z",
          "tree_id": "77e348fd896457a85b0ea21c603ec382b843d71b",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/c4bf67d115d45b1f7ed6c33cfb4e53ff69524602"
        },
        "date": 1798040381766,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112771704,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43827712,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49463896,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "485b22ff8fe88eccca90ab4cbfa31bfcac0422ae",
          "message": "fix(v8): read a source map URL that comment lines follow (#456)\n\n* fix(v8): read a source map URL that comment lines follow\n\nThe conversion read the source map URL only from the last line. A `sourceURL` or\n`debugId` comment after it hid the URL, and the file stayed without its original\npositions.\n\nBlank lines and `//` comment lines can now follow the URL. A quote character or\n`*/` on one of these lines rejects it, because the text can then be inside a\nstring, a template literal, or a block comment.\n\n* perf(v8): scan the line of a source map URL one time\n\nThe search for a character that can end the text around the URL read the line\ntwo times. A source that ends with an external URL now costs about as much as\nbefore the change.\n\n* perf(v8): find the source map URL line by bytes\n\nThe search for the start of the last line decoded each character. A byte search\ngives the same result with fewer instructions.",
          "timestamp": "2026-12-23T16:12:05Z",
          "tree_id": "52ff5ea64deec826633a65239b2e7153ad29ffdc",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/485b22ff8fe88eccca90ab4cbfa31bfcac0422ae"
        },
        "date": 1798043187666,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112771704,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43827712,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49463896,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "a5b1b5d47cc2fad78e5d8c220aa821eaaddea305",
          "message": "docs(reports): state which symlinks and paths the html reporter rejects (#468)\n\n`html::write` follows a symlink in `output_dir`. It rejects a symlink only in a\ndirectory below `output_dir`. Absolute coverage paths are valid.",
          "timestamp": "2026-12-23T16:34:22Z",
          "tree_id": "f3b78f41685d04e8f7c18930de6f67b97d4657cc",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/a5b1b5d47cc2fad78e5d8c220aa821eaaddea305"
        },
        "date": 1798043891651,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 112673568,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 43827712,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 49463896,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "7896d86c209ad4c1720575daa43665f35117463f",
          "message": "docs(instrument): correct the function name in a logical assignment (#471)\n\nThe README said that an anonymous function in `a ??= () => 1` has an empty\nruntime name in the default profile. The function keeps the name `a`.",
          "timestamp": "2026-12-23T16:51:51Z",
          "tree_id": "6d9d20d4ac84d3bbff10f275f210a4475d47faac",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/7896d86c209ad4c1720575daa43665f35117463f"
        },
        "date": 1798044974509,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 114360504,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45089704,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50662144,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "0f8be01d2b2a6bd185784e422bedfb5446e17dac",
          "message": "fix(transform): count a statement in an if arm that has no branch counter (#459)\n\n* fix(transform): count a statement in an if arm that has no branch counter\n\nWith `composeInputSourceMap`, the instrumenter drops the branch counter of an\n`if` arm that has no original location. That counter also puts the arm in a\nblock. A statement in the arm, such as `run()` in `if (ready) run();`, can\nstill have an original location. The coverage map then had the statement, but\nthe code had no counter, so the report showed a statement that never ran.\n\nThe transform now wraps such an arm on exit, as it does for a loop body.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(transform): keep the counter of a statement out of its body\n\nA host can give the body of an `if` or a loop the start of the statement that\nholds it. The body then took the pending counter of that statement. The\ncounter now stays before the statement.\n\nThe tests also check the hits of each arm and the scoping of an arm that moves\ninto a block after the traversal.\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-23T17:56:23+01:00",
          "tree_id": "93abc9fdfd7554b0cf08d2d2eba37ae5ff460be7",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/0f8be01d2b2a6bd185784e422bedfb5446e17dac"
        },
        "date": 1798045236798,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 114359736,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45089360,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50661360,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "764994c5ada0328ef44f94b98d11bf748f78fb51",
          "message": "fix(napi): give the built-in babel matcher the rules of test-exclude (#473)\n\n* fix(napi): give the built-in babel matcher the rules of test-exclude\n\nWithout `test-exclude`, the babel plugin selects the files with\n`path.matchesGlob()`. That function does not match a name that starts with a\ndot, so the plugin instrumented each package in `node_modules/.pnpm`. It also\nignored a negated `include` pattern, and it applied the `exclude` patterns in\norder.\n\nThe built-in matcher now makes the same patterns as `test-exclude` and matches\nnames that start with a dot.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(napi): match dots in classes in the Babel fallback matcher\n\nA class such as `[+-.]` matched a digit in place of the dot, and `include:\nfalse` threw. The fallback now gives the decision of `test-exclude` for both.\nThe test shows which process loads `test-exclude`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T18:13:07+01:00",
          "tree_id": "711367109c3cbd641d6db2d4ab5d305b6edc4a01",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/764994c5ada0328ef44f94b98d11bf748f78fb51"
        },
        "date": 1798046242852,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 114359736,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45089360,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50661360,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "f3f1b4dbda3f4279d5fba0ccbb6f7c3e5164f016",
          "message": "fix(napi): resolve a relative rootDir on WebAssembly (#474)\n\n* fix(napi): resolve a relative rootDir on WebAssembly\n\nThe working directory in a WebAssembly module is `/`. Thus `createReport`\nkept absolute paths for `rootDir: '.'`, and `src` matched `/src`. Take the\nworking directory of the host first, as the native binding does.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(napi): keep the working directory of the module between reports\n\nA report changed the working directory of the WebAssembly module for the\nsubsequent calls. The change now ends with the report. An error of\n`process.cwd()` is an explicit result of `createReport()`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(napi): ask the host for its directory only when a report needs it\n\nA host with a `process` value that is not an object, or with a `cwd` that is\nnot a function, keeps the directory `/`. The text and summary formats do not\nuse `rootDir`, so they do not call `process.cwd()`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T18:27:54+01:00",
          "tree_id": "840b7b39b930ae7ef81d495a2864da9ef22ad0be",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/f3f1b4dbda3f4279d5fba0ccbb6f7c3e5164f016"
        },
        "date": 1798047080055,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 114359736,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45089360,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50661360,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "6489d8aa96b65b1a84f6126b695e8a26765fe5f3",
          "message": "fix(transform): limit an ignored range in a case to its statements (#480)\n\nAn `ignore start` comment after `case x:` ignored the full `case` when\nthe first statement of the `case` was in the range. Statements after\n`ignore stop` were not counted. The V8 provider had the same defect for\na `case` that starts with an import binding of Vite, such as\n`let type = __vite_ssr_import_0__.Types.TEXT`.\n\nThe range now ignores only the statements in it. The `case` stays a\nbranch arm, because it starts before the range. An `ignore next` comment\nafter `case x:` still ignores the full `case`.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T17:43:01Z",
          "tree_id": "9a2373cfacd41e5b5984a3cfea446e6d84bd9bb0",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/6489d8aa96b65b1a84f6126b695e8a26765fe5f3"
        },
        "date": 1798048152841,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 114354648,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45094256,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50668392,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "4f196a1b28dbf8e1b7a7e67f661b5e4327972230",
          "message": "fix(reports): write functions and branches in the numeric order of their ids (#483)\n\nThe coverage map has string keys, so the id `10` came before the id `2`.\nThe LCOV and Cobertura reporters wrote the functions and branches of a file\nin that order. istanbul-reports writes them in numeric order. A file with\nmore than ten functions or branches had its records in a different order.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T17:53:56Z",
          "tree_id": "310af4f3173617b03a034363b29eb618bc041225",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/4f196a1b28dbf8e1b7a7e67f661b5e4327972230"
        },
        "date": 1798048637815,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115167488,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45094256,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50668392,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "44f0216b583287862a7b3f9b6ed87a4e8ca2dabc",
          "message": "fix(napi): give each function of a file its own name in the providers (#482)\n\n* fix(napi): give each function of a file its own name in the providers\n\nThe providers for Vitest did not rename functions with the same name in\none file. An LCOV report finds the count of a function by its name, so\n`lcov.info` had two records with one name and different counts.\n\n`@vitest/istanbul-lib-coverage` renames the second function to `name_2`\nwhen it merges the coverage of two workers. `ast-v8-to-istanbul` always\ndoes it. The collector adds counters without that merge, so it now does\nthe rename itself.\n\n`oxc_coverage_types` exports `rename_conflicting_functions` for this.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* fix(napi): rename the functions of each V8 script before the merge\n\n`ast-v8-to-istanbul` gives the functions of one script unique names, and the\nmerge of two scripts does it again. The V8 provider renamed only after the\nmerge, so the suffixes were different.\n\nIn Istanbul mode, an ignored function no longer takes a name. The rename ran\nbefore the collector removed the ignored functions.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T17:58:19Z",
          "tree_id": "587ea4dcb95e6692a9ad0a2f1b22879b24bcb7a9",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/44f0216b583287862a7b3f9b6ed87a4e8ca2dabc"
        },
        "date": 1798048900549,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115167496,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45094256,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50668392,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "4dbbfa45d34db6699bab72b45d3357fa09f71790",
          "message": "fix(napi): use the source map of a build output that a child process runs (#485)\n\nWith `autoAttachSubprocess`, a test can start a build output such as\n`dist/cli.mjs`. Vite does not transform that file, so it has no source map for\nit. `@vitest/coverage-v8` reads the map that the `sourceMappingURL` comment of\nthe file names. The V8 provider did not, and it reported the build output in\nplace of the original files.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T18:09:50Z",
          "tree_id": "e4a11c0facb3fd85d4fdd45408ac4298d111291f",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/4dbbfa45d34db6699bab72b45d3357fa09f71790"
        },
        "date": 1798049643746,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115167496,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45094256,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 50668392,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "5f77206e50f9191caedcaa10a9de6cb450d18bf9",
          "message": "fix(napi): keep a range to the end of a line open until the merge (#486)\n\nVite can transform one file two times, for example for the server and for the\nclient. The Vitest providers merge the two results, and an entry that only\none side has gets the hits of the entry around it. In the Vitest libraries, a\nrange without a next token on its line ends at `Infinity`, and an empty range\nwithout a next token ends at `null`. No other range of that line is inside\nsuch a range. The providers of this package had already replaced both ends\nwith a real column. An entry that no test ran then got the hits of a\ndifferent entry.\n\nBoth ends now stay unresolved until the merge is complete.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T18:20:08Z",
          "tree_id": "8c7bf4f39fcdc6bd8b89c937a24f35ad5198bbca",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/5f77206e50f9191caedcaa10a9de6cb450d18bf9"
        },
        "date": 1798050237586,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115481256,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45307336,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 51066552,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "450b6eef3e6db78a0d44b990c61768af1dd48872",
          "message": "fix(napi): give an if the paths that the position of its body permits (#487)\n\n`@vitest/coverage-v8` gives an `if` without an `else` two paths when the body\nof the `if` has a position in the original source. The V8 provider of this\npackage examined only the end of the body. A compiler can write a closing\nbrace without a mapping, for example the Vue compiler. The report then had one\npath less, and the branch total was too low. An `ignore start` comment inside\nthe body had the same effect. With an explicit `else`, the provider kept two\npaths when the body had no position. `@vitest/coverage-v8` keeps one.\n\nThe provider now examines the full location of the body before the remap. The\nnew option `V8ToIstanbulOptions::if_body_location` gives that location, and\n`PositionRemapper::mapped_start` gives its original file and line.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T18:29:32Z",
          "tree_id": "c3977457da1072183c04a9b8a458225e990dbd66",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/450b6eef3e6db78a0d44b990c61768af1dd48872"
        },
        "date": 1798050798515,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115481208,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45307328,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 51066544,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "365be9c19e2857a8d7cae87e9d93042cb2adb273",
          "message": "fix(transform): let the last ignore comment before parentheses win (#489)\n\nIstanbul reads only the last hint of the comments that Babel attaches to\na node. Babel has no node for parentheses, so a comment before `(` and a\ncomment after it attach to the same expression.\n\nThe transform ignored the expression when one of the parentheses had an\n`ignore next` comment. In the source below, Istanbul reports the\nconditional, but the transform dropped it:\n\n    x = /* istanbul ignore next */ (/* istanbul ignore else */ (a ? b : c));\n\nThe transform now reads the comment nearest to the expression.\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T20:51:31+01:00",
          "tree_id": "206139eb38e46e2ef27d37d045ab85bdd005b4d3",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/365be9c19e2857a8d7cae87e9d93042cb2adb273"
        },
        "date": 1798055715763,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115532672,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45318936,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 51078224,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "78af5cf78bd9587b70114ef04c67f4ffcf42cfa5",
          "message": "fix(transform): read an ignore comment with the whitespace of JavaScript (#490)\n\nIstanbul reads an ignore comment with `\\s`, and Babel skips the\nwhitespace of JavaScript between the comment and the next token. The\ntransform used the whitespace of Rust. That set does not have the byte\norder mark U+FEFF, and it has U+0085, which JavaScript does not have.\n\nA build that joins files can put a byte order mark after a comment. The\ncomment then had no effect:\n\n    /* istanbul ignore next */<U+FEFF>function f() {}\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T20:55:29+01:00",
          "tree_id": "cd7065613669363c253e8c60a645971f956b3235",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/78af5cf78bd9587b70114ef04c67f4ffcf42cfa5"
        },
        "date": 1798055952760,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115532440,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45314096,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 51062432,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "63193889+stanlrt@users.noreply.github.com",
            "name": "Stanislas Laurent",
            "username": "stanlrt"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "22bc620214585169798be7188bd0fc2ca8a84d47",
          "message": "feat(reports): add an Istanbul dialect to the LCOV reporter (#403)\n\n`lcov::write_dialect` with `LcovDialect::Istanbul` writes what `lcovonly` of\nistanbul-reports writes, in the file order of the `pkg` summarizer. The\ndocumentation of `LcovDialect::Istanbul` lists each intentional difference.\nThe output of `lcov::write` does not change.\n\n`scripts/generate-lcov-fixtures.mjs` generates the fixtures with\nistanbul-reports 3.2.0.\n\nCo-authored-by: stanlrt <63193889+stanlrt@users.noreply.github.com>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-23T22:05:14+01:00",
          "tree_id": "de6d68a1454dfdddc4849a0874109721da947557",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/22bc620214585169798be7188bd0fc2ca8a84d47"
        },
        "date": 1798060100912,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 115532472,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 45314096,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 51062432,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "3b75b34f38b80c49c47607284b7aa77c4b18cfbb",
          "message": "feat(deps)!: upgrade Oxc to 0.164 and make the kernel structs non-exhaustive (#491)\n\nOxc goes from 0.158 to 0.164, and the MSRV goes from Rust 1.97 to 1.98.\nOxc types are part of the API of `oxc_coverage_transform` and of the\n`ast-api` feature, so a host must use Oxc 0.164 with this version.\n\n`global_object_expression` and `SetupSite::global_object` take an\n`AstBuilder` in place of an `Allocator`, because each generated node needs\nan id that is unique in the program.\n\nThe option, input and record structs of `oxc_coverage_transform` are\n`#[non_exhaustive]`. A host uses the constructors and the `with_*` methods,\nand ends a struct pattern with `..`.\n\nThe coverage maps do not change, except for the function location of an\n`accessor` field that the legacy decorator mode lowers. The legacy\ndecorator output now agrees with `tsc` for the order of static members, for\nthe computed key of a `declare` field, and for enum metadata.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-23T22:19:26+01:00",
          "tree_id": "555bdb150ba212fce4e18b8b174172868c2ee935",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/3b75b34f38b80c49c47607284b7aa77c4b18cfbb"
        },
        "date": 1798061044994,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 134587672,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 54160488,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 60831416,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "80676bfcdab5e7c927c43614ad3d814ef637532d",
          "message": "chore: release v0.24.0 (#492)\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>",
          "timestamp": "2026-12-23T22:45:56+01:00",
          "tree_id": "7552feae069d66cf78ffebe27ce6e541aa431ca4",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/80676bfcdab5e7c927c43614ad3d814ef637532d"
        },
        "date": 1798062609357,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 134659192,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 54169216,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, Fallow extensions, no TypeScript pass)",
            "value": 60833056,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "ddcd1ed6f1bac23c226e823313ccaa50ce905072",
          "message": "refactor!: remove wall-time sampling and the function identity overlay (#493)\n\n* refactor!: remove the extension options from the CLI, the npm binding and the HTML report\n\nWall-time sampling and the function identity overlay are not part of\nIstanbul coverage. `@fallow-cli/instrument` has wall-time sampling.\n\nThe command no longer has `--wall-time`, `--wall-time-sample-rate` and\n`--wall-time-file`. The binding no longer has the options `wallTime` and\n`functionIdentityOverlay` and their types. The HTML reporter no longer has\n`WallTimeStore` and `HtmlOptions::with_wall_time`.\n\nBREAKING CHANGE: the options, flags and types above are removed. The README\nof each package has a migration table.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* refactor!: remove the extensions crate and the function identity overlay\n\n`FileCoverage` no longer has `x_fallow_function_map`, so the remap and the\nmerge no longer keep it aligned with `fnMap`. A reader drops the key, as each\nkey that it does not know.\n\nThe extension API keeps its general methods. `coverage_map` and\n`CoverageMapFacts` are removed, because only the overlay used them. A new\ntest proves that an extension can wrap each function body.\n\nNo crate of the workspace enables `ast-api` now. The workspace profiles and\nthe CI jobs name the feature, so they still test the extension API.\n\nBREAKING CHANGE: `FileCoverage::x_fallow_function_map`, `FunctionIdentity`,\n`InstrumentExtension::coverage_map`, `CoverageMapFacts` and the crate\n`fallow_coverage_extensions` are removed.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: describe one product with an experimental extension API\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* perf(source-maps): build no function index for a chunk without functions\n\nThe new test merges a chunk with functions and a chunk without them, in\nboth file orders. The functions and their hits survive.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* test: guard the setup hash, moved source positions and the nyc config rule\n\n- The hash of the setup site equals the hash of the runtime coverage object.\n- A statement that an extension moves keeps its original position.\n- An unknown option of the Babel plugin turns `NYC_CONFIG` off, as in\n  `babel-plugin-istanbul`.\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n* docs: correct the migration text and the contributor commands\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\n\n---------\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Opus 5.6 <noreply@anthropic.com>",
          "timestamp": "2026-12-23T23:37:41Z",
          "tree_id": "44241e50647ce6ce029f70a24acb5c9524f2683b",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/ddcd1ed6f1bac23c226e823313ccaa50ce905072"
        },
        "date": 1798069238100,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 125217192,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 53490432,
            "unit": "bytes"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "bart@waardenburg.dev",
            "name": "Bart Waardenburg",
            "username": "BartWaardenburg"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "aeee7e77b3eeabb0440be3b156fb815afe50b792",
          "message": "chore: release v0.25.0 (#494)\n\nSigned-off-by: Bart Waardenburg <bart@waardenburg.dev>\nCo-authored-by: Claude Fable 5.2 <noreply@anthropic.com>",
          "timestamp": "2026-12-24T11:17:29+01:00",
          "tree_id": "a64b1e49dc2d5ed6b59769962e3fd3e9953cec93",
          "url": "https://github.com/fallow-rs/oxc-coverage/commit/aeee7e77b3eeabb0440be3b156fb815afe50b792"
        },
        "date": 1798107646384,
        "tool": "customSmallerIsBetter",
        "benches": [
          {
            "name": "Binary Size (oxc-coverage-instrument CLI)",
            "value": 125155592,
            "unit": "bytes"
          },
          {
            "name": "Binary Size (instrumenter example, core coverage, no TypeScript pass)",
            "value": 53485976,
            "unit": "bytes"
          }
        ]
      }
    ]
  }
}