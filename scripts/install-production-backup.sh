#!/usr/bin/env bash
# Install the repository-maintained Marreq production backup timer on the VPS.
set -euo pipefail
umask 077

REPO_ROOT="${MARREQ_REPO_ROOT:-/home/marreq/Marreq}"
BACKUP_SCRIPT="${MARREQ_BACKUP_ENTRY:-${REPO_ROOT}/scripts/marreq-production-backup.sh}"
UNIT_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
SERVICE="${UNIT_DIR}/marreq-backup.service"
TIMER="${UNIT_DIR}/marreq-backup.timer"
CRON_MARKER="# marreq-production-backup"
TOOLBOX_STORE="${MARREQ_DEVOPS_STORE:-$HOME/.local/share/marreq/devops}"

[[ -x "${BACKUP_SCRIPT}" || -f "${BACKUP_SCRIPT}" ]] || {
  echo "error: missing ${BACKUP_SCRIPT}" >&2
  exit 1
}
case "${1:-}" in
  ''|--run-now) ;;
  *) echo 'Usage: install-production-backup.sh [--run-now]' >&2; exit 2 ;;
esac
[[ $# -le 1 && "$REPO_ROOT" =~ ^/[A-Za-z0-9_./-]+$ && "$HOME" =~ ^/[A-Za-z0-9_./-]+$ &&
   "$TOOLBOX_STORE" =~ ^/[A-Za-z0-9_./-]+$ && "$UNIT_DIR" == /* ]] || { echo 'Expected simple absolute paths for the managed timer.' >&2; exit 2; }
TOOLBOX=${MARREQ_VERIFIED_TOOLBOX:-}
if [[ -z "$TOOLBOX" ]]; then
  if ! TOOLBOX=$("$REPO_ROOT/scripts/require-devops.sh" "$REPO_ROOT"); then
    "$REPO_ROOT/scripts/provision-devops.sh" "$REPO_ROOT"
    TOOLBOX=$("$REPO_ROOT/scripts/require-devops.sh" "$REPO_ROOT")
  fi
fi
chmod 750 "${BACKUP_SCRIPT}"

mkdir -p "${HOME}/backups/marreq" "${HOME}/backups/logs" "${HOME}/bin"
chmod 700 "${HOME}/backups" "${HOME}/backups/marreq" "${HOME}/backups/logs"

install_systemd_user() {
  mkdir -p "${UNIT_DIR}"
  "$TOOLBOX/publish-file.sh" "$SERVICE" 0644 <<EOF
[Unit]
Description=Marreq routine online production backup
After=docker.service

[Service]
Type=oneshot
Nice=10
IOSchedulingClass=best-effort
IOSchedulingPriority=7
Environment=MARREQ_REPO_ROOT=${REPO_ROOT}
Environment=MARREQ_BACKUP_ROOT=${HOME}/backups/marreq
Environment=MARREQ_OPERATIONS_LOCK=${HOME}/.marreq-operations.lock
Environment=MARREQ_DEVOPS_STORE=${TOOLBOX_STORE}
ExecStart=${BACKUP_SCRIPT}
EOF

  "$TOOLBOX/publish-file.sh" "$TIMER" 0644 <<EOF
[Unit]
Description=Daily Marreq production backup at 03:00

[Timer]
OnCalendar=*-*-* 03:00:00
Persistent=true
RandomizedDelaySec=5m

[Install]
WantedBy=timers.target
EOF

  systemctl --user daemon-reload
  systemctl --user enable --now marreq-backup.timer
  systemctl --user list-timers marreq-backup.timer --no-pager || true
  echo "installed systemd user timer marreq-backup.timer"
}

install_cron() {
  local existing=''
  if ! existing=$(LC_ALL=C crontab -l 2>&1); then
    [[ "$existing" == 'no crontab for '* ]] ||
      { echo 'Unable to read the existing crontab. It was left intact.' >&2; return 1; }
    existing=''
  fi
  {
    printf '%s\n' "$existing" | awk -v marker="$CRON_MARKER" 'NF && substr($0, length($0)-length(marker)+1) != marker'
    printf '0 3 * * * MARREQ_REPO_ROOT=%s MARREQ_DEVOPS_STORE=%s %s %s\n' "$REPO_ROOT" "$TOOLBOX_STORE" "$BACKUP_SCRIPT" "$CRON_MARKER"
  } | crontab -
  echo "installed cron entry for 03:00 local time"
}

if systemctl --user show-environment >/dev/null 2>&1; then
  install_systemd_user
else
  echo "systemd user session unavailable; falling back to cron"
  install_cron
fi

echo "touching shared operations lock"
touch "${HOME}/.marreq-operations.lock"
chmod 600 "${HOME}/.marreq-operations.lock"

if [[ "${1:-}" == "--run-now" ]]; then
  echo "executing first backup"
  "${BACKUP_SCRIPT}"
fi

echo "backup installer complete"
