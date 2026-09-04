#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${ROOT}"
LOCK="target/launch-demo/toolseal.lock"

mkdir -p "$(dirname "${LOCK}")"
rm -f "${LOCK}"

run_toolseal() {
  if [[ -n "${TOOLSEAL_BIN:-}" ]]; then
    "${TOOLSEAL_BIN}" "$@"
  else
    cargo run --quiet --manifest-path Cargo.toml -- "$@"
  fi
}

printf '1) Lock the expected MCP capabilities\n\n'
run_toolseal lock examples/catalog.json --output "${LOCK}"
printf '\n2) Verify the unchanged catalog\n\n'
run_toolseal verify examples/catalog.json --lock "${LOCK}"
printf '\n3) Detect capability drift\n\n'
set +e
run_toolseal verify examples/changed-catalog.json --lock "${LOCK}"
status=$?
set -e

if [[ ${status} -ne 2 ]]; then
  printf 'expected drift exit code 2, got %s\n' "${status}" >&2
  exit 1
fi

printf '\nDrift correctly returned exit code 2.\n'
