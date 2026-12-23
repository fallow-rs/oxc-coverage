// Vitest Istanbul instrumenter adapter for oxc-coverage-instrument.
//
// Implements the istanbul-lib-instrument Instrumenter interface so it can be
// used as a drop-in replacement in @vitest/coverage-istanbul.
//
// Usage in vitest.config.ts:
//
//   import { defineConfig } from 'vitest/config'
//   import { createOxcInstrumenter } from 'oxc-coverage-instrument/vitest'
//
//   export default defineConfig({
//     test: {
//       coverage: {
//         provider: 'istanbul',
//         instrumenter: (options) => createOxcInstrumenter(options),
//       }
//     }
//   })

const { readFileSync } = require('node:fs');
const { createRequire } = require('node:module');
const { join } = require('node:path');
const { instrument } = require('./index.js');

// Filename pattern matching exactly the TypeScript extensions Node recognises:
// .ts, .tsx, .mts, .cts. The narrower form `/\.([mc]ts|tsx?)$/i` is preferred
// over `/\.[mc]?tsx?$/i` because the latter would also match `.mtsx` and
// `.ctsx`, which are not real TypeScript extensions. Used for auto-detect;
// explicit user opt-in/out via the `stripTypescript` option always wins.
const TS_EXTENSION_REGEX = /\.([mc]ts|tsx?)$/i;

// From this version on, `@vitest/coverage-istanbul` keeps the input source maps
// itself and gives them to the remap. Its own instrumenter does not embed them
// (`inputSourceMap: false`). Older versions remap with the embedded map.
const PROVIDER_KEEPS_MAPS = { major: 5, minor: 1 };

// The version of `@vitest/coverage-istanbul` that the project resolves, or
// null when it cannot be found.
function coverageIstanbulVersion() {
  try {
    const projectRequire = createRequire(join(process.cwd(), 'package.json'));
    const manifest = projectRequire.resolve('@vitest/coverage-istanbul/package.json');
    return JSON.parse(readFileSync(manifest, 'utf8')).version;
  } catch {
    return null;
  }
}

// Vitest gives `coverageGlobalScope` to the factory; vite-plugin-istanbul and
// direct callers do not. The embedded map is correct everywhere, only slower,
// so every case that is not certain keeps it.
function defaultEmbedInputSourceMap(options) {
  if (options.coverageGlobalScope === undefined) return true;
  const match = /^(\d+)\.(\d+)\.(\d+)(-)?/.exec(coverageIstanbulVersion() || '');
  if (!match) return true;
  let major = Number(match[1]);
  let minor = Number(match[2]);
  // A prerelease of X.Y.0 comes before X.Y.0 and can lack its changes, so it
  // counts as the minor version before it.
  if (match[4] && Number(match[3]) === 0) {
    if (minor > 0) minor -= 1;
    else {
      major -= 1;
      minor = Infinity;
    }
  }
  const keepsMaps =
    major > PROVIDER_KEEPS_MAPS.major ||
    (major === PROVIDER_KEEPS_MAPS.major && minor >= PROVIDER_KEEPS_MAPS.minor);
  return !keepsMaps;
}

/**
 * Creates an instrumenter that implements the istanbul-lib-instrument
 * Instrumenter interface, backed by oxc-coverage-instrument.
 *
 * When used with Vitest's `coverage.instrumenter` option, the factory receives
 * `InstrumenterOptions` with `coverageVariable` and `ignoreClassMethods`.
 * These are forwarded to the native instrumenter automatically.
 *
 * @param {import('./vitest.d.ts').OxcInstrumenterOptions} [options] Every
 *   option is documented on `OxcInstrumenterOptions` in `vitest.d.ts`.
 * @returns {{ instrumentSync, lastSourceMap, lastFileCoverage }}
 */
