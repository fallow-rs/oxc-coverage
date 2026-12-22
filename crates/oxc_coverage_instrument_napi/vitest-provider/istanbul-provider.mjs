import { isCSSRequest } from 'vitest/node';

import { OxcCoverageProvider } from './base-provider.mjs';
import { writeCoverageFile } from './coverage-file.mjs';
import { moduleSourceMap, withoutQuery } from './source-map.mjs';

const UNTESTED_QUERY = 'vitest-uncovered-coverage=true';

const untestedKey = (id) =>
  id.includes(UNTESTED_QUERY) ? new URLSearchParams(id.split('?')[1]).get('cache') : null;

/** Instruments the modules that Vite transforms, and counts in the running code. */
export class IstanbulProvider extends OxcCoverageProvider {
  name = 'oxc-coverage-instrument';
  /** The location maps of each module id in the collector, by Vite environment. */
  #shapes = new Map();
  #untestedShapes = new Map();

  initialize(ctx) {
    super.initialize(ctx);
    for (const project of ctx.projects) {
      if (project.config.experimental?.viteModuleRunner === false) {
        throw new Error(
          'Istanbul counters need Vite to transform the modules, but ' +
            '"experimental.viteModuleRunner" is false. Use ' +
            '"oxc-coverage-instrument/vitest-provider/v8" as the "customProviderModule".',
        );
      }
      if (project.isBrowserEnabled() && project.browser) {
        project.browser.registerCommand('__vitest_writeCoverageFile', (context, counters) =>
          writeCoverageFile(context.project.vitest.coverageProvider.coverageFilesDirectory, counters),
        );
      }
    }
  }

  // A style block of a Vue component has the id of a source file.
  requiresTransform(id) {
    return !isCSSRequest(id) && this.isIncluded(withoutQuery(id));
  }

  onFileTransform(source, id, context) {
    if (!this.requiresTransform(id)) return undefined;

    const untested = untestedKey(id);
    const filename = untested ? withoutQuery(id) : id;
    const code = source
      .replaceAll('_ts_decorate', '/* istanbul ignore next */_ts_decorate')
      .replaceAll(/(if +\(import\.meta\.vitest\))/g, '/* istanbul ignore next */ $1');
    const module = this.collector.instrument(
      code,
      filename,
      moduleSourceMap(context.getCombinedSourcemap(), filename),
    );
    if (untested) this.#untestedShapes.set(untested, module.shape);
    else this.#rememberShape(context.environment, id, module.shape);
    return { code: module.code, map: module.sourceMap };
  }

  #rememberShape(environment, id, shape) {
    let shapes = this.#shapes.get(environment);
    if (!shapes) this.#shapes.set(environment, (shapes = new Map()));
    shapes.set(id, shape);
  }

  // A module from Vitest's file system cache does not go through
  // `onFileTransform`, so Vitest keeps its location maps next to it.
  getModuleCacheData(environment, id) {
    const shape = this.#shapes.get(environment)?.get(id);
    return shape === undefined ? undefined : this.collector.exportShape(shape);
  }

  restoreModuleCacheData(environment, id, data) {
    if (data) this.#rememberShape(environment, id, this.collector.importShape(data));
  }

  async collectTestedFiles() {
    const unknown = new Set();
    await this.readGroups((data) => {
      for (const path of this.collector.addCounters(data)) unknown.add(path);
    });
    if (unknown.size > 0) {
      this.ctx.logger.error(
        'These files ran with code that this process did not instrument. The report does not ' +
          `include them. Clear the Vitest cache and run again.\n${[...unknown].join('\n')}`,
      );
    }
  }

  async collectUntestedFiles(filenames) {
    const transform = this.createUncoveredFileTransformer(this.ctx);
    const run = Date.now();
    let index = 0;
    for (const chunk of this.toSlices(filenames, this.options.processingConcurrency)) {
      await Promise.all(
        chunk.map(async (filename) => {
          // A new key makes sure that Vite transforms the file again.
          const key = `${run}-${index++}`;
          await transform(`${filename}?cache=${key}&${UNTESTED_QUERY}`);
          const shape = this.#untestedShapes.get(key);
          this.#untestedShapes.delete(key);
          if (shape !== undefined) this.collector.addUntested(shape);
        }),
      );
    }
  }

  /**
   * Coverage can start after a test run in watch mode. The cached modules have
   * no counters then, so Vite must transform them again.
   */
  onEnabled() {
    const environments = this.ctx.projects.flatMap((project) => [
      ...Object.values(project.vite.environments),
      ...Object.values(project.browser?.vite.environments ?? {}),
    ]);
    const invalidated = new Set();
    for (const environment of environments) {
      const instrumented = this.#shapes.get(environment);
      for (const [id, node] of environment.moduleGraph.idToModuleMap) {
        if (!instrumented?.has(id)) environment.moduleGraph.invalidateModule(node, invalidated);
      }
    }
  }
}
