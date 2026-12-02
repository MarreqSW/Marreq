#!/usr/bin/env bash
# One-time, operator-run transition of the SSH command and backup timer.
set -Eeuo pipefail
umask 077
[[ $# == 5 ]] || {
  echo 'Usage: install-operations-host.sh TAG DEVOPS_SHA SHA256 ARCHIVE DEVOPS_OPERATIONS_PACKAGE_PY' >&2
  exit 2
}
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
store="${MARREQ_OPERATIONS_HOME:-$HOME/.local/share/marreq/operations}"
root="${MARREQ_REPO_ROOT:-/home/marreq/Marreq}"
bin="$HOME/bin"
[[ "$store" =~ ^/[a-zA-Z0-9_./-]+$ && "$root" =~ ^/[a-zA-Z0-9_./-]+$ &&
   "$bin" =~ ^/[a-zA-Z0-9_./-]+$ && "$3" =~ ^[0-9a-f]{64}$ && ! -L "$store" ]] ||
  { echo 'Expected absolute operations paths and a SHA-256 digest.' >&2; exit 2; }
install -d -m 0700 -- "$store"
mkdir -p -- "$bin"
# Validate and seed in a temporary directory on the same filesystem before
# publishing the stable launcher or replacing the existing entrypoints.
stage=$(mktemp -d -- "$store/.bootstrap-XXXXXX")
trap 'find "$stage" -depth -delete' EXIT
install -m 0700 -- "$here/operations-launcher.py" "$stage/operations-launcher.py"
install -m 0600 -- "$5" "$stage/operations_package.py"
MARREQ_OPERATIONS_HOME="$stage" python3 "$stage/operations-launcher.py" seed "$1" "$2" "$3" "$4"
toolbox="$stage/$3/toolbox"
launch="$store/operations-launcher.py"
if [[ -f "$store/active.json" ]]; then
  cmp "$store/active.json" "$stage/active.json"
  diff -r --no-dereference "$store/$3" "$stage/$3"
else
  [[ ! -e "$store/$3" ]] || diff -r --no-dereference "$store/$3" "$stage/$3"
  [[ -e "$store/$3" ]] || mv -T -- "$stage/$3" "$store/$3"
  toolbox="$store/$3/toolbox"
  "$toolbox/publish-file.sh" "$store/active.json" 0600 < "$stage/active.json"
fi
"$toolbox/publish-file.sh" "$store/operations_package.py" 0600 < "$stage/operations_package.py"
"$toolbox/publish-file.sh" "$launch" 0700 < "$stage/operations-launcher.py"
for entry in marreq-deploy-entry marreq-backup-entry; do
  mode=ssh
  if [[ "$entry" == marreq-backup-entry ]]; then mode=backup; fi
  {
    printf '#!/usr/bin/env bash\n'
    printf 'export MARREQ_REPO_ROOT=%q MARREQ_OPERATIONS_HOME=%q\n' "$root" "$store"
    printf 'exec python3 %q %q\n' "$launch" "$mode"
  } | "$toolbox/publish-file.sh" "$bin/$entry" 0750
done
MARREQ_REPO_ROOT="$root" MARREQ_VERIFIED_TOOLBOX="$store/$3/toolbox" \
  MARREQ_BACKUP_ENTRY="$bin/marreq-backup-entry" \
  bash "$store/$3/product/install-production-backup.sh"
