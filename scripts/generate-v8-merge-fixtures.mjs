#!/usr/bin/env node
// Regenerate the expected output of the V8 merge fixtures with @bcoe/v8-coverage.
//
// Run: node scripts/generate-v8-merge-fixtures.mjs [--check]
//
// The script installs the pinned reference package into a temporary directory
// (with --ignore-scripts) and removes it afterwards. Each file in
// crates/oxc_coverage_v8/tests/fixtures/merge/ keeps the V8 coverage of one
// script from several runs under "inputs". The script rewrites two results:
// "expected" merges the runs pairwise with mergeScriptCovs, as a caller adds up
// one run at a time, and "expectedAtOnce" merges all runs in one mergeScriptCovs
// call. crates/oxc_coverage_v8/tests/merge.rs replays both in Rust.
// With --check the script writes nothing and exits 1 when a fixture differs.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const PINNED_VERSION = '1.0.2';

const args = process.argv.slice(2);
const check = args.includes('--check');
if (args.some((arg) => arg !== '--check')) {
  console.error('usage: node scripts/generate-v8-merge-fixtures.mjs [--check]');
  process.exit(2);
}

const fixturesDir = join(
  dirname(fileURLToPath(import.meta.url)),
  '../crates/oxc_coverage_v8/tests/fixtures/merge',
);

const asScript = (functions) => ({ scriptId: '0', url: 'script.js', functions });

const installDir = mkdtempSync(join(os.tmpdir(), 'oxc-v8-merge-'));
let drift = false;
try {
  execFileSync(
    'npm',
    [
      'install',
      '--silent',
      '--no-audit',
      '--no-fund',
      '--ignore-scripts',
      '--prefix',
      installDir,
      `@bcoe/v8-coverage@${PINNED_VERSION}`,
    ],
    { stdio: 'inherit' },
  );
  const require = createRequire(join(installDir, 'package.json'));
  const { version } = require('@bcoe/v8-coverage/package.json');
  if (version !== PINNED_VERSION) {
    throw new Error(`expected @bcoe/v8-coverage ${PINNED_VERSION}, found ${version}`);
  }
  const { mergeScriptCovs } = require('@bcoe/v8-coverage');

  for (const name of readdirSync(fixturesDir)
    .filter((file) => file.endsWith('.json'))
    .sort()) {
    const path = join(fixturesDir, name);
    const current = readFileSync(path, 'utf8');
    const fixture = JSON.parse(current);
    let merged;
    for (const input of fixture.inputs) {
      const script = asScript(structuredClone(input));
      merged = mergeScriptCovs(merged ? [merged, script] : [script]);
    }
    fixture.expected = merged.functions;
    fixture.expectedAtOnce = mergeScriptCovs(
      fixture.inputs.map((input) => asScript(structuredClone(input))),
    ).functions;
    const next = `${JSON.stringify(fixture, null, 2)}\n`;
    if (check) {
      if (next !== current) {
        drift = true;
        console.error(`${name}: differs from mergeScriptCovs output`);
      }
    } else {
      writeFileSync(path, next);
      console.log(`${name}: ${fixture.inputs.length} runs merged`);
    }
  }
} finally {
  rmSync(installDir, { recursive: true, force: true });
}
process.exit(drift ? 1 : 0);
