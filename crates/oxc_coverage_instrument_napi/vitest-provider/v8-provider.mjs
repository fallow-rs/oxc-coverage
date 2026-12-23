import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

import { OxcCoverageProvider, slash } from './base-provider.mjs';
import { isUnmapped, moduleSourceMap, unmappedSourceMap } from './source-map.mjs';

const THREAD_POOLS = ['threads', 'vmThreads'];

/** Converts the coverage that V8 measures to Istanbul coverage. */
export class V8Provider extends OxcCoverageProvider {
  name = 'oxc-coverage-instrument/v8';

  initialize(ctx) {
    super.initialize(ctx);
    if (this.options.ignoreNode) {
      throw new Error(
        '"coverage.ignoreNode" is not supported by oxc-coverage-instrument/vitest-provider/v8. ' +
          'Use ignore comments or "coverage.ignoreClassMethods".',
      );
    }
    if (ctx.projects.some((project) => project.isBrowserEnabled())) {
      throw new Error(
        'oxc-coverage-instrument/vitest-provider/v8 does not support browser mode. Use ' +
          '"oxc-coverage-instrument/vitest-provider" as the "customProviderModule".',
      );
    }
    // Node.js reads NODE_V8_COVERAGE in a worker thread only when the main
    // thread had it at its start: https://github.com/nodejs/node/issues/46378
    // Nothing uses this directory.
    const usesThreads = ctx.projects.some(({ config }) => THREAD_POOLS.includes(config.pool));
    if (this.options.autoAttachSubprocess && usesThreads) {
      process.env.NODE_V8_COVERAGE = `${this.coverageFilesDirectory}/.unused`;
    }
  }

  async collectTestedFiles() {
    await this.readGroups(
      (data) => this.collector.addV8Coverage(data, (url) => this.#scriptPath(url)),
      (project, environment) => this.#convertScripts(project, environment),
    );
  }

  /** The file of a script, or null when the report does not include it. */
  #scriptPath(url) {
    let path;
    try {
      path = slash(fileURLToPath(url));
    } catch {
      return null;
    }
    return this.isIncluded(path) ? path : null;
  }

  async #convertScripts(project, environment) {
    const scripts = this.collector.v8Scripts().map((script, index) => ({ ...script, index }));
    for (const chunk of this.toSlices(scripts, this.options.processingConcurrency)) {
      await Promise.all(
        chunk.map(async ({ index, path, isExtendedContext }) => {
          const module = await this.#executedCode(path, () =>
            this.transformFile(path, project, environment, !isExtendedContext),
          );
          this.#convert(path, module, ({ code, map }) =>
            this.collector.convertV8Script(index, code, map),
          );
        }),
      );
    }
  }

  async collectUntestedFiles(filenames) {
    const transform = this.createUncoveredFileTransformer(this.ctx);
    for (const chunk of this.toSlices(filenames, this.options.processingConcurrency)) {
      await Promise.all(
        chunk.map(async (path) => {
          const module = await this.#executedCode(path, () => transform(path));
          this.#convert(path, module, ({ code, map }) =>
            this.collector.addUntestedV8(code, path, map),
          );
        }),
      );
    }
  }

  /**
   * The code that V8 runs for a file. When Vite cannot transform the file, this
   * is the file itself. The result is null for a file that a test removed.
   *
   * Generated code without mappings keeps its empty map. Without a map, the
   * report shows positions of the generated code as positions in the file.
   */
  async #executedCode(path, transform) {
    const result = await transform().catch(() => null);
    if (result?.code != null) {
      const { code, map } = result;
      return { code, map: isUnmapped(map) ? unmappedSourceMap(path) : moduleSourceMap(map, path) };
    }
    const code = await readFile(path, 'utf8').catch(() => null);
    return code === null ? null : { code };
  }

  #convert(path, module, convert) {
    if (!module) return;
    try {
      convert(module);
    } catch (error) {
      this.ctx.logger.error(`Failed to parse ${path}. Excluding it from coverage.\n`, error);
    }
  }
}
