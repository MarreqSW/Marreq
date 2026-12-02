#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${BACKEND_ROOT}/.." && pwd)"
cd "${REPO_ROOT}"

log_file=$(mktemp)
trap 'unlink -- "$log_file"' EXIT

echo "Running the Marreq workspace tests..."
status=0
cargo test --workspace --locked "$@" 2>&1 | tee "$log_file" || status=$?
awk '
  /^test result:/ { passed += $4; failed += $6; skipped += $8; suites++ }
  END { printf "\nTest suites: %d | Passed: %d | Failed: %d | Ignored: %d\n",
               suites, passed, failed, skipped }
' "$log_file"
exit "$status"
