#!/usr/bin/env node
// Run the Vitest suites of real open-source projects with and without the
// `oxc-coverage-instrument` instrumenter, and compare time and coverage totals.
//
// For each project in projects.json the script clones the pinned commit into
// .bench-tmp/vitest-projects, installs it with its own package manager, adds
// the coverage providers and `oxc-coverage-instrument`, and runs
// `vitest run` in these modes:
//
//   none      no coverage, the baseline
//   istanbul  the Istanbul provider with Vitest's default instrumenter
//   oxc-coverage-instrument  the Istanbul provider with createOxcInstrumenter({ compat: 'istanbul' })
//   oxc-coverage-instrument-default  the same with the default profile
//   v8        the V8 provider, for reference
//   provider     the custom provider `oxc-coverage-instrument/vitest-provider`
//   provider-v8  the custom provider `oxc-coverage-instrument/vitest-provider/v8`
//
// The two provider modes run only with --package. They need Vitest 5.1.
//
// Each mode runs --runs times (default 3) in rotating order; the report gives
// the median wall time, the time of each coverage step, and what the default
// profile adds to the coverage data. The Istanbul and
// oxc-coverage-instrument runs must give the same coverage totals.
//
// Usage:
//   node examples/vitest-real-projects/run.mjs [--runs=3] [--only=hono] [--package-version=0.18.0]
//     [--vitest-version=5.1.1] [--adapter=<vitest.js>] [--package=<file.tgz>] [--markdown=<file>]
//
// --vitest-version installs that version of `vitest` and of each `@vitest/*`
// package of the project, in place of the version that the commit pins.
// --adapter loads that file in place of the installed `oxc-coverage-instrument/vitest`
// adapter, to measure an adapter change before its release. The installed
// package does not change; the native binding stays the published one.
// --package installs a packed `oxc-coverage-instrument` in place of the npm
// version. The tarball must contain the native binary of this platform.

import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..', '..');
const WORK_DIR = join(ROOT, '.bench-tmp', 'vitest-projects');
const BENCH_CONFIG = 'vitest.coverage-bench.config.mts';
const OXC_MODE = 'oxc-coverage-instrument';
const OXC_DEFAULT_MODE = 'oxc-coverage-instrument-default';
const PROVIDER_MODE = 'provider';
const PROVIDER_V8_MODE = 'provider-v8';
const MODES = ['none', 'istanbul', OXC_MODE, OXC_DEFAULT_MODE, 'v8'];
const STEP_MODES = ['istanbul', OXC_MODE, 'v8'];

// The V8 provider mode does not support browser tests.
const providerModes = (project, args) => {
  if (!args.package) return [];
  return project.playwrightBrowsers ? [PROVIDER_MODE] : [PROVIDER_MODE, PROVIDER_V8_MODE];
};
const METRICS = ['lines', 'statements', 'functions', 'branches'];

const parseArgs = () => {
  const args = { runs: 3, only: null, packageVersion: '0.18.0', vitestVersion: null, adapter: null, package: null, markdown: null };
  for (const arg of process.argv.slice(2)) {
    const [key, value] = arg.replace(/^--/, '').split('=');
    if (key === 'runs') args.runs = Number(value);
    else if (key === 'only') args.only = value.split(',');
    else if (key === 'package-version') args.packageVersion = value;
    else if (key === 'vitest-version') args.vitestVersion = value;
    else if (key === 'adapter') args.adapter = value;
    else if (key === 'package') args.package = resolve(value);
    else if (key === 'markdown') args.markdown = value;
    else throw new Error(`unknown argument: ${arg}`);
  }
  if (!Number.isInteger(args.runs) || args.runs < 1) throw new Error('--runs must be a positive integer');
  return args;
};

// Command output goes to stderr, so stdout holds only the result tables.
const run = (cwd, command, args, options = {}) =>
  execFileSync(command, args, {
    cwd,
    stdio: options.quiet ? 'pipe' : ['ignore', process.stderr, process.stderr],
    encoding: 'utf8',
    ...options,
  });

// `corepack` runs the package manager version that the project pins.
const pm = (project) => (project.packageManager === 'yarn' ? ['corepack', ['yarn']] : ['corepack', ['pnpm']]);

const pmRun = (project, cwd, args, options) => {
  const [command, prefix] = pm(project);
  return run(cwd, command, [...prefix, ...args], options);
};

