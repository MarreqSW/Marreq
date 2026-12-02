#!/usr/bin/env bash
# Routine online daily backup for the Marreq production VPS.
#
# This is NOT a coherent pre-migration recovery bundle. Application writes may
# continue while dumps and attachment copies run. For schema changes, stop
# writers and use marreq-backup instead (see docs/developer/database-migrations.md).
set -euo pipefail
umask 077

REPO_ROOT="${MARREQ_REPO_ROOT:-/home/marreq/Marreq}"
BACKUP_ROOT="${MARREQ_BACKUP_ROOT:-/home/marreq/backups/marreq}"
LOCK_PATH="${MARREQ_OPERATIONS_LOCK:-/home/marreq/.marreq-operations.lock}"
COMPOSE_PROJECT="${MARREQ_COMPOSE_PROJECT:-docker}"
COMPOSE_FILES=(
  "${REPO_ROOT}/docker/docker-compose.light.github.yml"
  "${REPO_ROOT}/docker/docker-compose.persistence.yml"
  "${REPO_ROOT}/docker/docker-compose.release.yml"
)
MIN_DISK_MB="${MARREQ_MIN_DISK_MB:-4096}"
KEEP_DAILY="${MARREQ_BACKUP_KEEP_DAILY:-7}"
KEEP_WEEKLY="${MARREQ_BACKUP_KEEP_WEEKLY:-4}"
LOG_DIR="${MARREQ_BACKUP_LOG_DIR:-/home/marreq/backups/logs}"
OFFSITE_CMD="${MARREQ_BACKUP_OFFSITE_CMD:-}"
EXPECTED_CLUSTER="${MARREQ_EXPECTED_PG_CLUSTER_ID:-7690530505020129316}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -n ${MARREQ_VERIFIED_TOOLBOX:-} ]]; then
  TOOLBOX=$MARREQ_VERIFIED_TOOLBOX
else
  TOOLBOX=$("$SCRIPT_DIR/require-devops.sh" "$REPO_ROOT")
fi

mkdir -p "${BACKUP_ROOT}" "${LOG_DIR}"
chmod 700 "${BACKUP_ROOT}" "${LOG_DIR}"

TIMESTAMP="$(date +%Y%m%dT%H%M%S%z)"
STAGING="$(mktemp -d "${BACKUP_ROOT}/.incomplete-${TIMESTAMP}-XXXXXX")"
FINAL="${BACKUP_ROOT}/daily-${TIMESTAMP}"
LOG_FILE="${LOG_DIR}/backup-${TIMESTAMP}.log"
LOCK_FD=9

cleanup() {
  local code=$?
  if [[ -d "${STAGING}" ]]; then
    rm -rf "${STAGING}"
  fi
  if [[ ${code} -ne 0 ]]; then
    echo "backup FAILED at $(date --iso-8601=seconds)" | tee -a "${LOG_FILE}" >&2
  fi
  exit "${code}"
}
trap cleanup EXIT

[[ ! -L "$LOCK_PATH" && ( ! -e "$LOCK_PATH" || -f "$LOCK_PATH" ) ]] ||
  { echo 'error: operations lock must be a regular file' >&2; exit 1; }
exec 9>>"${LOCK_PATH}"
"$TOOLBOX/operation-lock.sh" --fd "$LOCK_FD"

exec > >(tee -a "${LOG_FILE}") 2>&1
echo "Marreq online backup starting ${TIMESTAMP}"
echo "NOTE: online dump + attachment copy is not a coherent pre-migration recovery bundle"

free_mb="$(df -Pm "${BACKUP_ROOT}" | awk 'NR==2 {print $4}')"
if [[ "${free_mb}" -lt "${MIN_DISK_MB}" ]]; then
  echo "error: insufficient disk space (${free_mb} MiB < ${MIN_DISK_MB} MiB)" >&2
  exit 1
fi

compose=(docker compose -p "${COMPOSE_PROJECT}")
for file in "${COMPOSE_FILES[@]}"; do
  [[ -f "${file}" ]] || { echo "error: missing compose file ${file}" >&2; exit 1; }
  compose+=(-f "${file}")
done

DB_CID=$("$SCRIPT_DIR/resolve-postgres.sh" "$EXPECTED_CLUSTER" "$COMPOSE_PROJECT" "${COMPOSE_FILES[@]}")

mkdir -p "${STAGING}/postgres" "${STAGING}/attachments"
chmod 700 "${STAGING}" "${STAGING}/postgres" "${STAGING}/attachments"

echo "dumping database marreq"
docker exec "${DB_CID}" pg_dump -U rust -d marreq --no-password --format=custom --compress=9 \
  > "${STAGING}/postgres/marreq.dump"
