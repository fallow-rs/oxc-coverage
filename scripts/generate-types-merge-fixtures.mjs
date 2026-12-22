#!/usr/bin/env node
// Regenerate crates/oxc_coverage_types/tests/fixtures/merge/*.json from the
// JavaScript implementation that `merge_coverage_map` follows.
//
// Each fixture holds two coverage maps (`a`, `b`) and the map that
// `createCoverageMap().merge(a)` followed by `.merge(b)` produces. An unknown
// end column is `Infinity` while the maps stay in this process (the `infinity`
// fixtures) and `null` once they went through JSON (the `null` fixtures). Every
// case has a `null` fixture; only a case where the `infinity` flavor can change
// the result also has an `infinity` one.
//
// The package installs at the exact version in PACKAGES into
// .bench-tmp/merge-fixtures.
//
// Usage:
//   node scripts/generate-types-merge-fixtures.mjs [--check]
//
// With --check, nothing is written; the script fails when a committed fixture
// differs from the regenerated one.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const INSTALL_DIR = join(ROOT, '.bench-tmp', 'merge-fixtures');
const PACKAGES = { '@vitest/istanbul-lib-coverage': '2.1.1' };
const FIXTURE_DIR = join(
  ROOT,
  'crates',
  'oxc_coverage_types',
  'tests',
  'fixtures',
  'merge',
);

const installPackages = () => {
  const stamp = join(INSTALL_DIR, 'versions.json');
  const wanted = JSON.stringify(PACKAGES);
  if (existsSync(stamp) && readFileSync(stamp, 'utf8') === wanted) return;
  rmSync(INSTALL_DIR, { recursive: true, force: true });
  mkdirSync(INSTALL_DIR, { recursive: true });
  writeFileSync(join(INSTALL_DIR, 'package.json'), '{"private":true}\n');
  const specs = Object.entries(PACKAGES).map(([name, version]) => `${name}@${version}`);
  execFileSync('npm', ['install', '--silent', '--no-audit', '--no-fund', '--ignore-scripts', ...specs], {
    cwd: INSTALL_DIR,
    stdio: 'inherit',
  });
  writeFileSync(stamp, wanted);
};

const args = process.argv.slice(2);
const unknown = args.filter((arg) => arg !== '--check');
if (unknown.length > 0) {
  console.error('usage: node scripts/generate-types-merge-fixtures.mjs [--check]');
  process.exit(2);
}
const check = args.includes('--check');

installPackages();
const { createCoverageMap } = createRequire(join(INSTALL_DIR, 'package.json'))(
  '@vitest/istanbul-lib-coverage',
);

// `[startLine, startColumn, endLine, endColumn]`, with `null` for an unknown
// end column.
const loc = ([sl, sc, el, ec]) => ({
  start: { line: sl, column: sc },
  end: { line: el, column: ec },
});

const counts = (hits) => Object.fromEntries(hits.map((n, i) => [String(i), n]));

const file = (path, { statements = [], fns = [], branches = [], branchTotals, all }) => ({
  path,
  statementMap: counts(statements.map(([l]) => loc(l))),
  fnMap: counts(
    fns.map(([name, decl, l, line]) => ({ name, decl: loc(decl), loc: loc(l), line })),
  ),
  branchMap: counts(
    branches.map(([type, line, l, arms]) => ({
      loc: loc(l),
      type,
      locations: arms.map(loc),
      line,
    })),
  ),
  s: counts(statements.map(([, n]) => n)),
  f: counts(fns.map(([, , , , n]) => n)),
  b: counts(branches.map(([, , , , n]) => n)),
  // `bT` is written only when given; JavaScript merges it when both sides have it.
  ...(branchTotals && { bT: counts(branchTotals) }),
  ...(all && { all: true }),
});

const exactKeys = (s, f, b, bT) =>
  file('/src/a.ts', {
    statements: [
      [[1, 0, 1, 10], s[0]],
      [[2, 0, 2, 5], s[1]],
    ],
    fns: [['f', [1, 9, 1, 10], [1, 12, 3, 1], 1, f]],
    branches: [
      ['if', 2, [2, 0, 4, 1], [[2, 0, 4, 1], [3, 0, 3, 1]], b],
    ],
    branchTotals: [bT],
  });

const anonymousAndNamed = (names) =>
  file('/src/a.ts', {
    fns: names.map(([name, line]) => [name, [line, 0, line, 1], [line, 2, line, 9], line, 1]),
  });