const vitestVersion = (project, cwd) => {
  const out = project.packageManager === 'yarn'
    ? pmRun(project, cwd, ['vitest', '--version'], { quiet: true })
    : pmRun(project, cwd, ['exec', 'vitest', '--version'], { quiet: true });
  return out.match(/vitest\/(\d+\.\d+\.\d+)/)[1];
};

// These `@vitest/*` packages have their own version numbers, apart from Vitest.
const SEPARATE_RELEASES = new Set(['@vitest/eslint-plugin']);
// The `vite` range for a project that moves from Vitest 4 to Vitest 5.
const VITE_FOR_OVERRIDE = '^8.0.0';

// The `vitest` and `@vitest/*` packages of the project, set to one version, so
// that the runner, the browser provider, and the coverage providers match.
const vitestPackages = (cwd, version) => {
  const manifest = JSON.parse(readFileSync(join(cwd, 'package.json'), 'utf8'));
  const names = Object.keys({ ...manifest.dependencies, ...manifest.devDependencies });
  const packages = names
    .filter((name) => name === 'vitest' || (name.startsWith('@vitest/') && !SEPARATE_RELEASES.has(name)))
    .map((name) => `${name}@${version}`);
  // Vitest 5 has `vite` as a peer dependency; Vitest 4 installed it itself.
  if (!names.includes('vite')) packages.push(`vite@${VITE_FOR_OVERRIDE}`);
  return packages;
};

const LOCAL_ADAPTER = '.coverage-bench-adapter.cjs';
const ADAPTER_BINDING_IMPORT = "require('./index.js')";

// Write a copy of `adapter` into the project that loads the installed native
// binding. The bench config loads this copy, so the installed package and the
// package store stay unchanged. Returns the import line for the config. Vite
// bundles local files that a config imports, so the copy loads at runtime.
const writeAdapter = (cwd, adapter) => {
  const target = join(cwd, LOCAL_ADAPTER);
  if (!adapter) {
    rmSync(target, { force: true });
    return "import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest';";
  }
  const source = readFileSync(adapter, 'utf8');
  if (source.split(ADAPTER_BINDING_IMPORT).length !== 2) {
    throw new Error(`${adapter}: expected one ${ADAPTER_BINDING_IMPORT}`);
  }
  writeFileSync(target, source.replace(ADAPTER_BINDING_IMPORT, "require('oxc-coverage-instrument')"));
  return `import { createRequire } from 'node:module';\nconst { createOxcInstrumenter } = createRequire(import.meta.url)('./${LOCAL_ADAPTER}');`;
};

const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');

const prepare = (project, oxcSpecifier, vitestOverride) => {
  const cwd = join(WORK_DIR, project.name);
  if (!existsSync(cwd)) {
    run(WORK_DIR, 'git', ['clone', '--quiet', '--filter=blob:none', project.repository, cwd]);
  }
  const stamp = join(cwd, '.coverage-bench-installed');
  // A new build of a packed package has the path of the previous one.
  const build = oxcSpecifier.startsWith('file:') ? sha256(oxcSpecifier.slice('file:'.length)) : 'published';
  const wanted = `${project.commit} ${oxcSpecifier} ${build} ${vitestOverride ?? 'pinned'}`;
  const head = run(cwd, 'git', ['rev-parse', 'HEAD'], { quiet: true }).trim();
  const installed = readFileSync(join(cwd, 'package.json'), 'utf8').includes(`"oxc-coverage-instrument"`);
  if (head === project.commit && installed && existsSync(stamp) && readFileSync(stamp, 'utf8') === wanted) return cwd;

  // The checkout removes the packages of the previous install from the manifest
  // and the lockfile. Without a stamp, a failed install does not look complete.
  rmSync(stamp, { force: true });
  run(cwd, 'git', ['checkout', '--quiet', '--force', project.commit]);

  if (project.packageManager === 'yarn') {
    pmRun(project, cwd, ['install']);
  } else {
    pmRun(project, cwd, ['install', '--no-frozen-lockfile']);
  }
  const version = vitestOverride ?? vitestVersion(project, cwd);
  const extra = [
    ...new Set([
      ...(vitestOverride ? vitestPackages(cwd, vitestOverride) : []),
      `@vitest/coverage-istanbul@${version}`,
      `@vitest/coverage-v8@${version}`,
      `oxc-coverage-instrument@${oxcSpecifier}`,
      // Peer dependencies of the custom providers. Yarn Plug'n'Play gives a
      // package only the peers that the project itself has.
      ...(oxcSpecifier.startsWith('file:')
        ? ['@vitest/istanbul-lib-coverage@^2.1.0', '@vitest/istanbul-lib-report@^2.1.0']
        : []),
    ]),
  ];
  if (project.packageManager === 'yarn') {
    pmRun(project, cwd, ['add', '--dev', ...extra]);
  } else {
    const workspaceRoot = existsSync(join(cwd, 'pnpm-workspace.yaml')) ? ['-w'] : [];
    pmRun(project, cwd, ['add', '-D', ...workspaceRoot, ...extra]);
  }
  // Browser-mode projects need the browser binaries of their Playwright version.
  // playwright-core does not export its cli.js, so take the path from the
  // pnpm store directly.
  for (const browser of project.playwrightBrowsers ?? []) {
    const store = join(cwd, 'node_modules', '.pnpm');
    const dir = readdirSync(store).find((entry) => entry.startsWith('playwright-core@'));
    if (!dir) throw new Error(`${project.name}: playwright-core is not installed`);
    // On a fresh Linux machine the browser also needs system libraries.
    const withDeps = process.env.OXC_BENCH_PLAYWRIGHT_WITH_DEPS === '1' ? ['--with-deps'] : [];
    run(cwd, process.execPath, [join(store, dir, 'node_modules', 'playwright-core', 'cli.js'), 'install', ...withDeps, browser]);
  }
  writeFileSync(stamp, wanted);
  return cwd;
};

