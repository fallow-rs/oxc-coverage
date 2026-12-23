#!/usr/bin/env node
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const workflow = readFileSync(`${root}/.github/workflows/release-npm.yml`, 'utf8');
const lines = workflow.split(/\r?\n/);

const findBlock = (parent, key, indent) => {
  const header = `${' '.repeat(indent)}${key}:`;
  const start = lines.findIndex(
    (line, index) => index >= parent.start && index < parent.end && line === header,
  );
  assert.notEqual(start, -1, `release workflow must define ${key}`);

  let end = parent.end;
  for (let index = start + 1; index < parent.end; index += 1) {
    const line = lines[index];
    const trimmed = line.trimStart();
    if (trimmed === '' || trimmed.startsWith('#')) continue;
    if (line.length - trimmed.length <= indent) {
      end = index;
      break;
    }
  }
  return { start: start + 1, end };
};

const textOf = (block) => lines.slice(block.start, block.end).join('\n');
const rootBlock = { start: 0, end: lines.length };
const jobs = findBlock(rootBlock, 'jobs', 0);
const prepublishBlock = findBlock(jobs, 'prepublish', 2);
const prepublish = textOf(prepublishBlock);
const prepublishPermissions = textOf(findBlock(prepublishBlock, 'permissions', 4));
const build = textOf(findBlock(jobs, 'build', 2));
const publishCrate = textOf(findBlock(jobs, 'publish-crate', 2));
const publish = textOf(findBlock(jobs, 'publish', 2));
const versionSyncCommand = '        run: ./scripts/check.sh version-sync';
const packageNpmCiCommand = [
  '        working-directory: crates/oxc_coverage_instrument_napi',
  '        run: npm ci --ignore-scripts',
].join('\n');

const assertReadOnlyPermissions = (text) => {
  const normalized = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .join('\n');
  assert.equal(
    normalized,
    'contents: read',
    'release workflow prepublish permissions must contain only contents: read',
  );
};

const assertPrepublishOrder = (text) => {
  const versionSyncIndex = text.indexOf(versionSyncCommand);
  const packageNpmCiIndex = text.indexOf(packageNpmCiCommand);
  assert.notEqual(versionSyncIndex, -1, 'release workflow must run version-sync');
  assert.notEqual(packageNpmCiIndex, -1, 'release workflow must run package-local npm ci');
  assert.ok(
    versionSyncIndex < packageNpmCiIndex,
    'release workflow must run version-sync before package-local npm ci',
  );
};

assert.match(prepublish, /^\s{4}runs-on: ubuntu-26.04$/m);
assertReadOnlyPermissions(prepublishPermissions);
assert.throws(
  () => assertReadOnlyPermissions('      contents: read\n      id-token: write'),
  /release workflow prepublish permissions must contain only contents: read/,
);
assert.match(prepublish, /uses: actions\/checkout@[a-f0-9]+/);
assert.match(prepublish, /uses: actions\/setup-node@[a-f0-9]+/);
assert.match(prepublish, /^\s{10}node-version: 26\.15\.1$/m);
assert.match(prepublish, /^\s{8}run: test "\$\(npm --version\)" = 11\.21\.3$/m);
assert.match(prepublish, /^\s{8}run: \.\/scripts\/check\.sh version-sync$/m);
assert.match(
  prepublish,
  /working-directory: crates\/oxc_coverage_instrument_napi\n\s+run: npm ci/,
);
assertPrepublishOrder(prepublish);
assert.throws(
  () => assertPrepublishOrder(`${packageNpmCiCommand}\n${versionSyncCommand}`),
  /release workflow must run version-sync before package-local npm ci/,
);
const softStep = /^\s*(?:- )?(?:continue-on-error|if):/m;
const tagRuleStep = [
  '      - name: Require the tag of the workspace version',
  '        env:',
  '          RELEASE_REF: ${{ github.ref }}',
  '        run: ./scripts/version.py check --tag "${RELEASE_REF#refs/tags/}"',
  '',
].join('\n');
assert.ok(
  prepublish.includes(tagRuleStep),
  'release workflow prepublish must fail when the tag is not the workspace version',
);
assert.doesNotMatch(prepublish, softStep, 'each prepublish step must be mandatory');
assert.match(build, /^\s{4}needs: prepublish$/m);
assert.match(publishCrate, /^\s{4}needs: build$/m);
assert.match(publish, /^\s{4}needs: prepare-npm$/m);
const prepare = textOf(findBlock(jobs, 'prepare-npm', 2));
assert.match(prepare, /^\s{4}needs: publish-crate$/m);
assert.doesNotMatch(prepare, /id-token: write|contents: write/);
const assertPublisherIsolation = (text) => {
  assert.match(text, /^\s{4}environment: release$/m);
  assert.doesNotMatch(text, /actions\/checkout@|npm ci|npx napi|npm run/);
  assert.match(text, /sha256sum --check --strict SHA256SUMS/);
  for (const line of text.split('\n').filter((line) => /\bnpm publish\b/.test(line))) {
    assert.match(line, /--ignore-scripts/);
  }
};
assertPublisherIsolation(publish);
assert.throws(() => assertPublisherIsolation(publish.replace(' --provenance --ignore-scripts', ' --provenance')));
assert.throws(() => assertPublisherIsolation(publish + '\n        run: npx napi artifacts'));

