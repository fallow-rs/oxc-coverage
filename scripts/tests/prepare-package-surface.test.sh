#!/usr/bin/env bash
# Tests of scripts/prepare-package-surface.sh with fake tools: a failure restores each file.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
  echo "prepare-package-surface test failed: $1" >&2
  exit 1
}

assert_contains() {
  local file="$1"
  local expected="$2"
  if ! grep -Fq -- "$expected" "$file"; then
    echo "expected output to contain: $expected" >&2
    sed -n '1,120p' "$file" >&2
    fail "unexpected output"
  fi
}

assert_equal() {
  local actual="$1"
  local expected="$2"
  local context="$3"
  if [ "$actual" != "$expected" ]; then
    echo "expected $context:" >&2
    printf '%s\n' "$expected" >&2
    echo "actual $context:" >&2
    printf '%s\n' "$actual" >&2
    fail "$context differs"
  fi
}

assert_file_equal() {
  local file="$1"
  local expected="$2"
  local context="$3"
  if [ ! -f "$file" ]; then
    fail "$context is missing"
  fi
  assert_equal "$(<"$file")" "$expected" "$context"
}

write_fake_surface_fixture() {
  local napi_dir="$1"
  local bin_dir="$2"
  local file

  mkdir -p \
    "$napi_dir/scripts" \
    "$napi_dir/node_modules/@napi-rs/cli/dist" \
    "$napi_dir/npm/wasm32-wasi" \
    "$napi_dir/npm/wasm32-wasi-singlethreaded" \
    "$bin_dir"
  cp "$ROOT/crates/oxc_coverage_instrument_napi/package.json" "$napi_dir/package.json"
  cp "$ROOT/crates/oxc_coverage_instrument_napi/npm/wasm32-wasi/package.json" \
    "$napi_dir/npm/wasm32-wasi/package.json"
  cp "$ROOT/crates/oxc_coverage_instrument_napi/npm/wasm32-wasi-singlethreaded/package.json" \
    "$napi_dir/npm/wasm32-wasi-singlethreaded/package.json"

  while IFS= read -r file; do
    if [ -d "$ROOT/crates/oxc_coverage_instrument_napi/$file" ]; then
      mkdir -p "$napi_dir/$file"
      printf 'original-root:%s\n' "$file" >"$napi_dir/$file/source"
      continue
    fi
    printf 'original-root:%s\n' "$file" >"$napi_dir/$file"
  done < <(node -e 'for (const file of require(process.argv[1]).files) console.log(file)' "$napi_dir/package.json")
  printf 'original-root:%s\n' 'coverage-instrument.wasm32-wasi.wasm' \
    >"$napi_dir/coverage-instrument.wasm32-wasi.wasm"
  while IFS= read -r file; do
    printf 'original-threaded:%s\n' "$file" >"$napi_dir/npm/wasm32-wasi/$file"
  done < <(node -e 'for (const file of require(process.argv[1]).files) console.log(file)' \
    "$napi_dir/npm/wasm32-wasi/package.json")
  while IFS= read -r file; do
    printf 'original-single:%s\n' "$file" >"$napi_dir/npm/wasm32-wasi-singlethreaded/$file"
  done < <(node -e 'for (const file of require(process.argv[1]).files) console.log(file)' \
    "$napi_dir/npm/wasm32-wasi-singlethreaded/package.json")

  printf '%s\n' \
    "import { writeFileSync } from 'node:fs';" \
    "writeFileSync(new URL('../browser.js', import.meta.url), 'selector\\n');" \
    >"$napi_dir/scripts/patch-browser-loader.mjs"
  : >"$napi_dir/scripts/patch-wasi-browser-shim.mjs"
  printf '%s\n' \
    "import { copyFileSync, readFileSync } from 'node:fs';" \
    "const root = new URL('../', import.meta.url);" \
    "const target = new URL('../npm/wasm32-wasi-singlethreaded/', import.meta.url);" \
    "const manifest = JSON.parse(readFileSync(new URL('package.json', target), 'utf8'));" \
    "for (const file of manifest.files) copyFileSync(new URL(file, root), new URL(file, target));" \
    "if (process.env.FAIL_PREPARE_PACKAGE_SURFACE === '1') process.exit(9);" \
    >"$napi_dir/scripts/prepare-wasi-singlethreaded-package.mjs"
  printf '%s\n' \
    "import { readFileSync } from 'node:fs';" \
    "const target = new URL('../npm/wasm32-wasi-singlethreaded/', import.meta.url);" \
    "const manifest = JSON.parse(readFileSync(new URL('package.json', target), 'utf8'));" \
    "for (const file of manifest.files) {" \
    "  if (!readFileSync(new URL(file, target), 'utf8').startsWith('single:')) process.exit(8);" \
    "}" \
    >"$napi_dir/scripts/validate-wasi-singlethreaded-package.mjs"

  ln -s "$(command -v node)" "$bin_dir/node"
  printf '%s\n' '#!/bin/sh' 'exit 0' >"$bin_dir/npm"
  printf '%s\n' '#!/bin/sh' 'exit 0' >"$bin_dir/cargo"
  # Keep fake-tool variables literal so they expand only when the fake runs.
  # shellcheck disable=SC2016
  printf '%s\n' '#!/bin/sh' \
    'if [ "$1" = "target" ]; then printf "%s\n" wasm32-wasip1-threads wasm32-wasip1; fi' \
    >"$bin_dir/rustup"
  # shellcheck disable=SC2016
  printf '%s\n' '#!/bin/sh' \
    'kind=threaded' \
    'for arg in "$@"; do if [ "$arg" = "wasm32-wasip1" ]; then kind=single; fi; done' \
    'for file in $(node -e '\''for (const file of require(process.argv[1]).files) console.log(file)'\'' "$FAKE_NAPI_DIR/npm/wasm32-wasi/package.json"); do' \
    '  printf "%s:%s\n" "$kind" "$file" > "$FAKE_NAPI_DIR/$file"' \
    'done' \
    'printf "%s:index.js\n" "$kind" > "$FAKE_NAPI_DIR/index.js"' \
    'printf "%s:index.d.ts\n" "$kind" > "$FAKE_NAPI_DIR/index.d.ts"' \
    'printf "%s:browser.js\n" "$kind" > "$FAKE_NAPI_DIR/browser.js"' \
    >"$bin_dir/npx"
  # shellcheck disable=SC2016
  printf '%s\n' '#!/bin/sh' \
    'if [ "${FAIL_RESTORE_TARGET:-}" != "" ] && [ "${RESTORE_FAILURE_MARKER:-}" != "" ] && [ "$#" -eq 2 ] && [ "$1" = "-f" ] && [ "$2" = "$FAIL_RESTORE_TARGET" ] && [ ! -e "$RESTORE_FAILURE_MARKER" ]; then' \
    '  : >"$RESTORE_FAILURE_MARKER"' \
    '  echo "injected restore rm failure: $2" >&2' \
    '  exit 23' \
    'fi' \
    'exec "${REAL_RM:-/bin/rm}" "$@"' \
    >"$bin_dir/rm"
  chmod +x "$bin_dir/npm" "$bin_dir/cargo" "$bin_dir/rustup" "$bin_dir/npx" "$bin_dir/rm"
}