databases='["marreq","globals"]'
umami=$(docker exec "$DB_CID" psql -X -U rust -d postgres --no-password -v ON_ERROR_STOP=1   -Atc "SELECT EXISTS (SELECT FROM pg_database WHERE datname = 'umami');") ||
  { echo "error: could not query whether database umami exists" >&2; exit 1; }
case "$umami" in
  t)
    echo "dumping database umami"
    docker exec "$DB_CID" pg_dump -U rust -d umami --no-password --format=custom --compress=9       > "${STAGING}/postgres/umami.dump"
    databases='["marreq","umami","globals"]'
    ;;
  f) echo "umami database absent; continuing" ;;
  *) echo "error: could not determine whether database umami exists" >&2; exit 1 ;;
esac
echo "dumping PostgreSQL globals"
docker exec "${DB_CID}" pg_dumpall -U rust --globals-only --no-password \
  > "${STAGING}/postgres/globals.sql"

SERVER_CID="$("${compose[@]}" ps -q marreq-server)"
[[ -n "${SERVER_CID}" ]] || { echo "error: marreq-server container not running" >&2; exit 1; }

echo "copying attachment files"
# Empty stores are valid, but a failed docker cp must not be reported as success.
attach_err="$(mktemp)"
set +e
docker exec "${SERVER_CID}" sh -c 'test -d /var/lib/marreq/attachments' >/dev/null 2>"${attach_err}"
attach_dir_status=$?
set -e
if [[ ${attach_dir_status} -ne 0 ]]; then
  echo "error: attachment directory missing inside marreq-server" >&2
  cat "${attach_err}" >&2 || true
  rm -f "${attach_err}"
  exit 1
fi
rm -f "${attach_err}"
# Count entries before copy so an empty store stays distinguishable from copy failure.
attach_count="$(docker exec "${SERVER_CID}" sh -c 'find /var/lib/marreq/attachments -mindepth 1 | wc -l' | tr -d '[:space:]')"
if [[ "${attach_count}" == "0" ]]; then
  echo "attachment store empty; recording empty attachments directory"
  mkdir -p "${STAGING}/attachments"
else
  if ! docker cp "${SERVER_CID}:/var/lib/marreq/attachments/." "${STAGING}/attachments/"; then
    echo "error: attachment copy failed" >&2
    exit 1
  fi
  copied_count="$(find "${STAGING}/attachments" -mindepth 1 | wc -l | tr -d '[:space:]')"
  if [[ "${copied_count}" -lt 1 ]]; then
    echo "error: attachment copy produced no files despite non-empty source" >&2
    exit 1
  fi
fi

cat > "${STAGING}/backup-meta.json" <<EOF
{
  "format": "marreq.online-backup.v1",
  "kind": "routine-online",
  "not_coherent_recovery_bundle": true,
  "created_at": "$(date --iso-8601=seconds)",
  "host": "$(hostname -f 2>/dev/null || hostname)",
  "compose_project": "${COMPOSE_PROJECT}",
  "databases": ${databases}
}
EOF

"$TOOLBOX/publish-backup.sh" "$STAGING" "$FINAL"
STAGING=""
echo "published ${FINAL}"

if [[ -n "${OFFSITE_CMD}" ]]; then
  echo "running configured off-site backup command"
  # Intentionally opaque: operator supplies a local wrapper; credentials stay off-repo.
  bash -c "${OFFSITE_CMD}" -- "${FINAL}"
else
  echo "off-site backup not configured (set MARREQ_BACKUP_OFFSITE_CMD); local retention only"
fi

prune_marker="$BACKUP_ROOT/.last-successful-prune"
last_prune=0
if [[ -e "$prune_marker" || -L "$prune_marker" ]]; then
  [[ -f "$prune_marker" && ! -L "$prune_marker" && -O "$prune_marker" ]] ||
    { echo "error: invalid cleanup marker" >&2; exit 1; }
  last_prune=$(<"$prune_marker")
  [[ "$last_prune" =~ ^(0|[1-9][0-9]{0,11})$ ]] ||
    { echo "error: invalid cleanup timestamp" >&2; exit 1; }
fi
if (( $(date +%s) - last_prune >= 7 * 86400 )); then
  "$TOOLBOX/backup-retention.sh" prune "$BACKUP_ROOT" daily- "$KEEP_DAILY" "$KEEP_WEEKLY" backup-meta.json
  date +%s | "$TOOLBOX/publish-file.sh" "$(realpath -- "$prune_marker")" 0600
fi

echo "backup OK ${FINAL}"
