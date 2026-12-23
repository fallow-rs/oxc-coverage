#!/usr/bin/env node
// Regenerate crates/oxc_coverage_reports/tests/fixtures/lcov/*.json from the
// JavaScript reporter that `LcovDialect::Istanbul` follows.
//
// Each fixture holds a coverage map, a project root and the text that
// `istanbul-reports` `lcovonly` writes for them through `istanbul-lib-report`
// with its default `pkg` summarizer.
//
// The packages install at the exact versions in PACKAGES into
// .bench-tmp/lcov-fixtures.
//
// Usage:
//   node scripts/generate-lcov-fixtures.mjs [--check]
//
// With --check, nothing is written; the script fails when a committed fixture
// differs from the regenerated one.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const INSTALL_DIR = join(ROOT, '.bench-tmp', 'lcov-fixtures');
const PACKAGES = {
  'istanbul-lib-coverage': '3.2.2',
  'istanbul-lib-report': '3.0.1',
  'istanbul-reports': '3.2.0',
};
const FIXTURE_DIR = join(ROOT, 'crates', 'oxc_coverage_reports', 'tests', 'fixtures', 'lcov');
const PROJECT_ROOT = '/project';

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
  console.error('usage: node scripts/generate-lcov-fixtures.mjs [--check]');
  process.exit(2);
}
const check = args.includes('--check');

installPackages();
const load = createRequire(join(INSTALL_DIR, 'package.json'));
const { createCoverageMap } = load('istanbul-lib-coverage');
const { createContext } = load('istanbul-lib-report');
const reports = load('istanbul-reports');

const loc = (startLine, endLine = startLine) => ({
  start: { line: startLine, column: 0 },
  end: { line: endLine, column: 1 },
});

const counts = (hits, ids) => Object.fromEntries(hits.map((n, i) => [ids?.[i] ?? String(i), n]));

// `statements` are `[line, hits]`, `fns` are `[name, line, hits]` and
// `branches` are `[line, armHits]`.
const file = (path, { statements = [], fns = [], branches = [], ids } = {}) => ({
  path,
  statementMap: counts(statements.map(([line]) => loc(line)), ids),
  fnMap: counts(
    fns.map(([name, line]) => ({ name, decl: loc(line), loc: loc(line, line + 1), line })),
    ids,
  ),
  branchMap: counts(
    branches.map(([line, arms]) => ({
      loc: loc(line, line + 2),
      type: 'switch',
      locations: arms.map((_, i) => loc(line + i)),
      line,
    })),
    ids,
  ),
  s: counts(statements.map(([, n]) => n), ids),
  f: counts(fns.map(([, , n]) => n), ids),
  b: counts(branches.map(([, n]) => n), ids),
});

const coverageMap = (...files) => Object.fromEntries(files.map((entry) => [entry.path, entry]));

const small = (path, hits = 1) => file(path, { statements: [[1, hits]] });

// Counters and metadata that do not match: a function and a statement without
// metadata, and a function and a branch without counter.
const unmatched = () => {
  const entry = file('/project/src/unmatched.js', {
    statements: [[1, 1], [2, 0]],
    fns: [['kept', 1, 1], ['uncounted', 2, 0]],
    branches: [[1, [1, 0]], [2, [2, 0, 3]]],
  });
  delete entry.statementMap['1'];
  delete entry.f['1'];
  delete entry.branchMap['1'];
  entry.f['7'] = 4;
  return entry;
};

// `arms` has a different length than `branchMap[id].locations`, and `line` is not
// the start of `loc`, which `BRDA:` uses.
const unevenArms = () => {
  const entry = file('/project/src/arms.js', {
    branches: [[1, [1, 0]], [5, [0, 0]]],
  });
  entry.branchMap['0'].locations.pop();
  entry.branchMap['1'].locations.push(loc(9));
  entry.branchMap['1'].line = 8;
  return entry;
};