assert_prepared_surface() {
  local napi_dir="$1"
  local file

  assert_file_equal "$napi_dir/index.js" "threaded:index.js" "threaded root index.js"
  assert_file_equal "$napi_dir/index.d.ts" "threaded:index.d.ts" "threaded root index.d.ts"
  assert_file_equal "$napi_dir/browser.js" "selector" "root browser selector"
  while IFS= read -r file; do
    assert_file_equal "$napi_dir/npm/wasm32-wasi/$file" "threaded:$file" "threaded package $file"
  done < <(node -e 'for (const file of require(process.argv[1]).files) console.log(file)' \
    "$napi_dir/npm/wasm32-wasi/package.json")
  while IFS= read -r file; do
    assert_file_equal "$napi_dir/npm/wasm32-wasi-singlethreaded/$file" "single:$file" \
      "single-threaded package $file"
  done < <(node -e 'for (const file of require(process.argv[1]).files) console.log(file)' \
    "$napi_dir/npm/wasm32-wasi-singlethreaded/package.json")
}

fake_napi="$TMP/fake-napi"
fake_surface_bin="$TMP/fake-surface-bin"
fake_prepare="$TMP/prepare-package-surface.sh"
write_fake_surface_fixture "$fake_napi" "$fake_surface_bin"
sed "s#^NAPI_DIR=.*#NAPI_DIR=\"$fake_napi\"#" "$ROOT/scripts/prepare-package-surface.sh" \
  >"$fake_prepare"
