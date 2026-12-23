#!/usr/bin/env node
// Proves the boundary between core coverage and the parts around it, the
// TypeScript strip pass and the Fallow extensions, and the dependency set of
// the transform kernel. Also proves that the CLI has the syntax highlighter and
// that the npm binding does not.
//
// Three checks run. The manifest check compares the dependencies of the
// transform kernel with an exact list. The dependency check reads `cargo tree`
// for each feature set and fails when a build reaches a crate that belongs to
// the other side. It follows normal and build dependencies, because a build
// script also compiles its dependencies. The binary check builds the examples
// of the instrumenter and of the extensions, and searches each executable for
// the text of each part. Each build with a part is a control: it must contain
// the text of the part, so a search that finds nothing in another build is a
// real result.

import { execFileSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');

/** The Fallow extensions, and the crates that only they may reach. */
const FALLOW_CRATES = ['fallow_coverage_extensions', 'sha2', 'digest'];
/** The crate that only the `typescript` feature, a default feature, may reach. */
const TYPESCRIPT_CRATES = ['oxc_transformer'];
/** Crates that only the `highlight` feature of the reporters may reach. */
const HIGHLIGHT_CRATES = ['syntect', 'two-face'];
/** Crates that only the `html` and `highlight` features of the reporters may reach. */
const HTML_CRATES = ['rayon', 'cap-std', 'cap-fs-ext', ...HIGHLIGHT_CRATES];
/**
 * The source-map remap and the URL parser below it. In the reporter crate,
 * only the `html` feature may reach them.
 */
const SOURCE_MAP_CRATES = ['oxc_coverage_source_maps', 'url'];
/** The reporter crate. The instrumenter must not reach it. */
const REPORTER_CRATES = ['oxc_coverage_reports'];
/** The npm binding and its Node.js interface. The CLI must not reach them. */
const BINDING_CRATES = ['oxc_coverage_instrument_napi', 'napi'];
/** The instrumenter and its parser. The reporters must not reach them. */
const INSTRUMENTER_CRATES = [
  'oxc_coverage_instrument',
  'oxc_coverage_transform',
  'oxc_parser',
  'oxc_codegen',
];
/** The dependencies in the manifest of the transform kernel, and no other. */
export const KERNEL_DEPENDENCIES = [
  'oxc_allocator',
  'oxc_ast',
  'oxc_ast_visit',
  'oxc_semantic',
  'oxc_span',
  'oxc_syntax',
  'oxc_traverse',
];
/** Crates for the work that a host of the kernel does. */
const KERNEL_HOST_CRATES = [
  'oxc_parser',
  'oxc_codegen',
  'oxc_transformer',
  'oxc_sourcemap',
  'serde_json',
  'srcmap-remapping',
  'srcmap-sourcemap',
  'oxc_coverage_instrument',
  'oxc_coverage_source_maps',
  'oxc_coverage_types',
  'oxc_coverage_v8',
];

export const DEPENDENCY_RULES = [
  {
    // `serde` is not in this list, because `oxc_index` depends on it. The
    // manifest check rejects a direct dependency on `serde`.
    name: 'transform kernel',
    cargoArgs: ['-p', 'oxc_coverage_transform'],
    required: ['oxc_traverse'],
    forbidden: [...KERNEL_HOST_CRATES, ...FALLOW_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'core instrumenter',
    cargoArgs: ['-p', 'oxc_coverage_instrument', '--no-default-features'],
    required: ['oxc_parser'],
    forbidden: [...TYPESCRIPT_CRATES, ...FALLOW_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'core instrumenter with the AST API',
    cargoArgs: ['-p', 'oxc_coverage_instrument', '--no-default-features', '--features', 'ast-api'],
    required: ['oxc_parser'],
    forbidden: [...TYPESCRIPT_CRATES, ...FALLOW_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'default instrumenter',
    cargoArgs: ['-p', 'oxc_coverage_instrument'],
    required: ['oxc_transformer'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'default instrumenter with the AST API',
    cargoArgs: ['-p', 'oxc_coverage_instrument', '--features', 'ast-api'],
    required: ['oxc_transformer'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'Fallow extensions',
    cargoArgs: ['-p', 'fallow_coverage_extensions', '--no-default-features'],
    required: ['oxc_coverage_instrument', 'sha2'],
    forbidden: [...TYPESCRIPT_CRATES, ...HTML_CRATES, ...REPORTER_CRATES],
  },
  {
    name: 'data model',
    cargoArgs: ['-p', 'oxc_coverage_types'],
    required: ['serde'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'source-map remap',
    cargoArgs: ['-p', 'oxc_coverage_source_maps'],
    required: ['srcmap-remapping'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'V8 conversion',
    cargoArgs: ['-p', 'oxc_coverage_v8'],
    required: ['oxc_coverage_types'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'reporters without html',
    cargoArgs: ['-p', 'oxc_coverage_reports'],
    required: ['oxc_coverage_types'],
    forbidden: [...FALLOW_CRATES, ...HTML_CRATES, ...SOURCE_MAP_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'reporters with html',
    cargoArgs: ['-p', 'oxc_coverage_reports', '--features', 'html'],
    required: ['cap-std', 'oxc_coverage_source_maps'],
    forbidden: [...FALLOW_CRATES, ...HIGHLIGHT_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'reporters with html and highlight',
    cargoArgs: ['-p', 'oxc_coverage_reports', '--features', 'highlight'],
    required: ['cap-std', ...HIGHLIGHT_CRATES],
    forbidden: [...FALLOW_CRATES, ...INSTRUMENTER_CRATES],
  },
  {
    name: 'npm binding',
    cargoArgs: ['-p', 'oxc_coverage_instrument_napi'],
    required: ['cap-std', ...REPORTER_CRATES],
    forbidden: HIGHLIGHT_CRATES,
  },
  {
    // The CLI uses the extensions crate for `--wall-time`.
    name: 'CLI',
    cargoArgs: ['-p', 'oxc_coverage_instrument_cli'],
    required: ['cap-std', ...HIGHLIGHT_CRATES, 'fallow_coverage_extensions'],
    forbidden: BINDING_CRATES,
  },
];

/** Text that only the code of one part writes into an executable. */
const WALL_TIME_TEXT = '__fallow_wall_time__';
const FUNCTION_IDENTITY_TEXT = 'fallow:fn:';
/** The module that a lowered decorator imports its helpers from. */
const TYPESCRIPT_TEXT = '@oxc-project/runtime';

// Each build is one example of one crate, with only the listed features and
// without the default ones. The core build is first. Each other build must be
// larger than it.
export const BINARY_RULES = [
  {
    name: 'core example',
    crate: 'oxc_coverage_instrument',
    example: 'instrument',
    features: [],
    required: [],
    forbidden: [WALL_TIME_TEXT, FUNCTION_IDENTITY_TEXT, TYPESCRIPT_TEXT],
  },
  {
    name: 'example with typescript only',
    crate: 'oxc_coverage_instrument',
    example: 'instrument',
    features: ['typescript'],
    required: [TYPESCRIPT_TEXT],
    forbidden: [WALL_TIME_TEXT, FUNCTION_IDENTITY_TEXT],
  },
  {
    name: 'example of the Fallow extensions',
    crate: 'fallow_coverage_extensions',
    example: 'extensions',
    features: [],
    required: [WALL_TIME_TEXT, FUNCTION_IDENTITY_TEXT],
    forbidden: [TYPESCRIPT_TEXT],
  },
];

/**
 * Compare the items that a build contains with one rule.
 *
 * @param {{ name: string, required: string[], forbidden: string[] }} rule
 * @param {(item: string) => boolean} has
 * @returns {string[]} one message for each violation
 */
export function violations(rule, has) {
  const messages = [];
  for (const item of rule.required) {
    if (!has(item)) {
      messages.push(`${rule.name}: expected '${item}', which is absent`);
    }
  }
  for (const item of rule.forbidden) {
    if (has(item)) {
      messages.push(`${rule.name}: found '${item}', which must be absent`);
    }
  }
  return messages;
}

/**
 * Read the crate names from `cargo tree --prefix none --format {p}` output.
 *
 * @param {string} output
 * @returns {Set<string>}
 */
export function parseCrateNames(output) {
  const names = new Set();
  for (const line of output.split('\n')) {
    const name = line.trim().split(' ')[0];
    if (name) {
      names.add(name);
    }
  }
  return names;
}

/**
 * Read the dependencies in the manifest of one crate from `cargo metadata`
 * output. The result contains optional, target-specific and build
 * dependencies. It does not contain development dependencies.
 *
 * @param {string} output
 * @param {string} crate
 * @returns {Set<string>}
 */
export function parseManifestDependencies(output, crate) {
  const found = JSON.parse(output).packages.find((candidate) => candidate.name === crate);
  if (!found) {
    throw new Error(`cargo metadata has no package '${crate}'`);
  }
  return new Set(found.dependencies.filter(({ kind }) => kind !== 'dev').map(({ name }) => name));
}

/**
 * Compare the dependencies of the transform kernel with the exact list.
 *
 * @param {Set<string>} names
 * @returns {string[]} one message for each violation
 */
export function kernelManifestViolations(names) {
  const rule = {
    name: 'transform kernel manifest',
    required: KERNEL_DEPENDENCIES,
    forbidden: [...names].filter((name) => !KERNEL_DEPENDENCIES.includes(name)),
  };
  return violations(rule, (name) => names.has(name));
}

function cargo(args) {
  return execFileSync('cargo', args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'inherit'],
  });
}

function dependencyViolations(rule) {
  const output = cargo([
    'tree',
    '--locked',
    '--edges',
    'normal,build',
    '--target',
    'all',
    '--prefix',
    'none',
    '--format',
    '{p}',
    ...rule.cargoArgs,
  ]);
  const names = parseCrateNames(output);
  console.log(`[feature-boundaries] ${rule.name}: ${names.size} crates`);
  return violations(rule, (name) => names.has(name));
}

function manifestViolations() {
  const output = cargo(['metadata', '--locked', '--no-deps', '--format-version', '1']);
  const names = parseManifestDependencies(output, 'oxc_coverage_transform');
  console.log(`[feature-boundaries] transform kernel manifest: ${names.size} dependencies`);
  return kernelManifestViolations(names);
}

function buildExample({ crate, example, features }) {
  const args = [
    'build',
    '--locked',
    '-p',
    crate,
    '--example',
    example,
    '--no-default-features',
    '--message-format',
    'json',
  ];
  if (features.length > 0) {
    args.push('--features', features.join(','));
  }
  let executable;
  for (const line of cargo(args).split('\n')) {
    if (!line.startsWith('{')) {
      continue;
    }
    const message = JSON.parse(line);
    if (message.reason === 'compiler-artifact' && message.target?.name === example && message.executable) {
      executable = message.executable;
    }
  }
  if (!executable) {
    throw new Error(`cargo did not report the executable of the '${example}' example of ${crate}`);
  }
  return executable;
}

function binaryResult(rule) {
  // Two builds write the same path, so read the file before the next build.
  const executable = buildExample(rule);
  const bytes = readFileSync(executable);
  const size = statSync(executable).size;
  console.log(`[feature-boundaries] ${rule.name}: ${size} bytes`);
  return { size, messages: violations(rule, (text) => bytes.includes(text)) };
}

function main() {
  const messages = [...manifestViolations(), ...DEPENDENCY_RULES.flatMap(dependencyViolations)];

  const [core, ...extended] = BINARY_RULES.map((rule) => ({ rule, ...binaryResult(rule) }));
  messages.push(...core.messages);
  for (const build of extended) {
    messages.push(...build.messages);
    if (core.size >= build.size) {
      messages.push(
        `core example (${core.size} bytes) is not smaller than the ${build.rule.name} (${build.size} bytes)`,
      );
    }
  }

  if (messages.length > 0) {
    for (const message of messages) {
      console.error(`::error::${message}`);
    }
    process.exit(1);
  }
  console.log('[feature-boundaries] OK: no build reaches a crate or code of the other side');
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
