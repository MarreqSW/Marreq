#!/usr/bin/env bash
# Resolve the running database for the owned Compose project and verify its identity.
set -euo pipefail

fail() { printf 'PostgreSQL selection: %s\n' "$*" >&2; exit 1; }
[[ $# -ge 3 && "$1" =~ ^[0-9]+$ && "$2" =~ ^[a-z0-9][a-z0-9_-]*$ ]] ||
  fail 'expected a cluster ID, Compose project and Compose files'
expected=$1 project=$2
shift 2
compose=(docker compose -p "$project")
for file in "$@"; do
  compose+=(-f "$file")
done

ids=$("${compose[@]}" ps --status running -q db) || fail 'could not query the Compose database'
[[ -n "$ids" ]] || fail 'db container not running'
mapfile -t candidates <<< "$ids"
for id in "${candidates[@]}"; do
  [[ "$id" =~ ^[a-f0-9]{12,64}$ ]] || fail 'invalid Compose container ID'
done
containers=$(docker inspect -- "${candidates[@]}") || fail 'could not inspect the Compose database'
id=$(jq -er --arg project "$project" '
  map(select(.State.Running == true and
     .Config.Labels["com.docker.compose.project"] == $project and
     .Config.Labels["com.docker.compose.service"] == "db" and
     ((.Config.Labels["com.docker.compose.oneoff"] // "false") | ascii_downcase) == "false")) |
  select(length == 1) | .[0].Id | select(test("^[a-f0-9]{12,64}$"))
' <<< "$containers") || fail 'expected exactly one running primary db service'
observed=$(docker exec "$id" psql -X -U rust -d postgres --no-password -v ON_ERROR_STOP=1   -Atc 'SELECT system_identifier FROM pg_control_system();') || fail 'could not read cluster identity'
[[ "$observed" == "$expected" ]] || fail 'PostgreSQL cluster identity mismatch'
printf '%s\n' "$id"
