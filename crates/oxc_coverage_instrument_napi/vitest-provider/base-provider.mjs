import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { styleText } from 'node:util';

import * as libCoverage from '@vitest/istanbul-lib-coverage';
import { BaseCoverageProvider } from 'vitest/node';

import binding from '../index.js';
import { COVERAGE_VARIABLE } from './counters.mjs';
import { writeReports } from './reports.mjs';

const { version: PACKAGE_VERSION } = createRequire(import.meta.url)('../package.json');
const MINIMUM_VITEST = [5, 1];

export const slash = (path) => path.replaceAll('\\', '/');

function assertVitestVersion(version) {
  const [major, minor] = version.split('.').map(Number);
  const [minMajor, minMinor] = MINIMUM_VITEST;
  if (major > minMajor || (major === minMajor && minor >= minMinor)) return;
  throw new Error(
    `The coverage provider of oxc-coverage-instrument needs Vitest ${MINIMUM_VITEST.join('.')} ` +
      `or later, but this is Vitest ${version}.`,
  );
}

/**
 * The part that both coverage modes share. Vitest's own base class owns the
 * file selection, the thresholds, and the run lifecycle. The native collector
 * owns the coverage of the run.
 */
export class OxcCoverageProvider extends BaseCoverageProvider {
  collector;

  initialize(ctx) {
    assertVitestVersion(ctx.version);
    // Vitest warns when the versions of a provider and of Vitest differ. This
    // package has its own version numbers.
    this.version = ctx.version;
    this._initialize(ctx);
    // The version is a part of Vitest's key for cached modules, so a new
    // instrumenter does not use the modules of an old one.
    this.version = `${ctx.version}-${PACKAGE_VERSION}`;
    // Workers load the provider by this field.
    this.options.provider = 'custom';
    this.collector = new binding.CoverageCollector({
      coverageVariable: COVERAGE_VARIABLE,
      ignoreClassMethods: this.options.ignoreClassMethods,
    });
  }

  createCoverageMap() {
    return libCoverage.createCoverageMap({});
  }

  /** Give the coverage files of each project and environment to the collector. */
  async readGroups(onData, onGroup) {
    for (const [projectName, environments] of this.coverageFiles) {
      const project = this.ctx.getProjectByName(projectName);
      for (const [environment, files] of Object.entries(environments)) {
        for (const chunk of this.toSlices(
          Object.values(files),
          this.options.processingConcurrency,
        )) {
          const contents = await Promise.all(chunk.map((filename) => readFile(filename)));
          contents.forEach(onData);
        }
        await onGroup?.(project, environment);
        this.collector.finishGroup();
      }
    }
  }

  async generateCoverage({ allTestsRun }) {
    this.collector.reset();
    await this.collectTestedFiles();
    // A partial rerun reports untested files only when it keeps earlier results.
    if (this.options.include != null && (allTestsRun || !this.options.cleanOnRerun)) {
      await this.collectUntestedFiles(await this.getUntestedFiles(this.collector.files()));
      this.collector.finishGroup();
    }
    const files = this.collector.files().filter((filename) => this.isReported(filename));
    return libCoverage.createCoverageMap(JSON.parse(this.collector.finish(files)));
  }

  isReported(filename) {
    if (this.changedFiles && !this.changedFiles.includes(slash(filename))) return false;
    if (this.options.excludeAfterRemap && !this.isIncluded(filename)) return false;
    return existsSync(filename);
  }

  async generateReports(coverageMap, allTestsRun) {
    if (this.hasTerminalReporter(this.options.reporter)) {
      this.ctx.logger.log(
        styleText('blue', ' % ') +
          styleText('dim', 'Coverage report from ') +
          styleText('yellow', this.name),
      );
    }
    await writeReports(coverageMap, {
      reporters: this.options.reporter,
      directory: this.options.reportsDirectory,
      projectRoot: this.ctx.config.root,
      skipFull: this.options.skipFull,
      watermarks: this.options.watermarks,
      log: (message) => this.ctx.logger.log(message),
    });
    if (this.options.thresholds) await this.reportThresholds(coverageMap, allTestsRun);
  }

  /** Vitest calls this only for `coverage.thresholds.autoUpdate`. */
  async parseConfigModule(configFilePath) {
    let magicast;
    try {
      magicast = await import('magicast');
    } catch (error) {
      throw new Error(
        '"coverage.thresholds.autoUpdate" needs magicast. Install it: npm install -D magicast',
        { cause: error },
      );
    }
    const contents = await readFile(configFilePath, 'utf8');
    return magicast.parseModule(`${contents}${this.autoUpdateMarker}`);
  }
}