const CASES = {
  // Line hits are the highest count of the statements on a line, names keep
  // their parentheses and a branch that never ran prints `0`.
  records: coverageMap(
    file('/project/src/records.ts', {
      statements: [[3, 0], [1, 2], [3, 5], [2, 0]],
      fns: [['(anonymous_0)', 1, 2], ['Foo.bar (baz)', 2, 0], ['a,b', 3, 1]],
      branches: [[2, [0, 0]], [3, [4, 0, 1]]],
    }),
    file('/project/src/empty.ts'),
  ),
  // Ids above 9 come in numeric order.
  'id-order': coverageMap(
    file('/project/src/ids.js', {
      ids: ['10', '2', '1'],
      statements: [[10, 1], [2, 0], [1, 1]],
      fns: [['ten', 10, 1], ['two', 2, 0], ['one', 1, 1]],
      branches: [[10, [1, 0]], [2, [0, 1]], [1, [1, 1]]],
    }),
  ),
  'unmatched-counters': coverageMap(unmatched()),
  'uneven-arms': coverageMap(unevenArms()),
  // Only canonical 32-bit integers come first. The other ids are inserted in
  // string order, which is the order a Rust coverage map keeps.
  'non-canonical-ids': coverageMap(
    file('/project/src/odd-ids.js', {
      ids: ['+1', '01', '4294967295', '4294967296', '2', '1'],
      statements: [[1, 1], [2, 0], [3, 0], [4, 1], [5, 0], [6, 1]],
      fns: [['plus', 1, 1], ['zero', 2, 0], ['max', 3, 0], ['big', 4, 1], ['two', 5, 0], ['one', 6, 1]],
      branches: [[1, [1, 0]], [2, [0, 1]], [3, [1, 0]], [4, [1, 1]], [5, [0, 0]], [6, [2, 0]]],
    }),
  ),
  // Files are ordered by the map key, `SF:` comes from `path`.
  'key-order': {
    '/project/a.js': small('/project/z.js'),
    '/project/b.js': small('/project/c.js'),
  },
  // `SF:` resolves `.` and `..` segments.
  'dot-segments': coverageMap(
    small('/project/src/../a.js'),
    small('/project/./src/b.js'),
    small('/project//src/x/y/../../c.js'),
  ),
  // Files are grouped by directory: `a`, `a-b`, `a/b`.
  'nested-directories': coverageMap(
    small('/project/src/z.ts'),
    small('/project/src/a/b/c.ts'),
    small('/project/src/a-b/x.ts', 0),
    small('/project/src/a/y.ts'),
    small('/project/src/a.ts'),
    small('/project/lib/m.ts'),
  ),
  'single-directory': coverageMap(small('/project/src/b.ts'), small('/project/src/B.ts')),
  // U+FF21 sorts after U+1D400 in UTF-16 code units and before it in code points.
  'utf16-order': coverageMap(
    small('/project/src/\u{FF21}.ts'),
    small('/project/src/\u{1D400}.ts'),
    small('/project/\u{FF21}/a.ts'),
    small('/project/\u{1D400}/a.ts'),
  ),
};

const lcov = (map) => {
  const dir = join(INSTALL_DIR, 'out');
  rmSync(dir, { recursive: true, force: true });
  const context = createContext({ dir, coverageMap: createCoverageMap(structuredClone(map)) });
  reports.create('lcovonly', { projectRoot: PROJECT_ROOT }).execute(context);
  return readFileSync(join(dir, 'lcov.info'), 'utf8');
};

if (!check) mkdirSync(FIXTURE_DIR, { recursive: true });
let drift = false;
for (const [name, map] of Object.entries(CASES)) {
  const path = join(FIXTURE_DIR, `${name}.json`);
  const text = `${JSON.stringify({ root: PROJECT_ROOT, map, lcov: lcov(map) }, null, 2)}\n`;
  if (!check) {
    writeFileSync(path, text);
  } else if (!existsSync(path) || readFileSync(path, 'utf8') !== text) {
    console.error(`${path} differs from the regenerated fixture`);
    drift = true;
  }
}
process.exit(drift ? 1 : 0);
