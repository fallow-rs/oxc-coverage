import { randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/** Write the coverage of one worker. Vitest passes only the filename to the main process. */
export async function writeCoverageFile(directory, coverage) {
  if (!directory) throw new Error('Vitest did not give a directory for the coverage files.');
  const filename = join(directory, `coverage-${randomUUID()}.json`);
  try {
    await writeFile(filename, JSON.stringify(coverage));
  } catch (error) {
    if (existsSync(directory)) throw error;
    throw new Error(
      `The coverage directory "${directory}" was removed during the test run. ` +
        'Do not run two Vitest processes with the same "coverage.reportsDirectory" at the same time.',
      { cause: error },
    );
  }
  return filename;
}
