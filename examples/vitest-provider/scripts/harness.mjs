// Runs Vitest on this example and reads the coverage that it reports.

import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative, resolve } from 'node:path';

import { createVitest } from 'vitest/node';

export const root = resolve(import.meta.dirname, '..');

export const PROVIDERS = {
  istanbul: { provider: 'istanbul' },
  'oxc-istanbul': {
    provider: 'custom',
    customProviderModule: 'oxc-coverage-instrument/vitest-provider',
  },
  v8: { provider: 'v8' },
  'oxc-v8': {
    provider: 'custom',
    customProviderModule: 'oxc-coverage-instrument/vitest-provider/v8',
  },
};

/** Start Vitest with a provider, give the session to `use`, and close Vitest. */
export async function withVitest(name, { coverage, ...options } = {}, use) {
  const reportsDirectory = mkdtempSync(join(tmpdir(), 'vitest-provider-'));
  const errors = [];
  const vitest = await createVitest(
    {
      root,
      watch: false,
      reporters: [{}],
      ...options,
      coverage: {
        enabled: true,
        reporter: ['json', 'json-summary', 'lcovonly'],
        reportsDirectory,
        ...PROVIDERS[name],
        ...coverage,
      },
    },
    {},
    { stdout: process.stderr },
  );
  vitest.logger.error = (...parts) => errors.push(parts.join(' '));
  const read = (file) => readFileSync(join(reportsDirectory, file), 'utf8');
  const session = {
    vitest,
    errors,
    reportsDirectory,
    read,
    coverage: () => normalizeMap(JSON.parse(read('coverage-final.json'))),
    summary: () => relativeKeys(JSON.parse(read('coverage-summary.json'))),
  };
  try {
    return await use(session);
  } finally {
    await vitest.close();
    rmSync(reportsDirectory, { recursive: true, force: true });
    process.exitCode = 0;
  }
}

/** One complete run. */
export const run = (name, options) =>
  withVitest(name, options, async (session) => {
    const { testModules } = await session.vitest.start();
    const failed = testModules.filter((module) => !module.ok());
    if (failed.length > 0) throw new Error(`Failed tests: ${failed.map((m) => m.moduleId)}`);
    return {
      coverage: session.coverage(),
      summary: session.summary(),
      lcov: session.read('lcov.info'),
      errors: session.errors,
      exitCode: process.exitCode ?? 0,
    };
  });

const relativeKeys = (record) =>
  Object.fromEntries(
    Object.entries(record)
      .map(([path, value]) => [path === 'total' ? path : relative(root, path), value])
      .sort(([a], [b]) => (a < b ? -1 : 1)),
  );

const position = ({ line, column }) => (line === undefined ? '?' : `${line}:${column}`);

/** The same coverage can have other ids, so compare it by location. */
export function normalizeFile(file) {
  const lines = readFileSync(file.path, 'utf8').split('\n');
  // The JavaScript providers write `null` for a position at the end of a line.
  const range = ({ start, end }) =>
    `${position(start)}-${position({ ...end, column: end.column ?? lines[end.line - 1]?.length })}`;
  return {
    statements: Object.entries(file.statementMap)
      .map(([id, loc]) => `${range(loc)} ${file.s[id]}`)
      .sort(),
    functions: Object.entries(file.fnMap)
      .map(([id, { name, decl, loc }]) => `${name} ${range(decl)} ${range(loc)} ${file.f[id]}`)
      .sort(),
    branches: Object.entries(file.branchMap)
      .map(
        ([id, { type, loc, locations }]) =>
          `${type} ${range(loc)} [${locations.map(range)}] ${file.b[id]}`,
      )
      .sort(),
  };
}

export const normalizeMap = (map) =>
  relativeKeys(
    Object.fromEntries(Object.entries(map).map(([path, file]) => [path, normalizeFile(file)])),
  );
