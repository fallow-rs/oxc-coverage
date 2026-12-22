#!/usr/bin/env node
// Unit tests for the rule evaluation in `check-feature-boundaries.mjs`. Each
// case gives the evaluation a build that breaks one rule and expects a
// violation, so a rule that cannot fail does not pass unseen.

import assert from 'node:assert/strict';

import {
  BINARY_RULES,
  DEPENDENCY_RULES,
  parseCrateNames,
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

// A build that satisfies its rule gives no message.
assert.deepEqual(violations(rule('core instrumenter'), hasAny(['oxc_parser', 'serde_json'])), []);

// The core instrumenter must not reach `sha2` or a reporter crate.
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
assert.deepEqual(violations(rule('reporters without html'), hasAny(['oxc_coverage_report', 'syntect'])), [
  "reporters without html: found 'syntect', which must be absent",
]);

// The reporters must not reach the instrumenter in any feature set.
assert.deepEqual(violations(rule('reporters with html'), hasAny(['syntect', 'oxc_coverage_instrument'])), [
  "reporters with html: found 'oxc_coverage_instrument', which must be absent",
]);

// Each rule can fail in both directions that it declares.
for (const candidate of DEPENDENCY_RULES) {
  assert.ok(candidate.required.length > 0, `${candidate.name} requires a crate`);
  assert.ok(candidate.forbidden.length > 0, `${candidate.name} forbids a crate`);
  assert.equal(violations(candidate, () => true).length, candidate.forbidden.length);
  assert.equal(violations(candidate, () => false).length, candidate.required.length);
}

// The binary rules are a pair: the text that the core build forbids is the
// text that the control build requires.
const [core, control] = BINARY_RULES;
assert.deepEqual(core.features, []);
assert.deepEqual(control.features, ['fallow']);
assert.ok(core.forbidden.length > 0);
assert.deepEqual(core.forbidden, control.required);
assert.deepEqual(violations(core, (text) => text === '__fallow_wall_time__'), [
  "core example: found '__fallow_wall_time__', which must be absent",
]);
assert.deepEqual(violations(control, () => false).length, control.required.length);

console.log('check-feature-boundaries tests passed');
