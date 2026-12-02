#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${BACKEND_ROOT}/.." && pwd)"

failed=()

run_step() {
  local name="$1"
  shift
  if "$@" 2>&1; then
    echo "  ✓ ${name}"
    return 0
  else
    echo "  ✗ ${name}"
    failed+=("${name}")
    return 0
  fi
}

echo "Running checks..."
cd "${REPO_ROOT}"
run_step "cargo fmt" cargo fmt --all -- --check
run_step "cargo clippy" cargo clippy --workspace --locked --all-targets -- -D warnings
run_step "root npm ci" npm ci
run_step "frontend npm ci" npm ci --prefix frontend
run_step "MCP npm ci" npm ci --prefix mcp-server
run_step "stylelint" npx --no-install stylelint "frontend/static/**/*.css" --config .stylelintrc.json
run_step "purgecss" npm run check:unused-css
run_step "npm test" npm test

echo ""
if [[ ${#failed[@]} -eq 0 ]]; then
  echo "OK — all checks passed."
  exit 0
fi

echo "Problems:"
for name in "${failed[@]}"; do
  echo "  - ${name}"
done
exit 1