chmod +x "$fake_prepare"
cp -R "$fake_napi" "$TMP/fake-napi-prerequisite"
rm -rf "$TMP/fake-napi-prerequisite/node_modules"
sed "s#^NAPI_DIR=.*#NAPI_DIR=\"$TMP/fake-napi-prerequisite\"#" \
  "$ROOT/scripts/prepare-package-surface.sh" >"$TMP/prepare-package-prerequisite.sh"
chmod +x "$TMP/prepare-package-prerequisite.sh"
cp -R "$TMP/fake-napi-prerequisite" "$TMP/fake-napi-prerequisite-before"
if FAKE_NAPI_DIR="$TMP/fake-napi-prerequisite" PATH="$fake_surface_bin:/usr/bin:/bin" \
  "$TMP/prepare-package-prerequisite.sh" >"$TMP/prepare-prerequisite.log" 2>&1; then
  fail "package preparation succeeded without N-API dependencies"
fi
if ! diff -qr "$TMP/fake-napi-prerequisite-before" "$TMP/fake-napi-prerequisite" \
  >"$TMP/prepare-prerequisite.diff"; then
  sed -n '1,120p' "$TMP/prepare-prerequisite.diff" >&2
  fail "package preparation changed destinations before prerequisites passed"
fi
cp -R "$fake_napi" "$TMP/fake-napi-before"
if FAKE_NAPI_DIR="$fake_napi" FAIL_PREPARE_PACKAGE_SURFACE=1 \
  PATH="$fake_surface_bin:/usr/bin:/bin" "$fake_prepare" >"$TMP/prepare-failure.log" 2>&1; then
  fail "package preparation failure injection succeeded"
fi
if ! diff -qr "$TMP/fake-napi-before" "$fake_napi" >"$TMP/prepare-restore.diff"; then
  sed -n '1,120p' "$TMP/prepare-restore.diff" >&2
  fail "package preparation did not restore destinations after failure"
fi
restore_failure_napi="$TMP/fake-napi-restore-failure"
restore_failure_prepare="$TMP/prepare-package-restore-failure.sh"
restore_failure_marker="$TMP/restore-failure.marker"
cp -R "$fake_napi" "$restore_failure_napi"
sed "s#^NAPI_DIR=.*#NAPI_DIR=\"$restore_failure_napi\"#" \
  "$ROOT/scripts/prepare-package-surface.sh" >"$restore_failure_prepare"
chmod +x "$restore_failure_prepare"
cp -R "$restore_failure_napi" "$TMP/fake-napi-restore-failure-before"
if FAKE_NAPI_DIR="$restore_failure_napi" FAIL_PREPARE_PACKAGE_SURFACE=1 \
  FAIL_RESTORE_TARGET="$restore_failure_napi/index.js" \
  RESTORE_FAILURE_MARKER="$restore_failure_marker" PATH="$fake_surface_bin:/usr/bin:/bin" \
  "$restore_failure_prepare" >"$TMP/prepare-restore-failure.log" 2>&1; then
  fail "package preparation succeeded after a restore operation failed"
fi
if [ ! -f "$restore_failure_marker" ]; then
  fail "restore operation failure injection did not run"
fi
assert_contains "$TMP/prepare-restore-failure.log" "injected restore rm failure"
assert_contains \
  "$TMP/prepare-restore-failure.log" \
  "prepare-package-surface: failed to restore original artifacts"
if ! diff -qr "$TMP/fake-napi-restore-failure-before" "$restore_failure_napi" \
  >"$TMP/prepare-restore-failure.diff"; then
  sed -n '1,120p' "$TMP/prepare-restore-failure.diff" >&2
  fail "package preparation stopped restoring after an operation failed"
fi
assert_contains "$TMP/prepare-restore-failure.log" "recovery snapshot retained at "
recovery_snapshot="$(sed -n 's/^prepare-package-surface: recovery snapshot retained at //p' \
  "$TMP/prepare-restore-failure.log")"
if [ ! -d "$recovery_snapshot" ]; then
  fail "package preparation removed the recovery snapshot after restore failure"
fi
rm -rf "$recovery_snapshot"
FAKE_NAPI_DIR="$fake_napi" PATH="$fake_surface_bin:/usr/bin:/bin" \
  "$fake_prepare" >"$TMP/prepare-success.log" 2>&1
assert_prepared_surface "$fake_napi"

echo "prepare-package-surface tests: PASS"
