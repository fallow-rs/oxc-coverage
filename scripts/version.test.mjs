import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, globSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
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
  [
    workflow,
    text(`            ${types}\n            oxc_coverage_source_maps\n`, `            oxc_coverage_source_maps\n            ${types}\n`),
    /must list oxc_coverage_types before oxc_coverage_source_maps/,
  ],
  [`${napi}/package.json`, json((manifest) => { manifest.version = stale; }), /  package\.json version is 0\.0\.1/],
  [`${napi}/package.json`, json((manifest) => { manifest.optionalDependencies[binding] = stale; }), /  package\.json optional dependency .*darwin-arm64 is 0\.0\.1/],
  [`${napi}/npm/darwin-arm64/package.json`, json((manifest) => { manifest.version = stale; }), /npm\/darwin-arm64\/package\.json version is 0\.0\.1/],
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

try {
  reset();
  assert.equal(run('check').status, 0, run('check').output);
  assert.equal(run('check', '--tag', `v${version}`).status, 0);
  for (const tag of [`v${stale}`, version, `refs/heads/v${version}`]) {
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
  const { status, output } = run('set', '98.76.54-rc.1');
  assert.equal(status, 0, output);
  assert.equal(integrityOf(), undefined);
  assert.match(read('README.md'), /^oxc_coverage_instrument = "98\.76"$/m);
  assert.equal(run('set', version).status, 0);
  // The lock file is not equal when it had a hash.
  for (const file of files.filter((path) => path !== lock)) {
    assert.equal(read(file), readFileSync(join(repo, file), 'utf8'), `${file} did not round-trip`);
  }
  assert.notEqual(run('set', `v${version}`).status, 0, 'a tag was accepted as a version');
  console.log('version script tests: PASS');
} finally {
  rmSync(root, { recursive: true, force: true });
}
