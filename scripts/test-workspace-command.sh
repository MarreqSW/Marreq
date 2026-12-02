#!/usr/bin/env bash
set -Eeuo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")"/.. && pwd)"
work=$(mktemp -d)
trap 'find "$work" -depth -delete' EXIT
export EXPECTED_WORKSPACE="$root"
cat > "$work/cargo" <<'MOCK'
#!/usr/bin/env bash
set -Eeuo pipefail
[[ "$PWD" == "$EXPECTED_WORKSPACE" && "$*" == 'test --workspace --locked --jobs 2' ]]
if [[ ${FAIL_TESTS:-} == yes ]]; then
  echo 'test result: FAILED. 1 passed; 3 failed; 0 ignored'
  exit 37
fi
echo 'test result: ok. 2 passed; 0 failed; 1 ignored'
MOCK
chmod +x "$work/cargo"
export PATH="$work:$PATH"
cd "$work"
output=$(bash "$root/marreq-core/scripts/run_ci.sh" tests --jobs 2)
[[ "$output" == *'Passed: 2 | Failed: 0 | Ignored: 1'* ]]
status=0
output=$(FAIL_TESTS=yes bash "$root/marreq-core/scripts/run_ci.sh" tests --jobs 2) || status=$?
[[ "$status" == 37 && "$output" == *'Passed: 1 | Failed: 3 | Ignored: 0'* ]]
