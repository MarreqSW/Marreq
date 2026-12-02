#!/bin/bash
set -euo pipefail
umask 077

# db_backup.sh — PostgreSQL backup utility for Marreq
#
# Runs pg_dump inside the database container and writes a compressed SQL
# archive to ./backups/.  The output filename includes a timestamp so runs
# never overwrite each other.
#
# Database only: attachment files are not included. Back up the attachments
# volume separately (see docs/developer/database-setup.md), or use
# Admin → Backup in the web app, which packs both into one .tar.gz.
#
# Usage:
#   ./marreq-core/scripts/db_backup.sh                      # saves to ./backups/
#   ./marreq-core/scripts/db_backup.sh /path/to/output.sql.gz  # custom output path
#
# Prerequisites:
#   • Python 3 and either Docker Compose with the db service or local pg_dump and libpq.
#   • DATABASE_URL in .env or environment.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${BACKEND_ROOT}/.." && pwd)"
COMPOSE_FILE="${REPO_ROOT}/docker/docker-compose.yml"
TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
DEFAULT_BACKUP_DIR="${REPO_ROOT}/backups"
OUTPUT="${1:-${DEFAULT_BACKUP_DIR}/marreq_${TIMESTAMP}.sql.gz}"

# ── Colors ───────────────────────────────────────────────────────────────────
GREEN='\033[0;32m'; YELLOW='\033[1;33m'
RED='\033[0;31m';   BLUE='\033[0;34m'; NC='\033[0m'
info()    { echo -e "${BLUE}ℹ  $*${NC}"; }
success() { echo -e "${GREEN}✅ $*${NC}"; }
error()   { echo -e "${RED}❌ $*${NC}" >&2; exit 1; }

echo -e "${BLUE}"
echo "==========================================="
echo "   Marreq — Database Backup"
echo "==========================================="
echo -e "${NC}"

# ── Load .env ────────────────────────────────────────────────────────────────
if [[ -f "${REPO_ROOT}/.env" ]]; then
  info "Loading ${REPO_ROOT}/.env"
  set -a; source "${REPO_ROOT}/.env"; set +a
fi

command -v python3 >/dev/null || error "Python 3 is required to configure the backup connection"
export DATABASE_URL
mkdir -p "$(dirname -- "${OUTPUT}")"

# Write privately and publish only after the entire pipeline and gzip validation succeed.
[[ ! -e "${OUTPUT}" && ! -L "${OUTPUT}" ]] || error "Output already exists; choose a new backup path"
TEMP_OUTPUT=$(mktemp "$(dirname "${OUTPUT}")/.marreq-backup.XXXXXX")
trap 'rm -f "$TEMP_OUTPUT"' EXIT

info "Writing a database backup to ${OUTPUT}"
python3 "${SCRIPT_DIR}/db_backup_connection.py" "${COMPOSE_FILE}" | gzip > "${TEMP_OUTPUT}"

gzip -t "${TEMP_OUTPUT}"
ln -T -- "${TEMP_OUTPUT}" "${OUTPUT}"

BYTES=$(du -sh "${OUTPUT}" | cut -f1)
echo ""
success "Backup complete: ${OUTPUT} (${BYTES})"
echo ""
echo "Restore into an empty isolated database using psql. See docs/developer/database-migrations.md."
