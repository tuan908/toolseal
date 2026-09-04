#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
INSTALL_ROOT="${ROOT}/target/release-install"
LOCK="${ROOT}/target/release-check.lock"

cargo test --manifest-path "${ROOT}/Cargo.toml"
cargo fmt --manifest-path "${ROOT}/Cargo.toml" -- --check
cargo clippy --manifest-path "${ROOT}/Cargo.toml" --all-targets -- -D warnings
cargo package --manifest-path "${ROOT}/Cargo.toml" --allow-dirty

rm -rf "${INSTALL_ROOT}"
cargo install --path "${ROOT}" --root "${INSTALL_ROOT}" --force
"${INSTALL_ROOT}/bin/toolseal" --version

rm -f "${LOCK}"
"${INSTALL_ROOT}/bin/toolseal" lock "${ROOT}/examples/catalog.json" --output "${LOCK}"
"${INSTALL_ROOT}/bin/toolseal" verify "${ROOT}/examples/catalog.json" --lock "${LOCK}"

set +e
"${INSTALL_ROOT}/bin/toolseal" verify "${ROOT}/examples/changed-catalog.json" --lock "${LOCK}"
status=$?
set -e
if [[ ${status} -ne 2 ]]; then
  printf 'expected drift exit code 2, got %s\n' "${status}" >&2
  exit 1
fi

printf 'ToolSeal release gate passed.\n'