// Merge the bench coverage settings into the project's own Vitest config, so
// its include, exclude, and project setup stay as they are.
const writeBenchConfig = (project, cwd, adapterImportLine, withProviders) => {
  writeFileSync(
    join(cwd, BENCH_CONFIG),
    `import { appendFileSync, existsSync, mkdirSync, readdirSync, statSync } from 'node:fs';
import { performance } from 'node:perf_hooks';
import { IstanbulCoverageProvider } from '@vitest/coverage-istanbul/dist/provider.js';
import { V8CoverageProvider } from '@vitest/coverage-v8/dist/provider.js';
import { coverageConfigDefaults, defineConfig, mergeConfig } from 'vitest/config';
${adapterImportLine}
import base from './${project.vitestConfig}';

const mode = process.env.OXC_BENCH_MODE ?? 'none';
const customProviderModule = ${withProviders ? `{
  '${PROVIDER_MODE}': 'oxc-coverage-instrument/vitest-provider',
  '${PROVIDER_V8_MODE}': 'oxc-coverage-instrument/vitest-provider/v8',
}[mode]` : 'undefined'};

// Time the steps after the test run in the main process. readCoverageFiles
// reads and merges the coverage that each test file wrote, and calls
// onFinished once per environment: the Istanbul provider remaps there, the V8
// provider converts and remaps there. getCoverageMapForUncoveredFiles
// instruments the included files that no test loaded. generateReports runs
// the reporters.
const steps = { readMs: 0, finishMs: 0, untestedMs: 0, generateMs: 0, reportMs: 0, jsonMs: 0, workerBytes: 0 };
const timed = async (key, fn) => {
  const start = performance.now();
  try {
    return await fn();
  } finally {
    steps[key] += performance.now() - start;
  }
};
// JSON between the workers, JavaScript, and the native code. It counts only in
// the two steps below, so the JSON of Vite and of the tests stays out.
let countJson = false;
for (const name of ['parse', 'stringify']) {
  const original = JSON[name];
  JSON[name] = (...args) => {
    if (!countJson) return original(...args);
    const start = performance.now();
    try {
      return original(...args);
    } finally {
      steps.jsonMs += performance.now() - start;
    }
  };
}
const timedWithJson = async (key, fn) => {
  countJson = true;
  try {
    return await timed(key, fn);
  } finally {
    countJson = false;
  }
};
const countWorkerBytes = (provider) => {
  const directory = provider.coverageFilesDirectory;
  if (!existsSync(directory)) return;
  for (const file of readdirSync(directory)) steps.workerBytes += statSync(directory + '/' + file).size;
};
for (const Provider of [IstanbulCoverageProvider, V8CoverageProvider]) {
  const proto = Provider.prototype;
  const { generateCoverage, readCoverageFiles, getCoverageMapForUncoveredFiles, generateReports } = proto;
  proto.generateCoverage = function (...args) {
    countWorkerBytes(this);
    return timedWithJson('generateMs', () => generateCoverage.apply(this, args));
  };
  proto.readCoverageFiles = function (options) {
    const onFinished = (...args) => timed('finishMs', () => options.onFinished(...args));
    return timed('readMs', () => readCoverageFiles.call(this, { ...options, onFinished }));
  };
  proto.getCoverageMapForUncoveredFiles = function (...args) {
    return timed('untestedMs', () => getCoverageMapForUncoveredFiles.apply(this, args));
  };
  proto.generateReports = function (...args) {
    return timedWithJson('reportMs', () => generateReports.apply(this, args));
  };
}

// The custom provider reads, merges, and remaps in one native step, so its
// generateCoverage has no separate parts. Vitest imports the same module.
if (customProviderModule) {
  const { default: module } = await import(customProviderModule);
  const proto = Object.getPrototypeOf(await module.getProvider());
  const { generateCoverage, generateReports, onFileTransform } = proto;
  proto.generateCoverage = function (...args) {
    countWorkerBytes(this);
    return timedWithJson('generateMs', () => generateCoverage.apply(this, args));
  };
  proto.generateReports = function (...args) {
    return timedWithJson('reportMs', () => generateReports.apply(this, args));
  };
  if (onFileTransform) {
    proto.onFileTransform = function (...args) {
      return timeTransform(() => onFileTransform.apply(this, args));
    };
  }
}

// Time the provider's transform hook, which runs the instrumenter for every
// file, in both Istanbul modes. Vitest imports this same module, so the
// patched prototype is the one it uses.
let transformMs = 0;
let transformedFiles = 0;
function timeTransform(transform) {
  const start = performance.now();
  const result = transform();
  transformMs += performance.now() - start;
  if (result) transformedFiles += 1;
  return result;
}
const onFileTransform = IstanbulCoverageProvider.prototype.onFileTransform;
IstanbulCoverageProvider.prototype.onFileTransform = function (...args) {
  return timeTransform(() => onFileTransform.apply(this, args));
};

// Count the calls into the oxc-coverage-instrument instrumenter, so a run that
// silently fell back
// to the default instrumenter is visible.
let oxcCalls = 0;
const countingOxcInstrumenter = (profile) => (options) => {
  const instrumenter = createOxcInstrumenter({ ...options, ...profile });
  const instrumentSync = instrumenter.instrumentSync.bind(instrumenter);
  instrumenter.instrumentSync = (...args) => {
    oxcCalls += 1;
    return instrumentSync(...args);
  };
  return instrumenter;
};

// Vitest can load this config in more than one process, so each process
// appends its own line.
process.on('exit', () => {
  if (transformedFiles === 0 && oxcCalls === 0 && steps.generateMs === 0) return;
  mkdirSync('./.coverage-bench', { recursive: true });
  appendFileSync('./.coverage-bench/stats.jsonl', JSON.stringify({ transformMs, transformedFiles, oxcCalls, ...steps }) + '\\n');
});
const PROFILES = { 'oxc-coverage-instrument': { compat: 'istanbul' }, 'oxc-coverage-instrument-default': {} };
const coverage =
  mode === 'none'
    ? { enabled: false }
    : {
        enabled: true,
        provider: customProviderModule ? 'custom' : mode === 'v8' ? 'v8' : 'istanbul',
        ...(customProviderModule ? { customProviderModule } : {}),
        ...(mode in PROFILES ? { instrumenter: countingOxcInstrumenter(PROFILES[mode]) } : {}),
        reportsDirectory: './.coverage-bench/' + mode,
        reportOnFailure: true,
        clean: true,
      };
// Vitest's default reporters, so the report step costs what it costs in a
// project without a reporter setting, plus json-summary for the totals.
const REPORTERS = [...coverageConfigDefaults.reporter, 'json-summary'];

export default defineConfig(async (env) => {
  const resolved = typeof base === 'function' ? await base(env) : await base;
  const merged = mergeConfig(resolved, { test: { coverage, watch: false } });
  // mergeConfig concatenates arrays, so set the reporters after the merge.
  if (mode !== 'none') merged.test.coverage.reporter = REPORTERS;
  return merged;
});
`,
  );
};

