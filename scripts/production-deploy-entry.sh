#!/usr/bin/env bash
# Restricted SSH forced-command entrypoint for Marreq production.
set -Eeuo pipefail
umask 077

DEPLOY_SCRIPT="${MARREQ_DEPLOY_SCRIPT:-/home/marreq/Marreq/scripts/deploy-release.sh}"
protocol='^(deploy|rollback)[[:blank:]]+(--dry-run[[:blank:]]+)?(v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))$'
if [[ ! "${SSH_ORIGINAL_COMMAND:-}" =~ $protocol ]]; then
  printf 'Allowed commands: {deploy|rollback} [--dry-run] vX.Y.Z\n' >&2
  exit 2
fi

args=()
if [[ "${BASH_REMATCH[1]}" == rollback ]]; then args+=(--rollback); fi
if [[ -n "${BASH_REMATCH[2]}" ]]; then args+=(--dry-run); fi
exec bash "$DEPLOY_SCRIPT" "${args[@]}" "${BASH_REMATCH[3]}"
