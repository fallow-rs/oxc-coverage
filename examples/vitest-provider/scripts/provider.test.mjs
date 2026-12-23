// Compares the providers of oxc-coverage-instrument with Vitest's own
// providers, and checks the parts of the run that a provider owns.

import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { root, run, withVitest } from './harness.mjs';

/** The four metrics of every file. Vitest also writes an empty `branchesTrue`. */
const metrics = (summary) =>
  Object.fromEntries(
    Object.entries(summary).map(([file, { statements, branches, functions, lines }]) => [
      file,
      { statements, branches, functions, lines },
    ]),
  );

/** Numbers the branches of a file in their order, because the ids of a coverage map can have gaps. */
const numberBranches = (record) => {
  const ids = [];
  return record.replace(/^(BRDA:\d+),(\d+)/gm, (_, line, id) => {
    if (!ids.includes(id)) ids.push(id);
    return `${line},${ids.indexOf(id)}`;
  });
};

/** The native report has no parentheses in names, and `-` for a branch in code that never ran. */
const normalizeLcov = (lcov) =>
  lcov
    .replace(/\((anonymous_\d+)\)/g, '$1')
    .replace(/^(BRDA:.*),-$/gm, '$1,0')
    .split('end_of_record')
    .map(numberBranches)
    .join('end_of_record');

/** The function records of `src/prices.ts`. V8 mode gives a better name to some functions of other files. */
const priceFunctions = (lcov) =>
  lcov
    .split('end_of_record')
    .find((record) => record.includes('SF:src/prices.ts'))
    .match(/^FN.*$/gm);

test('Istanbul mode reports what @vitest/coverage-istanbul reports', async () => {
  const expected = await run('istanbul');
  const actual = await run('oxc-istanbul');
  assert.deepEqual(actual.errors, []);
  assert.deepEqual(actual.coverage, expected.coverage);
  assert.deepEqual(metrics(actual.summary), metrics(expected.summary));
  assert.equal(normalizeLcov(actual.lcov), normalizeLcov(expected.lcov));
});

test('V8 mode reports the metrics that @vitest/coverage-v8 reports', async () => {
  const expected = await run('v8');
  const actual = await run('oxc-v8');
  assert.deepEqual(actual.errors, []);
  assert.deepEqual(metrics(actual.summary), metrics(expected.summary));
  assert.deepEqual(priceFunctions(actual.lcov), priceFunctions(expected.lcov));
});

for (const [reference, provider] of [
  ['istanbul', 'oxc-istanbul'],
  ['v8', 'oxc-v8'],
]) {
  test(`${provider}: a threshold fails where it fails with ${reference}`, async () => {
    const { pct } = (await run(reference)).summary.total.statements;
    for (const [statements, exitCode] of [
      [pct, 0],
      [pct + 0.01, 1],
    ]) {
      const options = { coverage: { thresholds: { statements } } };
      const expected = await run(reference, options);
      const actual = await run(provider, options);
      assert.equal(expected.exitCode, exitCode);
      assert.equal(actual.exitCode, exitCode);
      assert.deepEqual(actual.errors, expected.errors);
    }
  });

  test(`${provider}: a watch rerun reports what the first run reports`, async () => {
    await withVitest(provider, { watch: true }, async ({ vitest, coverage }) => {
      const { testModules } = await vitest.start();
      const first = coverage();

      // Vite transforms this module again. The others stay in its module graph.
      vitest.invalidateFile(join(root, 'src/cart.ts'));
      await vitest.rerunTestSpecifications(
        testModules.map((module) => module.toTestSpecification()),
        true,
      );
      assert.deepEqual(coverage(), first);
    });
  });

  test(`${provider}: modules from the file system cache keep their coverage`, async () => {
    const fsModuleCachePath = mkdtempSync(join(tmpdir(), 'vitest-provider-cache-'));
    try {
      const options = { fsModuleCache: true, fsModuleCachePath };
      const cold = await run(provider, options);
      assert.notEqual(readdirSync(fsModuleCachePath).length, 0, 'Vitest filled the cache');
      const warm = await run(provider, options);
      assert.deepEqual(warm.errors, []);
      assert.deepEqual(warm.coverage, cold.coverage);
    } finally {
      rmSync(fsModuleCachePath, { recursive: true, force: true });
    }
  });
}

test('native-html falls back to @vitest/istanbul-lib-report, and lcov includes an HTML report', async () => {
  const reporter = [
    ['json'],
    ['native-html', { subdir: 'native' }],
    ['native-html', { subdir: 'fallback', skipEmpty: true }],
    ['lcov'],
  ];
  await withVitest(
    'oxc-istanbul',
    { coverage: { reporter } },
    async ({ vitest, reportsDirectory }) => {
      await vitest.start();
      const has = (path) => existsSync(join(reportsDirectory, path));
      assert.ok(has('native/index.html') && has('native/coverage-tokens.css'));
      assert.ok(has('fallback/index.html') && !has('fallback/coverage-tokens.css'));
      assert.ok(has('lcov.info') && has('lcov-report/index.html'));
    },
  );
});