const stripAnsi = (text) => text.replace(/\u001b\[[0-9;]*m/g, '');

// Vitest 5 caches transformed modules on disk (`fsModuleCache`), including
// the instrumented code. Every run starts cold, as a CI run does; a warm
// rerun skips the instrumenter.
const CACHE_DIRS = ['node_modules/.vitest-cache', 'node_modules/.vite', 'node_modules/.vitest', '.vitest-cache'];
const clearCaches = (cwd) => {
  for (const dir of CACHE_DIRS) rmSync(join(cwd, dir), { recursive: true, force: true });
};

const STATS_FILE = 'stats.jsonl';
const STAT_KEYS = ['transformMs', 'transformedFiles', 'oxcCalls', 'readMs', 'finishMs', 'untestedMs', 'generateMs', 'reportMs', 'jsonMs', 'workerBytes'];

// Sum the lines that each Vitest process appended to .coverage-bench/stats.jsonl.
const readStats = (cwd) => {
  const path = join(cwd, '.coverage-bench', STATS_FILE);
  const stats = Object.fromEntries(STAT_KEYS.map((key) => [key, 0]));
  if (!existsSync(path)) return stats;
  for (const line of readFileSync(path, 'utf8').split('\n').filter(Boolean)) {
    const entry = JSON.parse(line);
    for (const key of STAT_KEYS) stats[key] += entry[key];
  }
  return stats;
};

// Split the timed methods into steps that do not overlap. readCoverageFiles
// contains onFinished, and generateCoverage contains both readCoverageFiles
// and the untested files; the remainder of generateCoverage is the remap of
// the untested files and a filter that checks that each file exists.
const steps = (stats) => {
  const readAndMerge = stats.readMs - stats.finishMs;
  const untested = stats.untestedMs;
  const remap = stats.generateMs - readAndMerge - untested;
  return { readAndMerge, remap, untested, reports: stats.reportMs, total: stats.generateMs + stats.reportMs };
};

const runVitest = (project, cwd, mode) => {
  clearCaches(cwd);
  rmSync(join(cwd, '.coverage-bench', STATS_FILE), { force: true });
  const [command, prefix] = pm(project);
  const exec = project.packageManager === 'yarn' ? ['vitest'] : ['exec', 'vitest'];
  const args = [...prefix, ...exec, 'run', '--config', BENCH_CONFIG, ...project.vitestArgs];
  const start = performance.now();
  const result = spawnSync(command, args, {
    cwd,
    encoding: 'utf8',
    env: { ...process.env, OXC_BENCH_MODE: mode, CI: '1', FORCE_COLOR: '0' },
    maxBuffer: 256 * 1024 * 1024,
  });
  const wall = (performance.now() - start) / 1000;
  const output = stripAnsi(`${result.stdout}\n${result.stderr}`);
  const files = output.match(/Test Files\s+(?:\d+ failed \| )?(\d+) passed/);
  const failed = output.match(/Test Files\s+(\d+) failed/);
  return {
    wall,
    ...readStats(cwd),
    testFiles: files ? Number(files[1]) : null,
    failedFiles: failed ? Number(failed[1]) : 0,
    status: result.status,
    tail: output.split('\n').slice(-25).join('\n'),
  };
};

const readTotals = (cwd, mode) => {
  const path = join(cwd, '.coverage-bench', mode, 'coverage-summary.json');
  if (!existsSync(path)) return null;
  const { total } = JSON.parse(readFileSync(path, 'utf8'));
  return Object.fromEntries(METRICS.map((m) => [m, `${total[m].covered}/${total[m].total}`]));
};

// What the coverage data holds beyond the totals: branch entries and their
// paths that no test ran, optional-chain entries, and functions without a name.
const ANONYMOUS = /^\(anonymous_\d+\)$/;
const readDetail = (cwd, mode) => {
  const path = join(cwd, '.coverage-bench', mode, 'coverage-final.json');
  if (!existsSync(path)) return null;
  const detail = { branches: 0, missedPaths: 0, optionalChains: 0, functions: 0, anonymous: 0 };
  for (const file of Object.values(JSON.parse(readFileSync(path, 'utf8')))) {
    for (const [id, branch] of Object.entries(file.branchMap)) {
      detail.branches += 1;
      if (branch.type === 'optional-chain') detail.optionalChains += 1;
      detail.missedPaths += file.b[id].filter((count) => count === 0).length;
    }
    for (const fn of Object.values(file.fnMap)) {
      detail.functions += 1;
      if (ANONYMOUS.test(fn.name)) detail.anonymous += 1;
    }
  }
  return detail;
};

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};

