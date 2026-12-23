import assert from 'node:assert/strict';
import { execFile, spawnSync } from 'node:child_process';
import { cpSync, globSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// The fixture is a copy of the files that `scripts/version.py` reads.
const repo = dirname(dirname(fileURLToPath(import.meta.url)));
const napi = 'crates/oxc_coverage_instrument_napi';
const files = globSync(
  [
    'Cargo.toml',
    'Cargo.lock',
    'README.md',
    '.github/workflows/release-npm.yml',
    'scripts/version.py',
    'crates/*/{Cargo.toml,README.md}',
    'crates/oxc_coverage_types/src/**/*.rs',
    `${napi}/{package,package-lock}.json`,
    `${napi}/npm/*/package.json`,
  ],
  { cwd: repo },
);
const root = mkdtempSync(join(tmpdir(), 'oxc-version-'));
const read = (path) => readFileSync(join(root, path), 'utf8');
const reset = () => {
  for (const file of files) cpSync(join(repo, file), join(root, file));
};
const run = (...args) => {
  const result = spawnSync(join(root, 'scripts/version.py'), args, { encoding: 'utf8' });
  return { status: result.status, output: `${result.stdout}${result.stderr}` };
};

const version = readFileSync(join(repo, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"$/m)[1];
const stale = '0.0.1';
const types = 'oxc_coverage_types';
const extensions = 'fallow_coverage_extensions';
const typesPin = `${types} = { version = "${version}", path = "crates/${types}" }`;
const typesManifest = `crates/${types}/Cargo.toml`;
const v8Manifest = 'crates/oxc_coverage_v8/Cargo.toml';
const inherited = `${types} = { workspace = true }`;
const workflow = '.github/workflows/release-npm.yml';
const lock = `${napi}/package-lock.json`;
const binding = '@oxc-coverage-instrument/binding-darwin-arm64';

const text = (from, to) => (source) => {
  assert.ok(source.includes(from), `the fixture has no ${from}`);
  return source.replace(from, () => to);
};
const json = (mutate) => (source) => {
  const document = JSON.parse(source);
  mutate(document);
  return JSON.stringify(document, null, 2);
};

const drifts = [
  ['Cargo.toml', text(`version = "${version}"\n`, `version = "${stale}"\n`), /workspace version is 0\.0\.1/],
  ['Cargo.toml', text(`version = "${version}"\n`, ''), /no \[workspace\.package\] version/],
  ['Cargo.toml', text(typesPin, typesPin.replace(version, stale)), /oxc_coverage_types has version 0\.0\.1/],
  ['Cargo.toml', text(typesPin, `${types} = { path = "crates/${types}" }`), /oxc_coverage_types has version None/],
  ['Cargo.toml', text(typesPin, `${types} = "${version}"`), /does not have the path of oxc_coverage_types/],
  ['Cargo.toml', text(typesPin, typesPin.replace('crates/', 'missing/')), /does not have the path of oxc_coverage_types/],
  [
    'Cargo.toml',
    text(typesPin, `${typesPin}\ntypes = { package = "${types}", version = "${stale}", path = "crates/${types}" }`),
    /\] types has version 0\.0\.1/,
  ],
  ['Cargo.lock', text(`name = "${types}"\nversion = "${version}"`, `name = "${types}"\nversion = "${stale}"`), /Cargo\.lock has oxc_coverage_types 0\.0\.1/],
  [
    'Cargo.lock',
    text(`name = "${extensions}"\nversion = "${version}"`, `name = "${extensions}"\nversion = "${stale}"`),
    /Cargo\.lock has fallow_coverage_extensions 0\.0\.1/,
  ],
  [
    'Cargo.lock',
    (source) => `${source}\n[[package]]\nname = "${types}-extra"\nversion = "${stale}"\n`,
    /Cargo\.lock has oxc_coverage_types-extra 0\.0\.1/,
  ],
  ['README.md', text('oxc_coverage_instrument = "', 'oxc_coverage_instrument = "9.'), /README\.md shows/],
  [typesManifest, text('version.workspace = true', `version = "${version}"`), /oxc_coverage_types does not have version\.workspace/],
  [v8Manifest, text(inherited, `${types} = "${version}"`), /dependencies must inherit oxc_coverage_types/],
  [v8Manifest, text(inherited, `${types} = { path = "../${types}" }`), /dependencies must inherit oxc_coverage_types/],
  [
    v8Manifest,
    (source) => `${source}\n[target.'cfg(unix)'.dev-dependencies]\n${types} = { version = "${version}", path = "../${types}" }\n`,
    /dev-dependencies must inherit oxc_coverage_types/,
  ],
  [workflow, text(`            ${types}\n`, ''), /oxc_coverage_types is publishable but is not in CRATES/],
  [workflow, text(`            ${types}\n`, `            ${types}\n            oxc_coverage_instrument_cli\n`), /oxc_coverage_instrument_cli is in CRATES/],
  [workflow, text(`            ${types}\n`, `            ${types}\n            extra-crate\n`), /extra-crate is in CRATES/],
  [
    workflow,
    text(`            ${types}\n            oxc_coverage_source_maps\n`, `            oxc_coverage_source_maps\n            ${types}\n`),
    /must list oxc_coverage_types before oxc_coverage_source_maps/,
  ],
  [`${napi}/package.json`, json((manifest) => { manifest.version = stale; }), /  package\.json version is 0\.0\.1/],
  [`${napi}/package.json`, json((manifest) => { manifest.optionalDependencies[binding] = stale; }), /  package\.json optional dependency .*darwin-arm64 is 0\.0\.1/],
  [`${napi}/npm/darwin-arm64/package.json`, json((manifest) => { manifest.version = stale; }), /npm\/darwin-arm64\/package\.json version is 0\.0\.1/],
  [
    `${napi}/npm/darwin-arm64/package.json`,
    json((manifest) => { manifest.optionalDependencies = { [binding]: stale }; }),
    /npm\/darwin-arm64\/package\.json optional dependency .* is 0\.0\.1/,
  ],
  [
    `${napi}/npm/wasm32-wasi/package.json`,
    json((manifest) => { manifest.dependencies['@emnapi/core'] = stale; }),
    /npm\/wasm32-wasi\/package\.json has @emnapi\/core 0\.0\.1/,
  ],
  [lock, json((document) => { document.version = stale; }), /package-lock\.json version is 0\.0\.1/],
  [lock, json((document) => { document.packages[''].version = stale; }), /root package version is 0\.0\.1/],
  [lock, json((document) => { delete document.packages[''].optionalDependencies[binding]; }), /package-lock\.json optional dependency .*darwin-arm64 is None/],
  [lock, json((document) => { document.packages[''].optionalDependencies.extra = version; }), /extra is absent from package\.json/],
  [lock, json((document) => { document.packages[`node_modules/${binding}`].version = stale; }), /package .*darwin-arm64 version is 0\.0\.1/],
  [lock, json((document) => { document.packages[`node_modules/${binding}`].resolved = stale; }), /package .*darwin-arm64 URL is 0\.0\.1/],
];

// Build the archive that `cargo publish` makes of the types crate. Cargo writes the
// inherited values in its Cargo.toml, so take their lines from the root manifest.
const buildArchive = () => {
  const name = `${types}-${version}`;
  const directory = join(root, name);
  cpSync(join(root, `crates/${types}`), directory, { recursive: true });
  const rootLines = read('Cargo.toml').split('\n');
  const manifest = read(typesManifest);
  writeFileSync(join(directory, 'Cargo.toml.orig'), manifest);
  writeFileSync(
    join(directory, 'Cargo.toml'),
    manifest.replace(/^([\w-]+)(?:\.workspace = true| = \{ workspace = true \})$/gm, (_, key) =>
      rootLines.find((line) => line.startsWith(`${key} = `)),
    ),
  );
  writeFileSync(join(directory, 'Cargo.lock'), 'generated');
  writeFileSync(join(directory, '.cargo_vcs_info.json'), '{}');
  const tar = spawnSync('tar', ['-czf', '-', '-C', root, name]);
  assert.equal(tar.status, 0, `${tar.stderr}`);
  rmSync(directory, { recursive: true });
  return tar.stdout;
};

// A local registry gives one response for the types crate and 404 for each other path.
const testUnpublished = async () => {
  let response;
  const server = createServer((request, reply) => {
    const found = request.url === `/crates/${types}/${types}-${version}.crate`;
    reply.writeHead(found ? response.status : 404).end(found ? response.body : '');
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const registry = `http://127.0.0.1:${server.address().port}`;
  const unpublished = (url = registry) =>
    new Promise((done) => {
      execFile(
        join(root, 'scripts/version.py'),
        ['unpublished', `oxc_coverage_transform ${types}`, '--registry', url],
        { encoding: 'utf8', env: { PATH: process.env.PATH } },
        (error, stdout, stderr) => done({ status: error?.code ?? 0, stdout: stdout.trim(), stderr }),
      );
    });

  try {
    for (const status of [403, 404]) {
      response = { status };
      const result = await unpublished();
      assert.equal(result.stdout, `oxc_coverage_transform ${types}`, result.stderr);
      assert.equal(result.status, 0);
    }

    response = { status: 200, body: buildArchive() };
    const equal = await unpublished();
    assert.equal(equal.status, 0, equal.stderr);
    assert.equal(equal.stdout, 'oxc_coverage_transform', 'a published crate was not skipped');

    const source = `crates/${types}/src/lib.rs`;
    const added = `crates/${types}/src/added.rs`;
    const append = (path) => () => writeFileSync(join(root, path), `${read(path)}\n# changed\n`);
    const replaceInRoot = (from, to) => () =>
      writeFileSync(join(root, 'Cargo.toml'), text(from, to)(read('Cargo.toml')));
    for (const [change, difference] of [
      [append(source), 'src/lib.rs'],
      [append(typesManifest), 'Cargo.toml'],
      [() => rmSync(join(root, source)), 'src/lib.rs'],
      [() => writeFileSync(join(root, added), ''), 'src/added.rs'],
      [replaceInRoot('\nserde_json = "1"', '\nserde_json = "1.0.1"'), '[workspace.dependencies] serde_json'],
      [replaceInRoot('\nlicense = "MIT"', '\nlicense = "ISC"'), '[workspace.package] license'],
    ]) {
      change();
      const result = await unpublished();
      assert.notEqual(result.status, 0, `a published crate with another ${difference} was accepted`);
      assert.equal(result.stdout, '');
      assert.match(result.stderr, /Publish from the release commit, or use a new version/);
      assert.ok(result.stderr.trim().endsWith(`${types}: ${difference}`), result.stderr);
      rmSync(join(root, added), { force: true });
      reset();
    }

    response = { status: 500 };
    assert.notEqual((await unpublished()).status, 0, 'a registry error was accepted');
    response = { status: 200, body: 'no archive' };
    assert.notEqual((await unpublished()).status, 0, 'a damaged archive was accepted');
  } finally {
    await new Promise((done) => server.close(done));
  }
  assert.notEqual((await unpublished()).status, 0, 'a refused connection was accepted');
};

try {
  reset();
  assert.equal(run('check').status, 0, run('check').output);
  assert.equal(run('check', '--tag', `v${version}`).status, 0);
  for (const tag of [`v${stale}`, version, `refs/heads/v${version}`, `v${version}-rc.1`]) {
    const { status, output } = run('check', '--tag', tag);
    assert.notEqual(status, 0, `the tag ${tag} was accepted`);
    assert.match(output, /the release tag is/);
  }

  for (const [path, mutate, expected] of drifts) {
    writeFileSync(join(root, path), mutate(read(path)));
    const { status, output } = run('check');
    assert.notEqual(status, 0, `drift was accepted: ${expected}`);
    assert.match(output, expected);
    reset();
  }

  writeFileSync(
    join(root, v8Manifest),
    `${read(v8Manifest)}\n[target.'cfg(unix)'.dev-dependencies]\n${types} = { path = "../${types}" }\n`,
  );
  assert.equal(run('check').status, 0, 'a dev-dependency with only a path was rejected');
  reset();

  // `set` runs the check. It removes the hash of the previous tarball, and keeps a valid one.
  const integrityOf = () => JSON.parse(read(lock)).packages[`node_modules/${binding}`].integrity;
  const addIntegrity = json((document) => {
    document.packages[`node_modules/${binding}`].integrity = 'sha512-hash';
  });
  writeFileSync(join(root, lock), addIntegrity(read(lock)));
  assert.equal(run('set', version).status, 0);
  assert.equal(integrityOf(), 'sha512-hash');
  const { status, output } = run('set', '98.76.54');
  assert.equal(status, 0, output);
  assert.equal(integrityOf(), undefined);
  assert.match(read('README.md'), /^oxc_coverage_instrument = "98\.76"$/m);
  assert.equal(run('set', version).status, 0);
  // The lock file is not equal when it had a hash.
  for (const file of files.filter((path) => path !== lock)) {
    assert.equal(read(file), readFileSync(join(repo, file), 'utf8'), `${file} did not round-trip`);
  }

  for (const [invalid, expected] of [
    ['98.76.54-rc.1', /is a prerelease: the release workflow has no npm distribution tag/],
    ['0.023.0', /is not MAJOR\.MINOR\.PATCH/],
    ['1.2', /is not MAJOR\.MINOR\.PATCH/],
    [`v${version}`, /is not MAJOR\.MINOR\.PATCH/],
  ]) {
    const before = files.map(read);
    const result = run('set', invalid);
    assert.notEqual(result.status, 0, `set accepted ${invalid}`);
    assert.match(result.output, expected);
    assert.deepEqual(files.map(read), before, `set wrote ${invalid}`);
    writeFileSync(join(root, 'Cargo.toml'), read('Cargo.toml').replaceAll(`"${version}"`, `"${invalid}"`));
    assert.match(run('check').output, expected);
    reset();
  }
  assert.match(run('check', '--tag', `v${version}-rc.1`).output, /is a prerelease/);

  await testUnpublished();
  console.log('version script tests: PASS');
} finally {
  rmSync(root, { recursive: true, force: true });
}
