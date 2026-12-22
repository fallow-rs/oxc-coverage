import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, isAbsolute, join, relative } from 'node:path';

import * as libReport from '@vitest/istanbul-lib-report';

import binding from '../index.js';

const METRICS = ['statements', 'functions', 'branches', 'lines'];
const DEFAULT_WATERMARK = [50, 80];

const hasOnly = (options, supported) =>
  Object.keys(options).every((key) => options[key] === undefined || supported.includes(key));

const isInside = (root, path) => {
  const fromRoot = relative(root, path);
  return !fromRoot.startsWith('..') && !isAbsolute(fromRoot);
};

/** With `file: '-'`, the JavaScript reporters write to the terminal. */
const isInDirectory = (file) => file !== '-' && !isAbsolute(file);

function writeText(run, file, contents) {
  const path = join(run.directory, file);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, contents);
}

/** A native reporter that writes one file. */
const nativeFile = (format, defaultFile, supported) => (run, options) => {
  const { file = defaultFile, projectRoot = run.projectRoot } = options;
  if (!hasOnly(options, supported) || !isInDirectory(file)) return false;
  // The native reports keep an absolute path for a file outside the root.
  if (projectRoot && !run.files.every((path) => isInside(projectRoot, path))) return false;
  writeText(run, file, binding.createReport(run.json, format, { rootDir: projectRoot }));
  return true;
};

/**
 * The native HTML report has one threshold for all metrics. The value is
 * undefined when the watermarks need more than that.
 */
function greenThreshold(watermarks = {}) {
  const [first, ...others] = METRICS.map((metric) => watermarks[metric] ?? DEFAULT_WATERMARK);
  const same = others.every(([low, high]) => low === first[0] && high === first[1]);
  return same && first[0] === DEFAULT_WATERMARK[0] ? first[1] : undefined;
}

function writeHtml(run, options) {
  const threshold = greenThreshold(run.watermarks);
  const supported = binding.supportsHtmlReport() && threshold !== undefined;
  if (!supported || !hasOnly(options, ['subdir'])) return false;
  binding.writeHtmlReport(run.json, join(run.directory, options.subdir ?? ''), {
    rootDir: run.projectRoot,
    greenThreshold: threshold,
  });
  return true;
}

/**
 * Reporters with a native version. Each one returns false when it does not
 * support the options. All other reporters, and the terminal reporters with
 * their colors and column widths, come from `@vitest/istanbul-lib-report`.
 *
 * `html` is one of them: the native report highlights the syntax of each file
 * while it writes, which takes much longer. `native-html` selects it.
 */
const NATIVE_REPORTERS = {
  json(run, options) {
    const { file = 'coverage-final.json' } = options;
    if (!hasOnly(options, ['file']) || !isInDirectory(file)) return false;
    writeText(run, file, run.json);
    return true;
  },
  'json-summary': nativeFile('json-summary', 'coverage-summary.json', ['file']),
  lcovonly: nativeFile('lcov', 'lcov.info', ['file', 'projectRoot']),
  cobertura: nativeFile('cobertura', 'cobertura-coverage.xml', ['file', 'projectRoot']),
  'native-html': writeHtml,
};

/** The reporter of `@vitest/istanbul-lib-report` for a native reporter. */
const FALLBACK_NAMES = { 'native-html': 'html' };

/** `lcov` is `lcovonly` together with an HTML report. */
const separateLcov = ([name, options = {}]) =>
  name === 'lcov'
    ? [
        ['lcovonly', options],
        ['html', { subdir: 'lcov-report' }],
      ]
    : [[name, options]];

/** Write all reports, natively where possible. */
export async function writeReports(coverageMap, { reporters, skipFull, log, ...settings }) {
  let json;
  let context;
  const run = {
    ...settings,
    files: coverageMap.files(),
    get json() {
      return (json ??= JSON.stringify(coverageMap));
    },
  };
  for (const [name, options] of reporters.flatMap(separateLcov)) {
    const native = Object.hasOwn(NATIVE_REPORTERS, name) ? NATIVE_REPORTERS[name] : undefined;
    if (native?.(run, options)) continue;
    if (native) {
      log(`The "${name}" coverage report uses @vitest/istanbul-lib-report for these options.`);
    }
    context ??= libReport.createContext({
      dir: run.directory,
      coverageMap,
      watermarks: run.watermarks,
    });
    const report = await libReport.createAsync(FALLBACK_NAMES[name] ?? name, {
      skipFull,
      projectRoot: run.projectRoot,
      ...options,
    });
    report.execute(context);
  }
}