const spread = (values) => ({ median: median(values), min: Math.min(...values), max: Math.max(...values) });

const PHASE_LABELS = {
  istanbul: '`@vitest/coverage-istanbul`',
  [PROVIDER_MODE]: '`oxc-coverage-instrument/vitest-provider`',
  v8: '`@vitest/coverage-v8`',
  [PROVIDER_V8_MODE]: '`oxc-coverage-instrument/vitest-provider/v8`',
};

const providerTables = (results) => {
  const cell = (value) => `${(value.median / 1000).toFixed(2)} s (${(value.min / 1000).toFixed(2)} to ${(value.max / 1000).toFixed(2)})`;
  const seconds = (value) => `${value.median.toFixed(1)} s (${value.min.toFixed(1)} to ${value.max.toFixed(1)})`;
  const lines = [
    '',
    'The custom providers against the providers of Vitest (median, with the lowest and highest run). "Transform" is the transform hook, summed over all files; it includes untested files, which "Merge" also contains. "Merge" is `generateCoverage`: read, merge, convert, and remap the coverage of the run. "Reports" is `generateReports`. "JSON" is the time in `JSON.parse` and `JSON.stringify` during these two steps. "Worker files" is the size of the coverage that the workers wrote:',
    '',
    '| Project | Provider | Transform | Merge | Reports | JSON | Worker files | Wall time |',
    '|:--|:--|--:|--:|--:|--:|--:|--:|',
  ];
  for (const r of results) {
    for (const mode of Object.keys(PHASE_LABELS).filter((name) => r.phases[name])) {
      const { transformMs, generateMs, reportMs, jsonMs, workerBytes } = r.phases[mode];
      const transform = mode === 'istanbul' || mode === PROVIDER_MODE ? cell(transformMs) : 'none';
      lines.push(`| ${r.project.name} | ${PHASE_LABELS[mode]} | ${transform} | ${cell(generateMs)} | ${cell(reportMs)} | ${cell(jsonMs)} | ${(workerBytes.median / 1e6).toFixed(1)} MB | ${seconds(r.wall[mode])} |`);
    }
  }
  lines.push('', 'Coverage totals of the custom providers (covered/total). The Istanbul totals must be equal:', '');
  lines.push('| Project | Metric | Istanbul | Istanbul, custom provider | Equal | V8 | V8, custom provider |');
  lines.push('|:--|:--|--:|--:|:--|--:|--:|');
  for (const r of results) {
    for (const metric of METRICS) {
      const total = (mode) => r.totals[mode]?.[metric] ?? '?';
      const equal = total('istanbul') === total(PROVIDER_MODE) && total(PROVIDER_MODE) !== '?';
      lines.push(`| ${r.project.name} | ${metric} | ${total('istanbul')} | ${total(PROVIDER_MODE)} | ${equal ? 'yes' : 'NO'} | ${total('v8')} | ${PROVIDER_V8_MODE in r.totals ? total(PROVIDER_V8_MODE) : 'no browser support'} |`);
    }
  }
  return lines;
};

