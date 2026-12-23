#!/usr/bin/env bash
# Tests of the check.sh guard against a native N-API artifact that is older than its sources.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CHECK="$ROOT/scripts/check.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
  echo "stale N-API artifact test failed: $1" >&2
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

stale_root="$TMP/stale-napi-root"
stale_napi="$stale_root/crates/oxc_coverage_instrument_napi"
mkdir -p "$stale_root/scripts" "$stale_napi/src" "$stale_root/crates/oxc_coverage_v8/src" \
  "$stale_root/crates/oxc_coverage_reports/src/html" \
  "$stale_root/crates/oxc_coverage_instrument_cli/src" "$TMP/stale-napi-bin"
cp "$CHECK" "$stale_root/scripts/check.sh"
: >"$stale_root/Cargo.toml"
: >"$stale_root/Cargo.lock"
: >"$stale_napi/Cargo.toml"
: >"$stale_napi/build.rs"
: >"$stale_napi/src/lib.rs"
: >"$stale_napi/index.js"
: >"$stale_root/crates/oxc_coverage_v8/src/lib.rs"
: >"$stale_root/crates/oxc_coverage_reports/src/html/base.css"
: >"$stale_root/crates/oxc_coverage_v8/src/.DS_Store"
: >"$stale_root/crates/oxc_coverage_instrument_cli/src/main.rs"
stale_artifact="$stale_napi/coverage-instrument.self-test.node"
: >"$stale_artifact"
find "$stale_root" -type f -exec touch -t 202601010000 {} +
touch -t 202601020000 "$stale_artifact"
# shellcheck disable=SC2016
printf '%s\n' '#!/bin/sh' 'printf "%s\n" "$*" > "$FAKE_NODE_LOG"' >"$TMP/stale-napi-bin/node"
chmod +x "$TMP/stale-napi-bin/node"
run_stale_napi_test() {
  FAKE_NODE_LOG="$TMP/stale-napi-node.log" PATH="$TMP/stale-napi-bin:/usr/bin:/bin" \
    "$stale_root/scripts/check.sh" napi-test >"$1" 2>&1
}
run_stale_napi_test "$TMP/stale-napi-fresh.log"
assert_equal "$(<"$TMP/stale-napi-node.log")" "crates/oxc_coverage_instrument_napi/test.mjs" \
  "napi-test node invocation with a current artifact"
touch -t 202601030000 "$stale_root/crates/oxc_coverage_instrument_cli/src/main.rs" \
  "$stale_root/crates/oxc_coverage_v8/src/.DS_Store"
run_stale_napi_test "$TMP/stale-napi-ignored.log"
for stale_input in crates/oxc_coverage_v8/src/lib.rs crates/oxc_coverage_reports/src/html/base.css \
  crates/oxc_coverage_instrument_napi/build.rs Cargo.lock; do
  touch -t 202601030000 "$stale_root/$stale_input"
  if run_stale_napi_test "$TMP/stale-napi.log"; then
    fail "napi-test accepted an artifact older than $stale_input"
  fi
  assert_contains "$TMP/stale-napi.log" \
    "The native N-API artifact 'crates/oxc_coverage_instrument_napi/coverage-instrument.self-test.node' is older than '$stale_input'."
  assert_contains "$TMP/stale-napi.log" \
    "Run 'npm --prefix crates/oxc_coverage_instrument_napi run build:debug'. If no build writes this artifact, delete it."
  touch -t 202601010000 "$stale_root/$stale_input"
done
rm "$stale_artifact"
if run_stale_napi_test "$TMP/missing-napi.log"; then
  fail "napi-test accepted a missing artifact"
fi
assert_contains "$TMP/missing-napi.log" "A native N-API artifact is missing."

echo "stale N-API artifact tests: PASS"
