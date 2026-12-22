// The hit counters of the instrumented modules in this JavaScript realm.

/** The global that instrumented code registers its coverage on. */
export const COVERAGE_VARIABLE = '__VITEST_COVERAGE__';

/**
 * The counters of every loaded module, without the location maps. The main
 * process has these maps and finds them by path and hash. Integer keys
 * enumerate in ascending order, so an array position identifies a counter.
 */
export function readCounters() {
  const coverage = globalThis[COVERAGE_VARIABLE];
  if (!coverage) return undefined;

  const counters = {};
  for (const path in coverage) {
    const { hash, s, f, b } = coverage[path];
    counters[path] = {
      hash,
      s: Object.values(s),
      f: Object.values(f),
      b: Object.values(b),
    };
  }
  return counters;
}

/** Without isolation, modules and their counters stay from one test file to the next. */
export function resetCounters() {
  const coverage = globalThis[COVERAGE_VARIABLE];
  for (const path in coverage) {
    const { s, f, b } = coverage[path];
    for (const id in s) s[id] = 0;
    for (const id in f) f[id] = 0;
    for (const id in b) b[id].fill(0);
  }
}