// `flavors` lists the fixtures to write; `null` alone unless the case is about
// an unknown end column, where the `infinity` flavor can change the result.
const CASES = {
  'all-placeholder': {
    a: {
      '/src/replaced.ts': file('/src/replaced.ts', {
        statements: [[[1, 0, 1, 5], 0]],
        all: true,
      }),
      '/src/kept.ts': file('/src/kept.ts', {
        statements: [[[2, 0, 2, 5], 3]],
      }),
      '/src/both-all.ts': file('/src/both-all.ts', {
        statements: [[[1, 0, 1, 5], 0]],
        all: true,
      }),
    },
    b: {
      '/src/replaced.ts': file('/src/replaced.ts', {
        statements: [[[2, 0, 2, 5], 2]],
      }),
      '/src/kept.ts': file('/src/kept.ts', {
        statements: [[[1, 0, 1, 5], 0]],
        all: true,
      }),
      '/src/both-all.ts': file('/src/both-all.ts', {
        statements: [[[2, 0, 2, 5], 0]],
        all: true,
      }),
    },
  },
  'exact-keys': {
    a: { '/src/a.ts': exactKeys([1, 0], 1, [1, 0], [3, 1]) },
    b: { '/src/a.ts': exactKeys([2, 3], 4, [0, 5], [2, 6]) },
  },
  // Two branches of `a` share a first arm and `b` adds one, so id 2 is `a`'s
  // third branch in `a.branchMap` but `b`'s branch in the merged `branchMap`,
  // which JavaScript keys `bT` against.
  'branch-totals-renumbered': {
    a: {
      '/src/a.ts': file('/src/a.ts', {
        branches: [
          ['if', 2, [2, 0, 4, 1], [[2, 0, 4, 1]], [1]],
          ['if', 2, [2, 0, 4, 2], [[2, 0, 4, 1]], [2]],
          ['if', 6, [6, 0, 7, 1], [[6, 0, 7, 1]], [3]],
        ],
        branchTotals: [[1], [2], [3]],
      }),
    },
    b: {
      '/src/a.ts': file('/src/a.ts', {
        branches: [['if', 9, [9, 0, 9, 5], [[9, 0, 9, 5]], [10]]],
        branchTotals: [[20]],
      }),
    },
  },
  'function-name-conflicts': {
    a: { '/src/a.ts': anonymousAndNamed([['(anonymous_0)', 1], ['h', 2]]) },
    b: {
      '/src/a.ts': anonymousAndNamed([['(anonymous_0)', 3], ['h', 4], ['h', 5]]),
    },
  },
  'nearest-container': {
    a: {
      '/src/a.ts': file('/src/a.ts', {
        statements: [[[1, 0, 9, 1], 7], [[2, 2, 2, 8], 1]],
      }),
    },
    b: {
      '/src/a.ts': file('/src/a.ts', {
        statements: [[[1, 0, 9, 1], 1], [[3, 2, 3, 8], 0], [[10, 0, 10, 4], 2]],
      }),
    },
  },
  'new-file': {
    a: { '/src/a.ts': file('/src/a.ts', { statements: [[[1, 0, 1, 2], 1]] }) },
    b: { '/src/b.ts': file('/src/b.ts', { statements: [[[1, 0, 1, 2], 4]] }) },
  },
  'unknown-end-column': {
    flavors: ['null'],
    a: {
      '/src/a.ts': file('/src/a.ts', {
        statements: [[[1, 0, 1, null], 1], [[2, 0, 2, null], 1], [[2, 0, 3, 4], 1]],
        fns: [['g', [5, 0, 5, 1], [5, 2, 6, null], 5, 2]],
      }),
    },
    b: {
      '/src/a.ts': file('/src/a.ts', {
        statements: [[[1, 0, 1, 12], 5], [[2, 0, 2, 9], 6], [[4, 0, 4, 2], 1]],
        fns: [['g', [5, 0, 5, 1], [5, 2, 6, 1], 5, 3]],
      }),
    },
  },
  // With `Infinity`, `a`'s unbounded statement contains `b`'s and adds its hits
  // to it (1 + 3); with `null` it is not a location, so `b`'s stays 1.
  'unknown-end-column-container': {
    flavors: ['infinity', 'null'],
    a: { '/src/a.ts': file('/src/a.ts', { statements: [[[1, 0, 5, null], 3]] }) },
    b: { '/src/a.ts': file('/src/a.ts', { statements: [[[2, 0, 2, 4], 1]] }) },
  },
};

// The merge writes into the maps it is given, so each run starts from copies.
const clone = (map) => JSON.parse(JSON.stringify(map));

// `JSON.stringify` writes `Infinity` as `null`; set it back on the first map.
const withInfinity = (map) =>
  JSON.parse(JSON.stringify(map), function reviver(key, value) {
    return key === 'column' && value === null ? Infinity : value;
  });

const render = (flavor, { a, b }) => {
  const inputs = flavor === 'infinity' ? [withInfinity(a), withInfinity(b)] : [clone(a), clone(b)];
  const merged = createCoverageMap({});
  merged.merge(createCoverageMap(inputs[0]));
  merged.merge(createCoverageMap(inputs[1]));
  const fixture = { flavor, a, b, expected: merged.toJSON() };
  return `${JSON.stringify(fixture, null, 2)}\n`;
};

if (!check) mkdirSync(FIXTURE_DIR, { recursive: true });
let drift = 0;
for (const [name, fixtureCase] of Object.entries(CASES)) {
  for (const flavor of fixtureCase.flavors ?? ['null']) {
    const path = join(FIXTURE_DIR, `${name}.${flavor}.json`);
    const text = render(flavor, fixtureCase);
    if (check) {
      if (readFileSync(path, 'utf8') !== text) {
        console.error(`differs: ${path}`);
        drift += 1;
      }
    } else {
      writeFileSync(path, text);
    }
  }
}
if (drift > 0) process.exit(1);
