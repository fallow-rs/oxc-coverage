// Vitest coverage provider with Istanbul counters.
//
//   coverage: {
//     provider: 'custom',
//     customProviderModule: 'oxc-coverage-instrument/vitest-provider',
//   }
//
// Vitest loads this module in every worker and in the browser. It must not
// load the native binding or a Node.js module when it starts.

import { readCounters, resetCounters } from './counters.mjs';
import { loadProvider } from './load-provider.mjs';

export default {
  startCoverage() {
    resetCounters();
  },

  async takeCoverage(options) {
    const counters = readCounters();
    if (!counters) return undefined;

    const browser = globalThis.__vitest_browser_runner__;
    if (browser) {
      return browser.commands.triggerCommand('__vitest_writeCoverageFile', [counters]);
    }
    const { writeCoverageFile } = await import('./coverage-file.mjs');
    return writeCoverageFile(options?.coverageFilesDirectory, counters);
  },

  async getProvider() {
    const { IstanbulProvider } = await loadProvider(() => import('./istanbul-provider.mjs'));
    return new IstanbulProvider();
  },
};
