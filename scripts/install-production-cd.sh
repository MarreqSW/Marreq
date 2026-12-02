#!/usr/bin/env bash
# Operator installer for production CD scripts on the Marreq VPS.
# Safe to re-run. Does not overwrite Compose customizations or .env files.
set -euo pipefail
umask 077

REPO_ROOT="${MARREQ_REPO_ROOT:-/home/marreq/Marreq}"
BIN_DIR="${HOME}/bin"
ENTRY="${BIN_DIR}/marreq-deploy-entry"
TOOLBOX_STORE="${MARREQ_DEVOPS_STORE:-$HOME/.local/share/marreq/devops}"
[[ $# -le 1 ]] || { echo 'Usage: install-production-cd.sh [ED25519_PUBLIC_KEY]' >&2; exit 2; }
ACTIONS_PUBKEY="${1:-}"
key_pattern='^ssh-ed25519[[:blank:]]+([A-Za-z0-9+/]+={0,2})([[:blank:]]+[^[:cntrl:]]*)?$'
if [[ -n "$ACTIONS_PUBKEY" ]]; then
  [[ "$ACTIONS_PUBKEY" =~ $key_pattern ]] ||
    { echo 'The deploy key must be one OpenSSH Ed25519 public key.' >&2; exit 2; }
  ACTIONS_PUBKEY="ssh-ed25519 ${BASH_REMATCH[1]}"
  printf '%s\n' "$ACTIONS_PUBKEY" | ssh-keygen -lf /dev/stdin >/dev/null
fi

[[ -d "${REPO_ROOT}/scripts" ]] || {
  echo "error: ${REPO_ROOT}/scripts missing" >&2
  exit 1
}

if ! TOOLBOX=$("$REPO_ROOT/scripts/require-devops.sh" "$REPO_ROOT"); then
  "$REPO_ROOT/scripts/provision-devops.sh" "$REPO_ROOT"
  TOOLBOX=$("$REPO_ROOT/scripts/require-devops.sh" "$REPO_ROOT")
fi

mkdir -p "${BIN_DIR}" "${HOME}/backups/marreq" "${HOME}/backups/logs" "${REPO_ROOT}/releases"
chmod 700 "${HOME}/backups" "${HOME}/backups/marreq" "${HOME}/backups/logs" "${REPO_ROOT}/releases"
touch "${HOME}/.marreq-operations.lock"
chmod 600 "${HOME}/.marreq-operations.lock"

chmod 750 \
  "${REPO_ROOT}/scripts/deploy-release.sh" \
  "${REPO_ROOT}/scripts/deploy_release.py" \
  "${REPO_ROOT}/scripts/production-deploy-entry.sh" \
  "${REPO_ROOT}/scripts/marreq-production-backup.sh" \
  "${REPO_ROOT}/scripts/install-production-backup.sh" \
  "${REPO_ROOT}/scripts/install-production-cd.sh"

{
  printf '#!/usr/bin/env bash\nDEPLOY_SCRIPT=%q\n' "$REPO_ROOT/scripts/deploy-release.sh"
  printf 'export MARREQ_REPO_ROOT=%q MARREQ_DEVOPS_STORE=%q\n' "$REPO_ROOT" "$TOOLBOX_STORE"
  sed -e '1d' -e '/^DEPLOY_SCRIPT=/d' "$REPO_ROOT/scripts/production-deploy-entry.sh"
} | "$TOOLBOX/publish-file.sh" "$ENTRY" 0750

if [[ -n "$ACTIONS_PUBKEY" ]]; then
  # authorized_keys uses its own quoting syntax. Keep its command path simple.
  [[ "$ENTRY" =~ ^/[a-zA-Z0-9_./-]+$ ]] ||
    { echo 'The installed SSH entrypoint path contains unsupported characters.' >&2; exit 2; }
  AUTH="$HOME/.ssh/authorized_keys"
  mkdir -p "$HOME/.ssh"
  chmod 700 "$HOME/.ssh"
  [[ ! -L "$AUTH" && ( ! -e "$AUTH" || ( -f "$AUTH" && -O "$AUTH" ) ) ]] ||
    { echo 'authorized_keys must be a caller-owned regular file.' >&2; exit 1; }
  {
    if [[ -e "$AUTH" ]]; then
      awk '$NF != "github-actions-marreq-production-deploy"' "$AUTH"
    fi
    printf 'command="%s",no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-pty %s github-actions-marreq-production-deploy\n' "$ENTRY" "$ACTIONS_PUBKEY"
  } | "$TOOLBOX/publish-file.sh" "$AUTH" 0600
  echo "Authorized the restricted Actions deploy key."
fi

"${REPO_ROOT}/scripts/install-production-backup.sh"

echo "production CD installer complete"
echo "next: scripts/deploy-release.sh --dry-run v0.2.1"
