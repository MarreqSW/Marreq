#!/usr/bin/env bash
# Resolve the exact operations toolbox without fetching or writing anything.
set -Eeuo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/devops-toolbox.sh
source "$here/devops-toolbox.sh"
[[ $# == 1 ]] || { echo 'Usage: require-devops.sh MARREQ_CHECKOUT' >&2; exit 2; }
repo=$(realpath -e -- "$1")
pin=$(committed_toolbox_pin "$repo" HEAD)
store="${MARREQ_DEVOPS_STORE:-$HOME/.local/share/marreq/devops}"
[[ "$store" == /* && ! -L "$store" ]] ||
  { toolbox_fail 'the version store must be an absolute non-symlink path'; exit 1; }
checkout="$store/$pin"
if [[ ! -e "$checkout" && ! -L "$checkout" ]]; then checkout="$repo/devops"; fi
if ! verify_toolbox_checkout "$checkout" "$pin"; then
  printf 'For the VPS use scripts/provision-devops.sh. For CI or local tooling use git submodule update --init -- devops.\n' >&2
  exit 1
fi
printf '%s\n' "$(realpath -e -- "$checkout/scripts")"