const releaseSource = textOf(findBlock(jobs, 'release-source', 2));
assert.match(releaseSource, /git merge-base --is-ancestor/);
assert.match(prepublish, /^\s{4}needs: release-source$/m);

const benchmarkWorkflow = readFileSync(`${root}/.github/workflows/bench.yml`, 'utf8');
const assertSimulationHost = (text) => {
  assert.match(text, /^\s{4}runs-on: ubuntu-24\.04$/m, 'CodSpeed simulation requires Ubuntu 24.04');
};
assert.match(benchmarkWorkflow, /^\s{10}mode: simulation$/m);
assertSimulationHost(benchmarkWorkflow);
assert.throws(() => assertSimulationHost(benchmarkWorkflow.replace('ubuntu-24.04', 'ubuntu-26.04')));

const stripQuotes = (value) => {
  const trimmed = value.trim();
  if (
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
};

const extractRunBlocks = (yamlText) => {
  const rawLines = yamlText.split(/\r?\n/);
  const runs = [];
  let jobDefaultDir = '';
  let inJobDefaultsRun = false;
  let stepDir = '';
  let stepIndent = -1;

  for (let i = 0; i < rawLines.length; i += 1) {
    const line = rawLines[i];
    const trimmed = line.trim();
    if (trimmed === '' || trimmed.startsWith('#')) continue;
    const indent = line.length - line.trimStart().length;

    if (indent === 2 && trimmed.endsWith(':')) {
      jobDefaultDir = '';
      inJobDefaultsRun = false;
      stepDir = '';
      stepIndent = -1;
      continue;
    }

    if (indent === 6 && trimmed === 'run:') {
      inJobDefaultsRun = true;
      continue;
    }
    if (inJobDefaultsRun && indent <= 6) {
      inJobDefaultsRun = false;
    }
    if (inJobDefaultsRun) {
      const match = trimmed.match(/^working-directory:\s*(.+)$/);
      if (match) jobDefaultDir = stripQuotes(match[1]);
      continue;
    }

    if (/^-\s+/.test(trimmed) && indent >= 6) {
      stepDir = '';
      stepIndent = indent;
    } else if (stepIndent !== -1 && indent <= stepIndent) {
      stepDir = '';
      stepIndent = -1;
    }

    const wdMatch = trimmed.match(/^(?:-\s+)?working-directory:\s*(.+)$/);
    if (wdMatch) {
      stepDir = stripQuotes(wdMatch[1]);
      continue;
    }

    const runMatch = trimmed.match(/^(?:-\s+)?run:\s*(.*)$/);
    if (!runMatch) continue;

    const rest = runMatch[1].trim();
    let command = '';
    if (/^[|>][+-]?\d*$/.test(rest)) {
      const isFolded = rest.startsWith('>');
      const baseIndent = indent;
      const blockLines = [];
      let j = i + 1;
      while (j < rawLines.length) {
        const nextLine = rawLines[j];
        const nextTrimmed = nextLine.trim();
        const nextIndent = nextLine.length - nextLine.trimStart().length;
        if (nextTrimmed !== '' && nextIndent <= baseIndent) break;
        blockLines.push(nextTrimmed);
        j += 1;
      }
      i = j - 1;
      command = isFolded
        ? blockLines.filter(Boolean).join(' ')
        : blockLines.join('\n').replace(/\\\n\s*/g, ' ');
    } else {
      command = stripQuotes(rest);
    }

    // Look ahead within the same step for a trailing `working-directory:`.
    let resolvedDir = stepDir || jobDefaultDir;
    if (!stepDir && stepIndent !== -1) {
      for (let k = i + 1; k < rawLines.length; k += 1) {
        const peek = rawLines[k];
        const peekTrimmed = peek.trim();
        if (peekTrimmed === '' || peekTrimmed.startsWith('#')) continue;
        const peekIndent = peek.length - peek.trimStart().length;
        if (peekIndent <= stepIndent) break;
        const trailingWd = peekTrimmed.match(/^working-directory:\s*(.+)$/);
        if (trailingWd) {
          resolvedDir = stripQuotes(trailingWd[1]);
          break;
        }
      }
    }

    runs.push({ cwd: resolvedDir, command });
  }

  return runs;
};

// Return the text before a comment. A hash in quotes does not start a comment.
const withoutComment = (line) => {
  let quote = '';
  for (let index = 0; index < line.length; index += 1) {
    const char = line[index];
    if (quote) {
      if (char === '\\' && quote === '"') index += 1;
      else if (char === quote) quote = '';
    } else if (char === '\\') {
      index += 1;
    } else if (char === '"' || char === "'") {
      quote = char;
    } else if (char === '#' && /^$|[\s;|&()]/.test(line[index - 1] ?? '')) {
      return line.slice(0, index);
    }
  }
  return line;
};

// The lines of a job without comments, step names and line continuations. The
// npm rules read each line, because a matrix value can also hold a command.
const jobLines = (text) =>
  text
    .split('\n')
    .map((line) => withoutComment(line).trim())
    .join('\n')
    .replace(/\\\n/g, ' ')
    .split('\n')
    .filter((line) => line !== '' && !/^(?:- )?name:/.test(line));

// The rules for npm in the release:
// - Each install uses the lock file and runs no lifecycle script.
// - The job that publishes installs nothing.
// - Each npm package gets a provenance statement.
const npmVersionCheck = 'test "$(npm --version)" = 11.21.3';
const strictPackCheck = 'node scripts/npm-pack-surface-check.mjs --require-release-artifacts';
const assertReleaseNpmPolicy = (jobTexts) => {
  for (const [job, text] of Object.entries(jobTexts)) {
    const jobCommands = jobLines(text);
    const installs = jobCommands.filter((line) =>
      /(?:^|\W)npm(?:\W.*)?\s(?:ci|clean-install|i|install|add)(?:\W|$)/.test(line),
    );
    const expected = job === 'publish' ? [] : ['run: npm ci --ignore-scripts'];
    assert.deepEqual(installs, expected, `${job} must have no other npm install`);
    for (const line of jobCommands) {
      assert.doesNotMatch(line, /\bnpm@/, `${job} must use the npm of Node.js`);
      assert.doesNotMatch(line, /\brun:\s*>/, `${job} must not fold a command over lines`);
    }
    if (job !== 'build') {
      assert.doesNotMatch(text, softStep, `each ${job} step must be mandatory`);
      assert.ok(jobCommands.includes(`run: ${npmVersionCheck}`), `${job} must check the npm version`);
    }
  }
  const publishes = jobLines(jobTexts.publish)
    .flatMap((line) => line.split(/\|\||&&|[;|]/))
    .filter((command) => /(?:^|\W)npm(?:\W.*)?\spublish(?:\W|$)/.test(command));
  assert.ok(publishes.length > 0, 'publish must have an npm publish command');
  for (const command of publishes) {
    assert.match(command, /\s--provenance(?:\s|$)/, 'each npm publish must have --provenance');
  }
  assert.ok(
    jobLines(jobTexts['prepare-npm']).includes(`run: ${strictPackCheck}`),
    'prepare-npm must check the release artifacts',
  );
};
const releaseJobs = { prepublish, build, 'prepare-npm': prepare, publish };
assertReleaseNpmPolicy(releaseJobs);
const changeReleaseJob = ([job, from, to]) => {
  const changed = releaseJobs[job].replace(from, () => to);
  assert.notEqual(changed, releaseJobs[job], `${job} has no "${from}"`);
  return { ...releaseJobs, [job]: changed };
};
const publishFlags = ' --provenance --ignore-scripts';
for (const change of [
  ['build', 'npm ci --ignore-scripts', 'npm ci'],
  ['build', 'npm ci --ignore-scripts', 'npm ci --ignore-scripts || npm install'],
  ['build', 'npm ci --ignore-scripts', '|\n          npm --silent \\\n            install'],
  ['build', 'build: npx napi', 'build: npm install && npx napi'],
  ['prepublish', npmVersionCheck, 'npm install -g npm@latest'],
  ['prepare-npm', ' --require-release-artifacts', ''],
  ['prepare-npm', `run: ${strictPackCheck}`, `if: failure()\n        run: ${strictPackCheck}`],
  ['publish', npmVersionCheck, `${npmVersionCheck} && npm install example-package`],
  ['publish', npmVersionCheck, `${npmVersionCheck} && npx --yes npm@latest --version`],
  ['publish', publishFlags, ' --ignore-scripts # --provenance'],
  ['publish', publishFlags, `${publishFlags} || npm publish "$file"`],
  ['publish', npmVersionCheck, '| # Publish the first tarball\n          npm publish first.tgz'],
]) {
  assert.throws(
    () => assertReleaseNpmPolicy(changeReleaseJob(change)),
    `${change[0]} must reject "${change[2]}"`,
  );
}
for (const change of [
  ['build', 'npm ci --ignore-scripts', 'npm ci --ignore-scripts # not npm install'],
  ['publish', publishFlags, ` --tag "#stable"${publishFlags}`],
]) {
  assertReleaseNpmPolicy(changeReleaseJob(change));
}

// Run the two publish steps. A stub of the version script reports one published
// crate, and a stub of cargo can fail for one crate.
const publishRuns = extractRunBlocks(publishCrate).map(({ command }) => command);
const selectSteps = publishRuns.filter((command) => /version\.py unpublished\b/.test(command));
const publishSteps = publishRuns.filter((command) => /\bcargo\s+publish\b/.test(command));
assert.equal(selectSteps.length, 1, 'release workflow must select the crates to publish one time');
assert.equal(publishSteps.length, 1, 'release workflow must have one crates.io publish step');
assert.ok(
  publishRuns.indexOf(selectSteps[0]) < publishRuns.indexOf(publishSteps[0]),
  'release workflow must select the crates before the first publish',
);
assert.match(publishCrate, /^ {8}id: unpublished$/m);
assert.match(publishCrate, /^ {10}UNPUBLISHED: \$\{\{ steps\.unpublished\.outputs\.crates \}\}$/m);
assert.doesNotMatch(publishCrate, softStep, 'each crates.io publish step must be mandatory');

// The folded value has every line up to the next key.
const publishList = publishCrate.match(/^ {10}CRATES: >-\n((?: {11,}.*\n|\n)+)/m)?.[1].trim();
const publishOrder = publishList.split(/\s+/);
for (const crate of publishOrder) {
  const manifest = join(root, 'crates', crate, 'Cargo.toml');
  assert.ok(existsSync(manifest), `CRATES has the unknown crate ${crate}`);
  assert.match(readFileSync(manifest, 'utf8'), /^publish = true$/m, `${crate} is not publishable`);
}

const runPublishSteps = ({ published = '', failing = '', selectFails = false }) => {
  const directory = mkdtempSync(join(tmpdir(), 'oxc-publish-step-'));
  const stub = (path, body) => writeFileSync(join(directory, path), `#!/bin/sh\n${body}`, { mode: 0o755 });
  try {
    mkdirSync(join(directory, 'scripts'));
    stub(
      'scripts/version.py',
      selectFails
        ? 'exit 1\n'
        : `[ "$1" = unpublished ] && [ $# = 2 ] || exit 2
for crate in $2; do [ "$crate" = "${published}" ] || printf '%s ' "$crate"; done
`,
    );
    stub(
      'cargo',
      `echo "$*" >> calls
[ "$3" != "${failing}" ] || { echo "error: crate $3 already exists on crates.io index" >&2; exit 101; }
`,
    );
    const step = (command, env) =>
      spawnSync('bash', ['-c', command], {
        cwd: directory,
        encoding: 'utf8',
        env: { PATH: `${directory}:${process.env.PATH}`, GITHUB_OUTPUT: 'output', ...env },
      }).status;
    writeFileSync(join(directory, 'calls'), '');
    let status = step(selectSteps[0], { CRATES: publishList.replace(/\n\s*/g, ' ') });
    if (status === 0) {
      const output = readFileSync(join(directory, 'output'), 'utf8').match(/^crates=(.*)$/m)[1];
      status = step(publishSteps[0], { UNPUBLISHED: output });
    }
    const calls = readFileSync(join(directory, 'calls'), 'utf8').split('\n').filter(Boolean);
    return { status, calls };
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
};
const publishCalls = (crates) =>
  crates.map((crate) => `publish -p ${crate} --allow-dirty --no-verify`);
const [, secondCrate] = publishOrder;
assert.deepEqual(runPublishSteps({}), { status: 0, calls: publishCalls(publishOrder) });
assert.deepEqual(
  runPublishSteps({ published: secondCrate }),
  { status: 0, calls: publishCalls(publishOrder.filter((crate) => crate !== secondCrate)) },
  'a published crate must get no cargo publish call',
);
const failedPublish = runPublishSteps({ failing: secondCrate });
assert.notEqual(failedPublish.status, 0, 'each publish error must fail the release');
assert.deepEqual(failedPublish.calls, publishCalls(publishOrder.slice(0, 2)));
const failedSelection = runPublishSteps({ selectFails: true });
assert.notEqual(failedSelection.status, 0, 'a failed selection must fail the release');
assert.deepEqual(failedSelection.calls, []);

const cratesDir = join(root, 'crates');
const workspaceCrates = readdirSync(cratesDir, { withFileTypes: true })
  .filter((entry) => entry.isDirectory() && existsSync(join(cratesDir, entry.name, 'Cargo.toml')))
  .map((entry) => entry.name);

const checkProfiles = new Set(
  execFileSync(join(root, 'scripts/check.sh'), ['--list'], { encoding: 'utf8' })
    .split(/\r?\n/)
    .map((line) => line.trim().split(/\s+/)[0])
    .filter(Boolean),
);

for (const document of ['AGENTS.md', 'CONTRIBUTING.md', 'scripts/README.md']) {
  const text = readFileSync(join(root, document), 'utf8');
  for (const [, profile] of text.matchAll(/\.\/scripts\/check\.sh ([a-z][a-z0-9-]*)/g)) {
    assert.ok(checkProfiles.has(profile), `${document} names the unknown profile ${profile}`);
  }
}

// `CI` is the required check of `main`. A job that it does not need cannot
// block a merge.
const ciWorkflow = readFileSync(`${root}/.github/workflows/ci.yml`, 'utf8');
const assertCiNeedsEachJob = (text) => {
  const body = text.slice(text.search(/^jobs:/m)).split('\n').map(withoutComment);
  const keys = body.flatMap((line) => line.match(/^ {2}([^\s:]+):/)?.[1] ?? []);
  const ciOk = body.slice(body.findIndex((line) => line.startsWith('  ci-ok:')) + 1);
  const needs = ciOk.slice(ciOk.findIndex((line) => line.startsWith('    needs:')) + 1);
  const end = needs.findIndex((line) => /^ {0,4}\S/.test(line));
  assert.deepEqual(
    needs.slice(0, end).filter((line) => line.trim()).map((line) => line.trim().replace(/^- /, '')).sort(),
    keys.filter((key) => key !== 'ci-ok').sort(),
    'ci-ok must need each job of ci.yml',
  );
};
assertCiNeedsEachJob(ciWorkflow);
for (const [from, to] of [
  ['      - version-sync\n', ''],
  ['      - version-sync\n', '      # - version-sync\n'],
]) {
  assert.ok(ciWorkflow.includes(from));
  const changed = ciWorkflow.replace(from, to).replace('  version-sync:\n', '  version-sync: # versions\n');
  assert.throws(() => assertCiNeedsEachJob(changed), /ci-ok must need each job/);
}

const collectTestsInRustFile = (filePath, prefix, results) => {
  if (!existsSync(filePath)) return;
  const source = readFileSync(filePath, 'utf8');
  const fileDir = dirname(filePath);
  const modStack = [];
  let braceDepth = 0;
  let pendingTestAttr = false;

  for (const rawLine of source.split(/\r?\n/)) {
    const line = rawLine.replace(/\/\/.*$/, '').trim();
    if (!line) continue;

    if (/^#\[(?:[A-Za-z0-9_]+::)*test(?:\(|\]|$)/.test(line)) {
      pendingTestAttr = true;
    } else if (pendingTestAttr && !line.startsWith('#[') && !/^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\b/.test(line)) {
      pendingTestAttr = false;
    }

    const activePrefix = [...prefix, ...modStack.map((entry) => entry.name)];

    const externalMod = line.match(/^(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z0-9_]+)\s*;/);
    if (externalMod) {
      const modName = externalMod[1];
      const sibling = join(fileDir, `${modName}.rs`);
      const nested = join(fileDir, modName, 'mod.rs');
      if (existsSync(sibling)) {
        collectTestsInRustFile(sibling, [...activePrefix, modName], results);
      } else if (existsSync(nested)) {
        collectTestsInRustFile(nested, [...activePrefix, modName], results);
      }
    }

    const inlineMod = line.match(/^(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z0-9_]+)\s*\{/);
    if (inlineMod) {
      modStack.push({ name: inlineMod[1], depth: braceDepth + 1 });
    }

    if (pendingTestAttr) {
      const fnMatch = line.match(/^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)\s*\(/);
      if (fnMatch) {
        results.add([...activePrefix, fnMatch[1]].join('::'));
        pendingTestAttr = false;
      }
    }

    for (const ch of line) {
      if (ch === '{') braceDepth += 1;
      if (ch === '}') {
        braceDepth = Math.max(0, braceDepth - 1);
        while (modStack.length > 0 && modStack[modStack.length - 1].depth > braceDepth) {
          modStack.pop();
        }
      }
    }
  }
};

const collectTargetTests = (pkg, target) => {
  const pkgDir = join(cratesDir, pkg);
  const results = new Set();
  if (target) {
    const flat = join(pkgDir, 'tests', `${target}.rs`);
    const dirMain = join(pkgDir, 'tests', target, 'main.rs');
    if (existsSync(flat)) collectTestsInRustFile(flat, [], results);
    if (existsSync(dirMain)) collectTestsInRustFile(dirMain, [], results);
    return results;
  }
  for (const rootFile of [join(pkgDir, 'src/lib.rs'), join(pkgDir, 'src/main.rs')]) {
    if (existsSync(rootFile)) collectTestsInRustFile(rootFile, [], results);
  }
  const testsDir = join(pkgDir, 'tests');
  if (existsSync(testsDir)) {
    for (const entry of readdirSync(testsDir, { withFileTypes: true })) {
      if (entry.isFile() && entry.name.endsWith('.rs')) {
        collectTestsInRustFile(join(testsDir, entry.name), [], results);
      } else if (entry.isDirectory() && existsSync(join(testsDir, entry.name, 'main.rs'))) {
        collectTestsInRustFile(join(testsDir, entry.name, 'main.rs'), [], results);
      }
    }
  }
  return results;
};

const checkShPath = resolve(root, 'scripts/check.sh');

const assertWorkflowTestTargetsExist = (workflowName, yamlText) => {
  for (const { cwd, command } of extractRunBlocks(yamlText)) {
    const baseDir = cwd ? resolve(root, cwd) : root;

    for (const match of command.matchAll(
      /\bnode\s+(?:--test\s+)?(?:"([^"]+\.(?:mjs|cjs|js))"|'([^']+\.(?:mjs|cjs|js))'|([A-Za-z0-9_./-]+\.(?:mjs|cjs|js)))(?=$|[\s;|&)])/g,
    )) {
      const script = match[1] ?? match[2] ?? match[3];
      const scriptPath = resolve(baseDir, script);
      assert.ok(
        existsSync(scriptPath),
        `${workflowName} references missing Node script ${script} (resolved to ${scriptPath})`,
      );
    }

    for (const match of command.matchAll(
      /(?:^|[\s;&|()])(?:"((?:\.\.?\/)+scripts\/[^"]+\.(?:sh|py))"|'((?:\.\.?\/)+scripts\/[^']+\.(?:sh|py))'|((?:\.\.?\/)+scripts\/[A-Za-z0-9_./-]+\.(?:sh|py)))(?:\s+([A-Za-z0-9_-]+))?/g,
    )) {
      const script = match[1] ?? match[2] ?? match[3];
      const arg = match[4];
      const scriptPath = resolve(baseDir, script);
      assert.ok(
        existsSync(scriptPath),
        `${workflowName} references missing script ${script} (resolved to ${scriptPath})`,
      );
      if (scriptPath === checkShPath && arg && !arg.startsWith('-')) {
        assert.ok(
          checkProfiles.has(arg),
          `${workflowName} references unknown check.sh profile ${arg}`,
        );
      }
    }

    for (const line of command.split('\n')) {
      if (!/\bcargo\s+test\b/.test(line)) continue;

      const pkgMatch = line.match(/(?:-p|--package)\s+(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_-]+))/);
      const packages = pkgMatch ? [pkgMatch[1] ?? pkgMatch[2] ?? pkgMatch[3]] : workspaceCrates;

      const testTargetMatch = line.match(/--test\s+(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_-]+))/);
      const target = testTargetMatch
        ? (testTargetMatch[1] ?? testTargetMatch[2] ?? testTargetMatch[3])
        : null;
      if (target) {
        const found = packages.some(
          (pkg) =>
            existsSync(join(cratesDir, pkg, 'tests', `${target}.rs`)) ||
            existsSync(join(cratesDir, pkg, 'tests', target, 'main.rs')),
        );
        assert.ok(
          found,
          `${workflowName} references missing cargo test target --test ${target}`,
        );
      }

      const exactMatch =
        line.match(/--exact\s+(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_:]+))/) ||
        line.match(/(?:^|\s)(?:"([A-Za-z0-9_:]+)"|'([A-Za-z0-9_:]+)'|([A-Za-z0-9_:]+))\s+--exact\b/);
      if (exactMatch) {
        const testName = exactMatch[1] ?? exactMatch[2] ?? exactMatch[3];
        const found = packages.some((pkg) => collectTargetTests(pkg, target).has(testName));
        assert.ok(
          found,
          `${workflowName} references missing cargo test --exact ${testName}`,
        );
      }
    }
  }
};

