// Vitest coverage provider with V8 coverage.
//
//   coverage: {
//     provider: 'custom',
//     customProviderModule: 'oxc-coverage-instrument/vitest-provider/v8',
//   }
//
// Vitest loads this module in every worker, so it must not load the native
// binding when it starts.

import { randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { readdir, readFile, rm } from 'node:fs/promises';
import inspector from 'node:inspector/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { writeCoverageFile } from './coverage-file.mjs';
import { loadProvider } from './load-provider.mjs';

const EXCLUDED = ['/node_modules/', '/@id/@vitest/', '/@vite/client'];

let session = null;
let subprocessDirectory;

const isUserScript = ({ url }) =>
  url.startsWith('file://') && !EXCLUDED.some((part) => url.includes(part));

// The form that Vitest uses for the keys of `moduleExecutionInfo`.
const modulePath = (url) =>
  fileURLToPath(url)
    .replaceAll('\\', '/')
    .replace(/^[a-z]:\//, (drive) => drive.toUpperCase());

/** Child processes write their own coverage when they stop. Take it one time. */
async function takeSubprocessCoverage() {
  if (!subprocessDirectory || !existsSync(subprocessDirectory)) return [];
  const names = (await readdir(subprocessDirectory)).filter((name) => name.endsWith('.json'));
  const results = await Promise.all(
    names.map(async (name) => {
      const path = join(subprocessDirectory, name);
      const { result } = JSON.parse(await readFile(path, 'utf8'));
      await rm(path);
      return result.filter(isUserScript);
    }),
  );
  return results.flat().map((script) => ({ ...script, startOffset: 0, isExtendedContext: true }));
}

export default {
  async startCoverage({ isolate, autoAttachSubprocess, reportsDirectory }) {
    // Without isolation, one session measures all test files of the worker.
    if (isolate === false && session) return;

    if (autoAttachSubprocess) {
      subprocessDirectory = resolve(reportsDirectory, '.tmp', randomUUID());
      process.env.NODE_V8_COVERAGE = subprocessDirectory;
    }
    session ||= new inspector.Session();
    session.connect();
    await session.post('Profiler.enable');
    await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
  },

  async takeCoverage(options) {
    if (!session) throw new Error('V8 coverage was not started in this worker.');
    const coverage = await session.post('Profiler.takePreciseCoverage');
    const result = coverage.result.filter(isUserScript).map((script) => ({
      url: script.url,
      functions: script.functions,
      startOffset: options?.moduleExecutionInfo?.get(modulePath(script.url))?.startOffset ?? 0,
    }));
    result.push(...(await takeSubprocessCoverage()));
    return writeCoverageFile(options?.coverageFilesDirectory, { result });
  },

  async stopCoverage({ isolate }) {
    if (isolate === false || !session) return;
    await session.post('Profiler.stopPreciseCoverage');
    await session.post('Profiler.disable');
    session.disconnect();
    session = null;
  },

  async getProvider() {
    const { V8Provider } = await loadProvider(() => import('./v8-provider.mjs'));
    return new V8Provider();
  },
};
