#!/usr/bin/env bash
# Resolve the committed operations toolbox for an explicitly advanced command.
set -Eeuo pipefail

die() {
  printf '%s. From %s run: git submodule update --init -- devops\n' "$1" "$repo" >&2
  exit 1
}
[[ $# == 1 ]] || { echo 'Usage: require-devops.sh MARREQ_CHECKOUT' >&2; exit 2; }
repo=$(realpath -e -- "$1")
pin=$(git -C "$repo" ls-tree HEAD -- devops)
read -r mode kind commit path <<< "$pin"
[[ "$mode" == 160000 && "$kind" == commit && "$path" == devops ]] ||
  die 'the deployed Marreq commit has no DevOps gitlink'
[[ -e "$repo/devops/.git" ]] || die 'the operations toolbox is uninitialized'
[[ "$(git -C "$repo/devops" rev-parse --verify HEAD)" == "$commit" ]] ||
  die 'the operations toolbox does not match the deployed Marreq commit'
[[ -z "$(git -C "$repo/devops" status --porcelain --untracked-files=no)" ]] ||
  die 'the operations toolbox has local modifications'
printf '%s\n' "$repo/devops/scripts"
