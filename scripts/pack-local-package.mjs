#!/usr/bin/env node
// Pack `oxc-coverage-instrument` with the native binary of this machine.
//
// The published package has no native binary: npm installs it as an optional
// platform package. This tarball contains the locally built binary, so a
// project can install the code of a branch.
//
// Usage:
//   node scripts/pack-local-package.mjs <output directory>
//
// Prints the absolute path of the tarball.

import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const packageDir = resolve(import.meta.dirname, '../crates/oxc_coverage_instrument_napi');
const [output] = process.argv.slice(2);
if (!output) throw new Error('usage: node scripts/pack-local-package.mjs <output directory>');

const binaries = readdirSync(packageDir).filter((name) => name.endsWith('.node'));
if (binaries.length === 0) {
  throw new Error(`No native binary in ${packageDir}. Run 'npm run build:debug' there first.`);
}

const outputDir = resolve(output);
mkdirSync(outputDir, { recursive: true });
const staging = mkdtempSync(join(tmpdir(), 'oxc-coverage-instrument-'));
try {
  const manifest = JSON.parse(readFileSync(join(packageDir, 'package.json'), 'utf8'));
  // The WASI files exist only after a WebAssembly build.
  const files = manifest.files.filter((name) => existsSync(join(packageDir, name)));
  for (const name of [...files, ...binaries]) {
    cpSync(join(packageDir, name), join(staging, name), { recursive: true });
  }
  const { optionalDependencies: _published, scripts: _scripts, ...packed } = manifest;
  writeFileSync(
    join(staging, 'package.json'),
    `${JSON.stringify({ ...packed, files: [...files, ...binaries] }, null, 2)}\n`,
  );
  const packs = JSON.parse(
    execFileSync('npm', ['pack', '--json', '--pack-destination', outputDir], {
      cwd: staging,
      encoding: 'utf8',
    }),
  );
  // npm 11 and older print an array of packs. npm 12 prints an object keyed by
  // the package name.
  const [pack] = Array.isArray(packs) ? packs : Object.values(packs);
  console.log(join(outputDir, pack.filename));
} finally {
  rmSync(staging, { recursive: true, force: true });
}
