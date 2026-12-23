import { readFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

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
 * sources relative to the module, and can add a query to them. The module id
 * can also have a query, which is not a part of the file path.
 *
 * The native side needs the original text to find the end of a line and to
 * find `ignore start` and `ignore stop` comments.
 *
 * Vite gives a map without mappings to code that has no position in the
 * original file, such as the module of a file with only types. That map stays
 * empty here. Without a map, the report shows positions of the generated code
 * as positions in the file.
 */
export function moduleSourceMap(map, id) {
  if (typeof map?.mappings !== 'string') return undefined;
  const path = withoutQuery(id);
  if (map.mappings === '') {
    return JSON.stringify({ version: 3, names: [], sources: [path], mappings: '' });
  }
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

/**
 * The source map that the `sourceMappingURL` comment at the end of `code` names, as
 * JSON for the native binding: a data URL, or a file relative to the script at
 * `path`. A child process runs a build output as it is, so Vite has no source map
 * for it. The result is undefined when the script has no usable map.
 */
export async function linkedSourceMap(code, path) {
  const link = code.match(/(?:^|\n)[ \t]*\/\/[#@]\s*sourceMappingURL=(\S+)\s*$/)?.[1];
  if (!link) return undefined;
  try {
    const data = link.match(/^data:application\/json[^,]*;base64,(.*)$/)?.[1];
    if (data) return linkedMapJson(Buffer.from(data, 'base64').toString(), path);
    const mapPath = fileURLToPath(new URL(link, pathToFileURL(path)));
    return linkedMapJson(await readFile(mapPath, 'utf8'), mapPath);
  } catch {
    return undefined;
  }
}

function linkedMapJson(json, path) {
  const map = JSON.parse(json);
  return map.sources.some(Boolean) ? moduleSourceMap(map, path) : undefined;
}
