#!/usr/bin/env bash
# Explicit operator bootstrap for a pin from reviewed Marreq main history.
set -Eeuo pipefail
umask 077
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/devops-toolbox.sh
source "$here/devops-toolbox.sh"
if [[ $# -gt 2 ]]; then
  printf 'Usage: provision-devops.sh [MARREQ_CHECKOUT [REVIEWED_MARREQ_SHA]]\n' >&2
  exit 2
fi
repo=$(realpath -e -- "${1:-$here/..}")
origin=$(git -C "$repo" config --local --get-all remote.origin.url)
case "$origin" in
  https://github.com/MarreqSW/Marreq.git|git@github.com:MarreqSW/Marreq.git) ;;
  *) toolbox_fail 'the Marreq checkout must have the canonical origin'; exit 1 ;;
esac
revision=${2:-$(git -C "$repo" rev-parse HEAD)}
if [[ ! "$revision" =~ ^[a-f0-9]{40}$ ]] ||
    ! git -C "$repo" --no-replace-objects merge-base --is-ancestor "$revision" refs/remotes/origin/main; then
  toolbox_fail 'select a full Marreq SHA reachable from the fetched reviewed origin/main'
  exit 1
fi
pin=$(committed_toolbox_pin "$repo" "$revision")

store="${MARREQ_DEVOPS_STORE:-$HOME/.local/share/marreq/devops}"
[[ "$store" == /* && ! -L "$store" ]] || { toolbox_fail 'expected an absolute private store path'; exit 1; }
mkdir -p -- "$store"
[[ -O "$store" && "$(stat -c %a -- "$store")" == 700 ]] ||
  { toolbox_fail 'the store must be owned by the operator and have mode 0700'; exit 1; }
[[ ! -L "$store/.provision.lock" && ( ! -e "$store/.provision.lock" || -f "$store/.provision.lock" ) ]] ||
  { toolbox_fail 'invalid provisioning lock'; exit 1; }
exec 9>>"$store/.provision.lock"
flock -n 9 || { toolbox_fail 'another toolbox installation is in progress'; exit 75; }

destination="$store/$pin"
if [[ -e "$destination" || -L "$destination" ]]; then
  verify_toolbox_checkout "$destination" "$pin"
  printf 'Verified existing DevOps revision %s\n' "$pin"
  exit 0
fi
stage=$(mktemp -d -- "$store/.stage.XXXXXX")
trap 'if [[ -d "$stage" ]]; then find "$stage" -depth -delete; fi' EXIT
git -C "$stage" init --quiet --template=
git -C "$stage" remote add origin "$DEVOPS_ORIGIN"
git -C "$stage" -c protocol.allow=never -c protocol.https.allow=always   -c http.sslVerify=true fetch --quiet --no-tags --depth=1 origin "$pin"
git -C "$stage" -c core.hooksPath=/dev/null checkout --quiet --detach "$pin"
verify_toolbox_checkout "$stage" "$pin"
mv -T --no-clobber -- "$stage" "$destination"
[[ ! -e "$stage" ]] || { toolbox_fail 'destination appeared during staging'; exit 1; }
printf 'Staged verified DevOps revision %s for Marreq %s\n' "$pin" "$revision"
