import assert from 'node:assert/strict';
import {
  chmodSync,
  copyFileSync,
  mkdtempSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { execFile } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const scratch = mkdtempSync(resolve(tmpdir(), 'oxc-version-sync-'));
const publicVersion = '0.10.1';
const optionalName = '@oxc-coverage-instrument/binding-darwin-arm64';
const optionalPackagePath = `node_modules/${optionalName}`;

const rootManifest = `[workspace]
members = ["crates/*"]

[workspace.dependencies]
oxc_coverage_types = { version = "0.4.2", path = "crates/oxc_coverage_types" }
`;
const napiManifest = `[package]
name = "oxc_coverage_instrument_napi"
version = "0.2.0"
publish = false

[dependencies]
oxc_coverage_types = { workspace = true }
`;

const writeJson = (path, value) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
};

const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'));

const makeFixture = (version = publicVersion) => {
  const root = mkdtempSync(resolve(scratch, 'fixture-'));
  mkdirSync(resolve(root, 'scripts'), { recursive: true });
  copyFileSync(resolve(repo, 'scripts/check-version-sync.sh'), resolve(root, 'scripts/check-version-sync.sh'));
  copyFileSync(resolve(repo, 'scripts/sync-npm-versions.sh'), resolve(root, 'scripts/sync-npm-versions.sh'));
  chmodSync(resolve(root, 'scripts/check-version-sync.sh'), 0o755);
  chmodSync(resolve(root, 'scripts/sync-npm-versions.sh'), 0o755);

  writeFileSync(resolve(root, 'Cargo.toml'), rootManifest);
  mkdirSync(resolve(root, 'crates/oxc_coverage_types'), { recursive: true });
  writeFileSync(
    resolve(root, 'crates/oxc_coverage_types/Cargo.toml'),
    '[package]\nname = "oxc_coverage_types"\nversion = "0.4.2"\n',
  );
  mkdirSync(resolve(root, 'crates/oxc_coverage_instrument'), { recursive: true });
  writeFileSync(
    resolve(root, 'crates/oxc_coverage_instrument/Cargo.toml'),
    `[package]\nname = "oxc_coverage_instrument"\nversion = "${version}"\n`,
  );
  mkdirSync(resolve(root, 'crates/oxc_coverage_instrument_napi'), { recursive: true });
  writeFileSync(
    resolve(root, 'crates/oxc_coverage_instrument_napi/Cargo.toml'),
    napiManifest,
  );
  mkdirSync(resolve(root, '.github/workflows'), { recursive: true });
  writeFileSync(
    resolve(root, '.github/workflows/release-npm.yml'),
    'jobs:\n  publish-crate:\n    steps:\n      - run: cargo publish -p oxc_coverage_types\n'
      + '      - run: cargo publish -p oxc_coverage_instrument\n',
  );

  const optionalDependencies = { [optionalName]: version };
  writeJson(resolve(root, 'crates/oxc_coverage_instrument_napi/package.json'), {
    name: 'oxc-coverage-instrument',
    version,
    optionalDependencies,
  });
  writeJson(resolve(root, 'crates/oxc_coverage_instrument_napi/npm/darwin-arm64/package.json'), {
    name: optionalName,
    version,
  });
  writeJson(resolve(root, 'crates/oxc_coverage_instrument_napi/package-lock.json'), {
    name: 'oxc-coverage-instrument',
    version,
    lockfileVersion: 3,
    packages: {
      '': {
        name: 'oxc-coverage-instrument',
        version,
        optionalDependencies,
      },
      [optionalPackagePath]: {
        version,
        resolved:
          `https://registry.npmjs.org/${optionalName}/-/${optionalName.split('/')[1]}-${version}.tgz`,
        integrity: 'sha512-published-version-integrity',
        cpu: ['arm64'],
        optional: true,
        os: ['darwin'],
      },
    },
  });
  return root;
};

const runCommand = async (file, args, cwd) => {
  try {
    const { stdout, stderr } = await execFileAsync(file, args, { cwd, encoding: 'utf8' });
    return { status: 0, stdout, stderr };
  } catch (error) {
    return {
      status: typeof error.code === 'number' ? error.code : 1,
      stdout: error.stdout ?? '',
      stderr: error.stderr ?? '',
    };
  }
};