const workflowsDir = join(root, '.github/workflows');
for (const entry of readdirSync(workflowsDir).filter((name) => name.endsWith('.yml'))) {
  assertWorkflowTestTargetsExist(entry, readFileSync(join(workflowsDir, entry), 'utf8'));
}

assertWorkflowTestTargetsExist(
  'synthetic.yml',
  'jobs:\n  t:\n    steps:\n      - run: cargo test -p oxc_coverage_instrument --test instrument -- --exact integration::statement_simple_variable_declaration\n',
);
assert.throws(
  () => assertWorkflowTestTargetsExist('synthetic.yml', 'jobs:\n  t:\n    steps:\n      - run: node scripts/does-not-exist.mjs\n'),
  /missing Node script/,
);
assert.throws(
  () => assertWorkflowTestTargetsExist('synthetic.yml', 'jobs:\n  t:\n    steps:\n      - run: node "scripts/does-not-exist.mjs"\n'),
  /missing Node script/,
);
assert.throws(
  () => assertWorkflowTestTargetsExist('synthetic.yml', 'jobs:\n  t:\n    steps:\n      - run: ./scripts/missing.sh\n'),
  /missing script/,
);
assert.throws(
  () => assertWorkflowTestTargetsExist('synthetic.yml', 'jobs:\n  t:\n    steps:\n      - run: ./scripts/check.sh no-such-profile\n'),
  /unknown check\.sh profile/,
);
assert.throws(
  () =>
    assertWorkflowTestTargetsExist(
      'synthetic.yml',
      'jobs:\n  t:\n    steps:\n      - run: >-\n          cargo test\n          -p oxc_coverage_reports\n          --test missing_target\n',
    ),
  /missing cargo test target/,
);
assert.throws(
  () =>
    assertWorkflowTestTargetsExist(
      'synthetic.yml',
      'jobs:\n  t:\n    steps:\n      - run: cargo test -p oxc_coverage_instrument --test instrument -- --exact typo::statement_simple_variable_declaration\n',
    ),
  /missing cargo test --exact/,
);
assert.throws(
  () =>
    assertWorkflowTestTargetsExist(
      'synthetic.yml',
      'jobs:\n  t:\n    steps:\n      - run: cargo test -p oxc_coverage_instrument --test instrument -- --exact integration::instrument_js\n',
    ),
  /missing cargo test --exact/,
);

console.log('workflow policy tests: PASS');
