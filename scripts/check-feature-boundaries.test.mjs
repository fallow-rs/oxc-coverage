#!/usr/bin/env node
// Unit tests for the rule evaluation in `check-feature-boundaries.mjs`. Each
// case gives the evaluation a build that breaks one rule and expects a
// violation, so a rule that cannot fail does not pass unseen.

import assert from 'node:assert/strict';

import {
  BINARY_RULES,
  DEPENDENCY_RULES,
  KERNEL_DEPENDENCIES,
  kernelManifestViolations,
  parseCrateNames,
  parseManifestDependencies,
  violations,
} from './check-feature-boundaries.mjs';

const rule = (name) => {
  const found = DEPENDENCY_RULES.find((candidate) => candidate.name === name);
  assert.ok(found, `rule '${name}' exists`);
  return found;
};

const hasAny = (names) => (name) => names.includes(name);

// `cargo tree` prints a version, and a path for workspace members.
assert.deepEqual(
  [...parseCrateNames('oxc_coverage_types v0.4.2 (/repo/crates/oxc_coverage_types)\nserde v1.0.0\n\nserde v1.0.0 (*)\n')],
  ['oxc_coverage_types', 'serde'],
);

// The kernel must not reach the crates of its host. `serde` comes with an Oxc
// crate, so only the manifest check rejects it.
assert.deepEqual(violations(rule('transform kernel'), hasAny(['oxc_traverse', 'serde'])), []);
assert.deepEqual(violations(rule('transform kernel'), hasAny(['oxc_traverse', 'oxc_parser'])), [
  "transform kernel: found 'oxc_parser', which must be absent",
]);

// The manifest of the kernel lists the exact set. An eighth crate of any kind
// that a consumer builds is a violation, and so is a missing crate.
const manifest = (dependencies) =>
  JSON.stringify({ packages: [{ name: 'oxc_coverage_transform', dependencies }] });
const kernelMessages = (dependencies) =>
  kernelManifestViolations(parseManifestDependencies(manifest(dependencies), 'oxc_coverage_transform'));
const kernelDependencies = KERNEL_DEPENDENCIES.map((name) => ({ name, kind: null }));
assert.equal(KERNEL_DEPENDENCIES.length, 7);
assert.deepEqual(kernelMessages(kernelDependencies), []);
assert.deepEqual(kernelMessages([...kernelDependencies, { name: 'oxc_parser', kind: 'dev' }]), []);
for (const extra of [
  { name: 'anyhow', kind: null },
  { name: 'anyhow', kind: null, optional: true },
  { name: 'anyhow', kind: 'build' },
]) {
  assert.deepEqual(kernelMessages([...kernelDependencies, extra]), [
    "transform kernel manifest: found 'anyhow', which must be absent",
  ]);
}
assert.deepEqual(kernelMessages(kernelDependencies.slice(1)), [
  "transform kernel manifest: expected 'oxc_allocator', which is absent",
]);
assert.throws(() => parseManifestDependencies(manifest([]), 'oxc_coverage_absent'), /no package/);

// A build that satisfies its rule gives no message.
assert.deepEqual(violations(rule('core instrumenter'), hasAny(['oxc_parser', 'serde_json'])), []);

// The core instrumenter must not reach `sha2` or the reporter crate.
assert.deepEqual(violations(rule('core instrumenter'), hasAny(['oxc_parser', 'sha2'])), [
  "core instrumenter: found 'sha2', which must be absent",
]);
assert.deepEqual(violations(rule('core instrumenter'), hasAny(['oxc_parser', 'oxc_coverage_reports'])), [
  "core instrumenter: found 'oxc_coverage_reports', which must be absent",
]);

// The Fallow build must reach `sha2`. Without it the rule set tests nothing.
assert.deepEqual(violations(rule('instrumenter with the Fallow extensions'), hasAny(['oxc_parser'])), [
  "instrumenter with the Fallow extensions: expected 'sha2', which is absent",
]);

// A Fallow consumer must not get a reporter or the html dependencies.
assert.deepEqual(violations(rule('instrumenter with the Fallow extensions'), hasAny(['sha2', 'syntect'])), [
  "instrumenter with the Fallow extensions: found 'syntect', which must be absent",
]);

// The reporters without html must not reach the highlighter.
assert.deepEqual(violations(rule('reporters without html'), hasAny(['oxc_coverage_types', 'syntect'])), [
  "reporters without html: found 'syntect', which must be absent",
]);