const runCheck = (root, expectedVersion = null) => {
  if (expectedVersion !== null) {
    writeFileSync(
      resolve(root, 'crates/oxc_coverage_instrument/Cargo.toml'),
      `[package]\nname = "oxc_coverage_instrument"\nversion = "${expectedVersion}"\n`,
    );
  }
  return runCommand(resolve(root, 'scripts/check-version-sync.sh'), ['--mode=pins'], root);
};

const mutateJson = (root, relativePath, mutate) => {
  const path = resolve(root, relativePath);
  const value = readJson(path);
  mutate(value);
  writeJson(path, value);
};

const expectDriftFailure = async (name, relativePath, mutate, expected) => {
  const root = makeFixture();
  mutateJson(root, relativePath, mutate);
  const result = await runCheck(root);
  assert.notEqual(result.status, 0, `${name} was accepted`);
  assert.match(`${result.stdout}\n${result.stderr}`, expected, name);
};

const expectPinFailure = async (name, relativePath, manifest, expected) => {
  const root = makeFixture();
  writeFileSync(resolve(root, relativePath), manifest);
  const result = await runCheck(root);
  assert.notEqual(result.status, 0, `${name} was accepted`);
  assert.match(result.stderr, expected, name);
};

try {
  const results = await Promise.allSettled([
    runCheck(makeFixture()).then((result) => {
      assert.equal(result.status, 0, 'synchronized fixture must pass');
    }),
    expectPinFailure(
      'stale root pin that a member inherits',
      'Cargo.toml',
      rootManifest.replace('0.4.2', '0.1.0'),
      /Cargo\.toml \[workspace\.dependencies\]: pin 'oxc_coverage_types = "0\.1\.0"' != local oxc_coverage_types version "0\.4\.2"/,
    ),
    expectPinFailure(
      'root entry without a path',
      'Cargo.toml',
      rootManifest.replace(/= \{.*\}/, '= "0.1.0"'),
      /Cargo\.toml \[workspace\.dependencies\]: dep 'oxc_coverage_types' is a workspace crate but has no path/,
    ),
    expectPinFailure(
      'stale literal pin in a target table',
      'crates/oxc_coverage_instrument_napi/Cargo.toml',
      `${napiManifest}
[target.'cfg(unix)'.dependencies]
oxc_coverage_types = { version = "0.1.0", path = "../oxc_coverage_types" }
`,
      /oxc_coverage_instrument_napi: pin 'oxc_coverage_types = "0\.1\.0"'/,
    ),
    expectPinFailure(
      'stale root pin under an alias',
      'Cargo.toml',
      `${rootManifest}types = { package = "oxc_coverage_types", version = "0.1.0", path = "crates/oxc_coverage_types" }\n`,
      /pin 'types = "0\.1\.0"' != local oxc_coverage_types version "0\.4\.2"/,
    ),
    expectPinFailure(
      'root path that only ends in the name of a workspace crate',
      'Cargo.toml',
      rootManifest.replace('crates/oxc_coverage_types', 'missing/oxc_coverage_types'),
      /path 'missing\/oxc_coverage_types' resolves to no workspace crate/,
    ),
    (async () => {
      const root = makeFixture();
      writeFileSync(
        resolve(root, 'Cargo.toml'),
        `${rootManifest}\n[workspace.package]\nversion = "0.4.2"\n`,
      );
      writeFileSync(
        resolve(root, 'crates/oxc_coverage_types/Cargo.toml'),
        '[package]\nname = "oxc_coverage_types"\nversion.workspace = true\n',
      );
      const result = await runCheck(root);
      assert.equal(result.status, 0, `inherited crate version: ${result.stderr}`);
    })(),
    expectDriftFailure(
      'published npm version drift',
      'crates/oxc_coverage_instrument_napi/package.json',
      (manifest) => { manifest.version = '0.10.0'; },
      /published npm package version/,
    ),
    expectDriftFailure(
      'platform package version drift',
      'crates/oxc_coverage_instrument_napi/npm/darwin-arm64/package.json',
      (manifest) => { manifest.version = '0.10.0'; },
      /darwin-arm64.*version/,
    ),
    expectDriftFailure(
      'published npm optional pin drift',
      'crates/oxc_coverage_instrument_napi/package.json',
      (manifest) => { manifest.optionalDependencies[optionalName] = '0.10.0'; },
      /optional dependency.*darwin-arm64/,
    ),
    expectDriftFailure(
      'lockfile top-level version drift',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => { lockfile.version = '0.10.0'; },
      /lockfile top-level version/,
    ),
    expectDriftFailure(
      'lockfile root package version drift',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => { lockfile.packages[''].version = '0.10.0'; },
      /lockfile root package version/,
    ),
    expectDriftFailure(
      'lockfile optional pin drift',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => { lockfile.packages[''].optionalDependencies[optionalName] = '0.10.0'; },
      /lockfile optional dependency.*darwin-arm64/,
    ),
    expectDriftFailure(
      'lockfile missing optional pin',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => { delete lockfile.packages[''].optionalDependencies[optionalName]; },
      /lockfile optional dependency.*darwin-arm64/,
    ),
    expectDriftFailure(
      'lockfile extra optional pin',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => {
        lockfile.packages[''].optionalDependencies[
          '@oxc-coverage-instrument/binding-linux-x64-gnu'
        ] = publicVersion;
      },
      /lockfile optional dependency.*linux-x64-gnu.*absent from package\.json/,
    ),
    expectDriftFailure(
      'lockfile installed optional package version drift',
      'crates/oxc_coverage_instrument_napi/package-lock.json',
      (lockfile) => { lockfile.packages[optionalPackagePath].version = '0.10.0'; },
      /lockfile package.*darwin-arm64.*version/,
    ),
    (async () => {
      const emnapiRoot = makeFixture();
      mutateJson(emnapiRoot, 'crates/oxc_coverage_instrument_napi/package.json', (manifest) => {
        manifest.dependencies = { '@emnapi/core': '2.0.0-beta.3' };
      });
      writeJson(resolve(emnapiRoot, 'crates/oxc_coverage_instrument_napi/npm/wasm32-wasi/package.json'), {
        name: '@oxc-coverage-instrument/binding-wasm32-wasi',
        version: publicVersion,
        dependencies: { '@emnapi/core': '2.0.0-beta.3' },
      });
      assert.equal((await runCheck(emnapiRoot)).status, 0, 'matching WASI emnapi pins must pass');
      mutateJson(emnapiRoot, 'crates/oxc_coverage_instrument_napi/npm/wasm32-wasi/package.json', (manifest) => {
        manifest.dependencies['@emnapi/core'] = '2.0.0-beta.2';
      });
      const emnapiResult = await runCheck(emnapiRoot);
      assert.notEqual(emnapiResult.status, 0, 'WASI emnapi pin drift was accepted');
      assert.match(
        `${emnapiResult.stdout}\n${emnapiResult.stderr}`,
        /wasm32-wasi platform package dependency @emnapi\/core "2\.0\.0-beta\.2"/,
      );
    })(),
    (async () => {
      const syncRoot = makeFixture();
      const syncResult = await runCommand(
        resolve(syncRoot, 'scripts/sync-npm-versions.sh'),
        [publicVersion, '0.10.2'],
        syncRoot,
      );
      assert.equal(syncResult.status, 0, `${syncResult.stdout}\n${syncResult.stderr}`);
      const syncedCheck = await runCheck(syncRoot, '0.10.2');
      assert.equal(syncedCheck.status, 0, `${syncedCheck.stdout}\n${syncedCheck.stderr}`);
      const syncedLock = readJson(
        resolve(syncRoot, 'crates/oxc_coverage_instrument_napi/package-lock.json'),
      );
      assert.equal(syncedLock.packages[optionalPackagePath].version, '0.10.2');
      assert.match(syncedLock.packages[optionalPackagePath].resolved, /0\.10\.2\.tgz$/);
      assert.equal('integrity' in syncedLock.packages[optionalPackagePath], false);
    })(),
  ]);
  const failed = results.find((entry) => entry.status === 'rejected');
  if (failed) throw failed.reason;
  console.log('version sync fixture tests: PASS');
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