function createOxcInstrumenter(options) {
  options = options || {};
  const compat = options.compat;
  if (compat !== undefined && compat !== 'istanbul') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ compat }) must be 'istanbul' or undefined, got ${JSON.stringify(compat)}`,
    );
  }
  const coverageVariable = options.coverageVariable || '__coverage__';
  const ignoreClassMethods = options.ignoreClassMethods || [];
  const reportLogic = options.reportLogic || false;
  // Defaults to true (track), so a bare `|| true` would wrongly coerce an
  // explicit `false` back to `true`. Treat only `undefined` as "use the
  // default" and validate everything else as a strict boolean.
  const trackOptionalChainBranchesRaw = options.trackOptionalChainBranches;
  if (
    trackOptionalChainBranchesRaw !== undefined &&
    typeof trackOptionalChainBranchesRaw !== 'boolean'
  ) {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ trackOptionalChainBranches }) must be a boolean or undefined, got ${typeof options.trackOptionalChainBranches}`,
    );
  }
  const trackOptionalChainBranches = trackOptionalChainBranchesRaw ?? compat !== 'istanbul';
  const functionIdentityOverlay = options.functionIdentityOverlay || false;
  if (typeof functionIdentityOverlay !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ functionIdentityOverlay }) must be a boolean or undefined, got ${typeof options.functionIdentityOverlay}`,
    );
  }
  const nameCallbackArguments = options.nameCallbackArguments || false;
  if (typeof nameCallbackArguments !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ nameCallbackArguments }) must be a boolean or undefined, got ${typeof options.nameCallbackArguments}`,
    );
  }
  const ifConsequentLocation = options.ifConsequentLocation || false;
  if (typeof ifConsequentLocation !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ ifConsequentLocation }) must be a boolean or undefined, got ${typeof options.ifConsequentLocation}`,
    );
  }
  const wallTime = normalizeWallTimeOption(
    options.wallTime,
    'oxc-coverage-instrument: createOxcInstrumenter({ wallTime })',
  );
  // Strictly boolean: a caller passing a string like 'auto' would otherwise be
  // coerced to Boolean('auto') === true, force-stripping every file.
  const stripTypescriptOverride = options.stripTypescript;
  if (stripTypescriptOverride !== undefined && typeof stripTypescriptOverride !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ stripTypescript }) must be a boolean or undefined, got ${typeof stripTypescriptOverride}`,
    );
  }
  const experimentalDecoratorsRaw = options.experimentalDecorators || false;
  if (typeof experimentalDecoratorsRaw !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ experimentalDecorators }) must be a boolean or undefined, got ${typeof options.experimentalDecorators}`,
    );
  }
  const emitDecoratorMetadata = options.emitDecoratorMetadata || false;
  if (typeof emitDecoratorMetadata !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ emitDecoratorMetadata }) must be a boolean or undefined, got ${typeof options.emitDecoratorMetadata}`,
    );
  }
  const strictNullChecks =
    options.strictNullChecks === undefined ? true : options.strictNullChecks;
  if (typeof strictNullChecks !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ strictNullChecks }) must be a boolean or undefined, got ${typeof options.strictNullChecks}`,
    );
  }
  // Auto-promote at the vitest layer: setting emitDecoratorMetadata alone is a
  // tsconfig.json idiom (TypeScript itself silently enables experimentalDecorators
  // in that case). The bare napi `instrument()` rejects the same combination so
  // the underlying Rust DecoratorMode enum stays unrepresentable-invalid; this
  // adapter is the place to mirror tsconfig ergonomics for vitest users.
  const experimentalDecorators = experimentalDecoratorsRaw || emitDecoratorMetadata;
  const embedInputSourceMapOverride = options.embedInputSourceMap;
  if (embedInputSourceMapOverride !== undefined && typeof embedInputSourceMapOverride !== 'boolean') {
    throw new TypeError(
      `oxc-coverage-instrument: createOxcInstrumenter({ embedInputSourceMap }) must be a boolean or undefined, got ${typeof embedInputSourceMapOverride}`,
    );
  }
  const embedInputSourceMap = embedInputSourceMapOverride ?? defaultEmbedInputSourceMap(options);

  // Raw JSON strings from the last instrument call, parsed lazily on first access.
  let _lastCoverageMapJson = null;
  let _lastSourceMapJson = null;
  // Parsed objects, null until actually read via lastFileCoverage()/lastSourceMap().
  let _lastFileCoverage = null;
  let _lastSourceMap = null;
  // Set after each instrumentSync so the next read reparses instead of serving
  // a stale object.
  let _coverageDirty = false;
  let _sourceMapDirty = false;

  function ensureCoverageParsed() {
    if (_coverageDirty && _lastCoverageMapJson !== null) {
      _lastFileCoverage = JSON.parse(_lastCoverageMapJson);
      _coverageDirty = false;
    }
  }

  function ensureSourceMapParsed() {
    if (_sourceMapDirty && _lastSourceMapJson !== null) {
      _lastSourceMap = JSON.parse(_lastSourceMapJson);
      _sourceMapDirty = false;
    }
  }

  return {
    instrumentSync(code, filename, inputSourceMap) {
      const stripTypescript =
        stripTypescriptOverride === undefined
          ? TS_EXTENSION_REGEX.test(filename) && !inputSourceMap
          : stripTypescriptOverride;
      const result = instrument(code, filename, {
        compat,
        coverageVariable,
        sourceMap: true,
        inputSourceMap:
          inputSourceMap && embedInputSourceMap ? JSON.stringify(inputSourceMap) : undefined,
        reportLogic,
        trackOptionalChainBranches,
        ignoreClassMethods,
        stripTypescript,
        experimentalDecorators,
        emitDecoratorMetadata,
        strictNullChecks,
        functionIdentityOverlay,
        nameCallbackArguments,
        ifConsequentLocation,
        wallTime,
      });

      _lastCoverageMapJson = result.coverageMap;
      _lastSourceMapJson = result.sourceMap || null;
      _coverageDirty = true;
      _sourceMapDirty = true;
      // A file with `istanbul ignore file` has no source map. Without this
      // reset, `lastSourceMap()` returns the map of the file before it.
      _lastSourceMap = null;

      // `instrumentSync` of istanbul-lib-instrument returns a string.
      return result.code.toString();
    },

    lastSourceMap() {
      ensureSourceMapParsed();
      return _lastSourceMap;
    },

    lastFileCoverage() {
      ensureCoverageParsed();
      return _lastFileCoverage;
    },

    // Property alias used by vite-plugin-istanbul (vs lastFileCoverage() method used by Vitest)
    get fileCoverage() {
      ensureCoverageParsed();
      return _lastFileCoverage;
    },
  };
}

function normalizeWallTimeOption(value, label) {
  if (value === undefined || value === false) return undefined;
  if (value === true) return true;
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    throw new TypeError(`${label} must be a boolean, { sampleRate?: number }, or undefined`);
  }
  for (const key of Object.keys(value)) {
    if (key !== 'sampleRate') {
      throw new TypeError(`${label} received unknown option "${key}"`);
    }
  }
  if (value.sampleRate !== undefined) {
    if (
      typeof value.sampleRate !== 'number' ||
      !Number.isFinite(value.sampleRate) ||
      value.sampleRate <= 0 ||
      value.sampleRate > 1
    ) {
      throw new TypeError(`${label}.sampleRate must be a finite number in (0, 1]`);
    }
    const stride = Math.round(1 / value.sampleRate);
    if (!Number.isFinite(stride) || stride < 1 || stride > 2147483647) {
      throw new TypeError(`${label}.sampleRate stride must not exceed 2147483647`);
    }
  }
  return value.sampleRate === undefined ? {} : { sampleRate: value.sampleRate };
}

module.exports = { createOxcInstrumenter };