const main = () => {
  const args = parseArgs();
  const { projects } = JSON.parse(readFileSync(join(HERE, 'projects.json'), 'utf8'));
  mkdirSync(WORK_DIR, { recursive: true });
  const results = [];

  for (const project of projects.filter((p) => !args.only || args.only.includes(p.name))) {
    process.stderr.write(`\n== ${project.name}\n`);
    const extraModes = providerModes(project, args);
    const modes = [...MODES, ...extraModes];
    const cwd = prepare(project, args.package ? `file:${args.package}` : args.packageVersion, args.vitestVersion);
    writeBenchConfig(project, cwd, writeAdapter(cwd, args.adapter), extraModes.length > 0);
    rmSync(join(cwd, '.coverage-bench'), { recursive: true, force: true });
    const version = vitestVersion(project, cwd);
    const samples = Object.fromEntries(modes.map((mode) => [mode, []]));
    let last = {};
    for (let round = 0; round < args.runs; round++) {
      // Rotate the order so that a warm disk cache does not favour one mode.
      const order = modes.map((_, i) => modes[(i + round) % modes.length]);
      for (const mode of order) {
        const sample = runVitest(project, cwd, mode);
        process.stderr.write(`  ${mode.padEnd(8)} ${sample.wall.toFixed(1)}s (exit ${sample.status})\n`);
        if (sample.testFiles === null) process.stderr.write(sample.tail + '\n');
        samples[mode].push(sample);
        last[mode] = sample;
      }
    }
    const pick = (mode, key) => samples[mode].map((sample) => sample[key]);
    results.push({
      project,
      version,
      wall: Object.fromEntries(
        modes.map((mode) => [mode, spread(pick(mode, 'wall'))]),
      ),
      transformMs: { istanbul: median(pick('istanbul', 'transformMs')), oxc: median(pick(OXC_MODE, 'transformMs')) },
      transformedFiles: median(pick(OXC_MODE, 'transformedFiles')),
      oxcCalls: Math.min(...pick(OXC_MODE, 'oxcCalls'), ...pick(OXC_DEFAULT_MODE, 'oxcCalls')),
      testFiles: last.none.testFiles,
      failedFiles: Object.fromEntries(modes.map((mode) => [mode, Math.max(...pick(mode, 'failedFiles'))])),
      phases: Object.fromEntries(
        ['istanbul', 'v8', ...extraModes].map((mode) => [
          mode,
          Object.fromEntries(['transformMs', 'generateMs', 'reportMs', 'jsonMs', 'workerBytes'].map((key) => [key, spread(pick(mode, key))])),
        ]),
      ),
      steps: Object.fromEntries(
        STEP_MODES.map((mode) => {
          const split = samples[mode].map((sample) => steps(sample));
          return [mode, Object.fromEntries(Object.keys(split[0]).map((key) => [key, median(split.map((s) => s[key]))]))];
        }),
      ),
      totals: Object.fromEntries(['istanbul', OXC_MODE, OXC_DEFAULT_MODE, 'v8', ...extraModes].map((mode) => [mode, readTotals(cwd, mode)])),
      detail: { istanbul: readDetail(cwd, 'istanbul'), [OXC_DEFAULT_MODE]: readDetail(cwd, OXC_DEFAULT_MODE) },
    });
  }

  const sec = (value) => `${value.toFixed(1)} s`;
  const range = (w) => `${sec(w.median)} (${w.min.toFixed(1)} to ${w.max.toFixed(1)})`;
  const lines = [];
  lines.push(
    `Measured on ${os.cpus()[0].model} (${os.cpus().length} cores), ${os.platform()} ${os.release()}, Node.js ${process.version}, ${args.package ? 'a packed branch build of \`oxc-coverage-instrument\`' : `\`oxc-coverage-instrument@${args.packageVersion}\``}${args.adapter ? ` with the adapter \`${args.adapter}\`` : ''}, ${args.runs} cold runs per mode (Vitest caches cleared before each run).`,
  );
  lines.push('');
  lines.push('Time spent in coverage instrumentation (the Istanbul provider\'s transform hook, summed over all files, median):');
  lines.push('');
  lines.push('| Project | Vitest | Files instrumented | Vitest\'s instrumenter | `oxc-coverage-instrument` | Speedup |');
  lines.push('|:--|:--|--:|--:|--:|--:|');
  for (const r of results) {
    lines.push(
      `| [${r.project.name}](${r.project.repository}/tree/${r.project.commit}) | ${r.version} | ${r.transformedFiles} | ${sec(r.transformMs.istanbul / 1000)} | ${sec(r.transformMs.oxc / 1000)} | ${(r.transformMs.istanbul / r.transformMs.oxc).toFixed(1)}x |`,
    );
  }
  lines.push('');
  lines.push('Wall time of `vitest run` (median, with the lowest and highest run):');
  lines.push('');
  lines.push('| Project | Test files | No coverage | Istanbul, Vitest\'s instrumenter | Istanbul, `oxc-coverage-instrument` | V8 |');
  lines.push('|:--|--:|--:|--:|--:|--:|');
  for (const r of results) {
    lines.push(`| ${r.project.name} | ${r.testFiles ?? '?'} | ${range(r.wall.none)} | ${range(r.wall.istanbul)} | ${range(r.wall[OXC_MODE])} | ${range(r.wall.v8)} |`);
  }
  lines.push('');
  lines.push('Steps after the test run, in the main process (median). "Remap" is the source-map remap; for V8 it is the conversion to Istanbul data plus the remap. "Untested files" instruments the included files that no test loaded. "Reports" runs Vitest\'s default reporters (`text`, `html`, `clover`, `json`) and `json-summary`:');
  lines.push('');
  lines.push('| Project | Provider | Read and merge | Remap | Untested files | Reports | Total |');
  lines.push('|:--|:--|--:|--:|--:|--:|--:|');
  const STEP_LABELS = { istanbul: 'Istanbul, Vitest\'s instrumenter', [OXC_MODE]: 'Istanbul, `oxc-coverage-instrument`', v8: 'V8' };
  for (const r of results) {
    for (const mode of STEP_MODES) {
      const s = r.steps[mode];
      const step = (ms) => `${(ms / 1000).toFixed(2)} s`;
      lines.push(`| ${r.project.name} | ${STEP_LABELS[mode]} | ${step(s.readAndMerge)} | ${step(s.remap)} | ${step(s.untested)} | ${step(s.reports)} | ${step(s.total)} |`);
    }
  }
  lines.push('');
  lines.push('What the default profile of `oxc-coverage-instrument` adds to the coverage data, against Vitest\'s instrumenter. "Untested paths" are branch paths that no test ran:');
  lines.push('');
  lines.push('| Project | Branch entries | Untested paths | Optional-chain entries | Functions | Functions without a name | Branches covered |');
  lines.push('|:--|--:|--:|--:|--:|--:|--:|');
  const change = (from, to) => (from === to ? `${to}` : `${from} → ${to}`);
  for (const r of results) {
    const a = r.detail.istanbul;
    const b = r.detail[OXC_DEFAULT_MODE];
    if (!a || !b) continue;
    const pct = (totals) => {
      const [covered, total] = totals.branches.split('/').map(Number);
      return `${((covered / total) * 100).toFixed(1)}%`;
    };
    lines.push(
      `| ${r.project.name} | ${change(a.branches, b.branches)} | ${change(a.missedPaths, b.missedPaths)} | ${change(a.optionalChains, b.optionalChains)} | ${change(a.functions, b.functions)} | ${change(a.anonymous, b.anonymous)} | ${change(pct(r.totals.istanbul), pct(r.totals[OXC_DEFAULT_MODE]))} |`,
    );
  }
  lines.push('');
  lines.push('Coverage totals (covered/total). The two Istanbul columns must be equal:');
  lines.push('');
  lines.push('| Project | Metric | Istanbul, Vitest\'s instrumenter | Istanbul, `oxc-coverage-instrument` | V8 | Equal |');
  lines.push('|:--|:--|--:|--:|--:|:--|');
  let mismatch = false;
  for (const r of results) {
    for (const metric of METRICS) {
      const a = r.totals.istanbul?.[metric] ?? '?';
      const b = r.totals[OXC_MODE]?.[metric] ?? '?';
      const equal = a === b && a !== '?';
      if (!equal) mismatch = true;
      lines.push(`| ${r.project.name} | ${metric} | ${a} | ${b} | ${r.totals.v8?.[metric] ?? '?'} | ${equal ? 'yes' : 'NO'} |`);
    }
  }
  if (args.package) {
    lines.push(...providerTables(results));
    if (lines.some((line) => line.includes('| NO |'))) mismatch = true;
  }
  for (const r of results) {
    const failed = Object.keys(r.failedFiles).filter((mode) => r.failedFiles[mode] > 0);
    if (failed.length) {
      lines.push('');
      lines.push(`${r.project.name}: test files failed in mode ${failed.map((mode) => `${mode} (${r.failedFiles[mode]})`).join(', ')}.`);
    }
    if (r.project.note) {
      lines.push('');
      lines.push(`${r.project.name}: ${r.project.note}`);
    }

  }
  const output = `${lines.join('\n')}\n`;
  process.stdout.write(output);
  if (args.markdown) writeFileSync(args.markdown, output);
  if (mismatch || results.some((r) => r.oxcCalls === 0)) process.exitCode = 1;
};

main();
