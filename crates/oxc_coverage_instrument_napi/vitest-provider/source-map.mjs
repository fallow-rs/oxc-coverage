import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const withoutQuery = (id) => id.split('?')[0];

function readOriginal(path) {
  try {
    return path && readFileSync(path, 'utf8');
  } catch {
    return null;
  }
}

/** The path of a source, which can be a path or a `file:` URL. */
const sourcePath = (directory, source) =>
  source.startsWith('file:') ? fileURLToPath(source) : resolve(directory, withoutQuery(source));

/**
 * The source map of a module as JSON for the native binding. Vite writes the
 * sources relative to the module, and can add a query to them.
 *
 * The native side needs the original text to find the end of a line and to
 * find `ignore start` and `ignore stop` comments.
 */
export function moduleSourceMap(map, path) {
  if (!map?.mappings) return undefined;
  const directory = sourcePath(dirname(path), map.sourceRoot ?? '');
  let sources = (map.sources ?? []).map((source) => source && sourcePath(directory, source));
  // A Vue module can have a map without a source name.
  if (!sources.some(Boolean)) sources = [path];
  return JSON.stringify({
    version: 3,
    names: [],
    sources,
    sourcesContent: sources.map(
      (source, index) => map.sourcesContent?.[index] ?? readOriginal(source),
    ),
    mappings: map.mappings,
  });
}