// The reporters without html must not reach the source-map remap.
assert.deepEqual(
  violations(
    rule('reporters without html'),
    hasAny(['oxc_coverage_types', 'oxc_coverage_source_maps', 'url']),
  ),
  [
    "reporters without html: found 'oxc_coverage_source_maps', which must be absent",
    "reporters without html: found 'url', which must be absent",
  ],
);

// The html reporter without `highlight` must not reach the highlighter.
assert.deepEqual(
  violations(
    rule('reporters with html'),
    hasAny(['cap-std', 'oxc_coverage_source_maps', 'syntect', 'two-face']),
  ),
  [
    "reporters with html: found 'syntect', which must be absent",
    "reporters with html: found 'two-face', which must be absent",
  ],
);

// The reporters must not reach the instrumenter in any feature set.
assert.deepEqual(
  violations(
    rule('reporters with html and highlight'),
    hasAny(['cap-std', 'syntect', 'two-face', 'oxc_coverage_instrument']),
  ),
  ["reporters with html and highlight: found 'oxc_coverage_instrument', which must be absent"],
);

// The npm binding writes the html report without the highlighter. The CLI
// writes it with the highlighter.
const reportCrates = ['cap-std', 'oxc_coverage_reports'];
assert.deepEqual(violations(rule('npm binding'), hasAny(reportCrates)), []);
assert.deepEqual(violations(rule('npm binding'), hasAny([...reportCrates, 'syntect', 'two-face'])), [
  "npm binding: found 'syntect', which must be absent",
  "npm binding: found 'two-face', which must be absent",
]);
assert.deepEqual(violations(rule('CLI'), hasAny(reportCrates)), [
  "CLI: expected 'syntect', which is absent",
  "CLI: expected 'two-face', which is absent",
]);

// Each rule can fail in both directions that it declares.
for (const candidate of DEPENDENCY_RULES) {
  assert.ok(candidate.required.length > 0, `${candidate.name} requires a crate`);
  assert.ok(candidate.forbidden.length > 0, `${candidate.name} forbids a crate`);
  assert.equal(violations(candidate, () => true).length, candidate.forbidden.length);
  assert.equal(violations(candidate, () => false).length, candidate.required.length);
}

// The identity-only build must reach `sha2`, and the AST API must not.
assert.deepEqual(violations(rule('instrumenter with function-identity only'), hasAny(['oxc_parser'])), [
  "instrumenter with function-identity only: expected 'sha2', which is absent",
]);
assert.deepEqual(violations(rule('core instrumenter with the AST API'), hasAny(['oxc_parser', 'sha2'])), [
  "core instrumenter with the AST API: found 'sha2', which must be absent",
]);

// Only the default build may reach the transformer, and it must reach it.
assert.deepEqual(violations(rule('core instrumenter'), hasAny(['oxc_parser', 'oxc_transformer'])), [
  "core instrumenter: found 'oxc_transformer', which must be absent",
]);
assert.deepEqual(violations(rule('default instrumenter'), hasAny(['oxc_parser'])), [
  "default instrumenter: expected 'oxc_transformer', which is absent",
]);

// The binary rules cover each feature set. The core build is first and
// forbids the text of each optional part. Each text has a build that requires
// it, and the builds of the other parts forbid it, so one part cannot pull in
// another unseen.
const binary = (features) => {
  const found = BINARY_RULES.find((candidate) => candidate.features.join(',') === features);
  assert.ok(found, `a binary rule exists for features '${features}'`);
  return found;
};
const core = binary('');
assert.equal(BINARY_RULES[0], core);
assert.deepEqual(core.required, []);
assert.equal(core.forbidden.length, 3);
for (const candidate of BINARY_RULES) {
  assert.deepEqual([...candidate.required, ...candidate.forbidden].sort(), [...core.forbidden].sort());
}
const parts = ['typescript', 'function-identity', 'wall-time'].map(binary);
assert.deepEqual(parts.flatMap((part) => part.required).sort(), [...core.forbidden].sort());
assert.deepEqual(binary('fallow').forbidden, binary('typescript').required);
assert.deepEqual(violations(core, (text) => text === '__fallow_wall_time__'), [
  "core example: found '__fallow_wall_time__', which must be absent",
]);
assert.deepEqual(violations(binary('function-identity'), () => true), [
  "example with function-identity only: found '__fallow_wall_time__', which must be absent",
  "example with function-identity only: found '@oxc-project/runtime', which must be absent",
]);
assert.deepEqual(violations(binary('wall-time'), () => false), [
  "example with wall-time only: expected '__fallow_wall_time__', which is absent",
]);

console.log('check-feature-boundaries tests passed');
