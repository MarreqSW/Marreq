#!/usr/bin/env bash
# Prepare the committed release and contract tooling for an explicit CI job.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
cd "$root"
packages=()
case ${1:-} in
  release) packages=(-p marreq-release) ;;
  contracts) packages=(-p marreq-contracts) ;;
  all) packages=(-p marreq-release -p marreq-contracts) ;;
  *) echo "Usage: $0 release|contracts|all" >&2; exit 2 ;;
esac
# shellcheck source=scripts/devops-toolbox.sh
source "$root/scripts/devops-toolbox.sh"
pin=$(committed_toolbox_pin "$root" HEAD)
git -c submodule.devops.url="$DEVOPS_ORIGIN" submodule update --init --checkout -- devops
toolbox="$root/devops"
verify_toolbox_checkout "$toolbox" "$pin"
[[ -z $(git -C "$toolbox" status --porcelain --untracked-files=all) ]] ||
  { toolbox_fail "release and contract tooling requires a clean DevOps checkout"; exit 1; }
(
  cd "$toolbox"
  cargo build --locked --target-dir "$toolbox/target" "${packages[@]}"
)
if [[ $1 != release ]]; then
  npm ci --prefix "$toolbox"
  "$toolbox/scripts/install-oasdiff.sh"
fi
if [[ -n ${GITHUB_PATH:-} ]]; then
  printf '%s\n' "$toolbox/target/debug" >> "$GITHUB_PATH"
  {
    printf 'RELEASE_CLI=%s\n' "$toolbox/target/debug/marreq-release"
    printf 'CONTRACT_CLI=%s\n' "$toolbox/target/debug/marreq-contracts"
    printf 'MARREQ_OPENAPI_BUNDLER=%s\n' "$toolbox/scripts/bundle-openapi.mjs"
  } >> "$GITHUB_ENV"
fi
