# Continuous deployment

Marreq deploys automatically to the existing single production VPS after every
successful coordinated product release. Publication remains the immutable gate;
deployment is a selective Docker Compose update over SSH.

See also [releases](../releases.md) and [database migrations](database-migrations.md).

## Production architecture

| Item | Value |
| --- | --- |
| Public URL | `https://app.marreq.com` |
| Host role | Ubuntu VPS (~1 vCPU, 1 GiB RAM) |
| SSH user | `marreq` |
| Repository checkout | `/home/marreq/Marreq` |
| Compose project | `docker` |
| Reverse proxy | Caddy (HTTPS) terminating to loopback frontend |
| Analytics | Umami in a separate Compose project sharing PostgreSQL |

Application containers (Server variant, no Ollama):

| Container | Service |
| --- | --- |
| `docker-marreq-server-1` | `marreq-server` |
| `docker-frontend-1` | `frontend` |
| `docker-mcp-server-1` | `mcp-server` |
| `docker-db-1` | PostgreSQL 17 + pgvector |
| `docker-adminer-1` | Adminer (optional) |

Production Compose uses three files. The first two are operator-maintained on
the VPS and must not be overwritten by `git pull` defaults:

1. `docker/docker-compose.light.github.yml` — GHCR-oriented light stack base
2. `docker/docker-compose.persistence.yml` — external volume pins
3. `docker/docker-compose.release.yml` — digest-pinned app images (generated)

### Persistent volumes

PostgreSQL and attachments use external volumes. The long PostgreSQL volume name
is intentional (former anonymous volume). Never rename, prune, or recreate these
volumes during ordinary deployments.

Attachment files are owned by UID/GID `10001:10001`.

Expected PostgreSQL cluster identity for this host is recorded in
`MARREQ_EXPECTED_PG_CLUSTER_ID` (default `7690530505020129316`).

## Lifecycle

```text
Push product tag vX.Y.Z
        |
        v
Existing release pipeline (source → rust → plan → publish)
        |
        v
Immutable GHCR images + GitHub Release
        |
        v
deploy job (environment: production)
        |
        v
SSH forced-command → scripts/deploy-release.sh
        |
        v
Selective compose update + health checks
```

Component source tags (`marreq-*-v*`) do not trigger deployment. Pull requests
never receive production credentials.

## GitHub Environment `production`

Marreq owns the environment and its SSH identity. The
[release and manual entry points](../../.github/workflows/README.md) use the
same Marreq-owned protected job. It checks out the committed toolbox and calls
its restricted SSH transport. The host entry point, product adapter, backup
installer and timer remain in the Marreq checkout on the VPS.

| Name | Kind | Purpose |
| --- | --- | --- |
| `DEPLOY_SSH_HOST` | variable | Hostname (`app.marreq.com`) |
| `DEPLOY_SSH_PORT` | variable | SSH port (`22`) |
| `DEPLOY_SSH_USER` | variable | `marreq` |
| `DEPLOY_SSH_KNOWN_HOSTS` | variable | Verified `known_hosts` lines |
| `DEPLOY_PUBLIC_URL` | variable | `https://app.marreq.com` |
| `DEPLOY_SSH_PRIVATE_KEY` | secret | Actions-only deploy private key |

The environment uses a custom deployment-branch policy that allows coordinated
product tags (`v*.*.*`) and `main` (for the manual `deploy-production.yml`
workflow). Production deployments do not require a second manual approval after
`release-publication` succeeds. Do not weaken `release-publication` protections.

### SSH deploy identity

1. Generate an unencrypted ed25519 key used only by GitHub Actions.
2. Install the public key on the VPS with a forced command:

```text
command="/home/marreq/bin/marreq-deploy-entry",no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-pty ssh-ed25519 AAAA... github-actions-marreq-production-deploy
```

3. Store the private key as `DEPLOY_SSH_PRIVATE_KEY`.
4. Verify the host key out of band and put the exact lines in
   `DEPLOY_SSH_KNOWN_HOSTS`. Never disable `StrictHostKeyChecking`.

Operator admin keys remain separate from the Actions deploy key. Docker access
is root-equivalent; keep the forced command allowlist tight.

Allowed remote commands (via [`scripts/production-deploy-entry.sh`](../../scripts/production-deploy-entry.sh)):

- `deploy vX.Y.Z`
- `deploy --dry-run vX.Y.Z`
- `rollback vX.Y.Z`
- `rollback --dry-run vX.Y.Z`

## Deployment script

[`scripts/deploy-release.sh`](../../scripts/deploy-release.sh) wraps
[`scripts/deploy_release.py`](../../scripts/deploy_release.py).

```sh
scripts/deploy-release.sh --dry-run v0.2.1
scripts/deploy-release.sh v0.2.1
scripts/deploy-release.sh --rollback v0.2.1
```

Before updating a production checkout to this implementation, provision the
toolbox at the committed Marreq gitlink and ensure Bash, jq, curl, OpenSSH,
GNU coreutils, flock and Docker Compose v2 are available where used. The
adapter checks that the host toolbox matches the deployed commit and has clean
tracked files. Legacy YAML release overrides still require `python3-yaml`.

```sh
git submodule update --init -- devops
scripts/require-devops.sh "$PWD"
```

Apply acquires the existing operations lock shared with online backups.
Marreq verifies the authorized release, evidence, canonical repositories,
Compose layout, PostgreSQL identity, attachment mount and disk space. It
supplies the service order, absolute Compose paths and digest references to
DevOps. DevOps compares the running containers, validates the proposed
override, pulls changed digests, writes the override atomically, then updates
and verifies services in sequence. The product adapter checks runtime build
identity and persistence before recording installed state. PostgreSQL, Adminer
and Umami are outside this service list.

Dry run inspects running services and reports the planned changes. Uncached
release evidence is fetched into a private temporary workspace. It leaves the
existing override, cache, lock and installed state untouched, and does not
pull or launch candidate containers. It reports candidate schema compatibility
as unverified. Apply enforces the schema gate before any application update.

Changed services are updated with `--no-deps --no-build --pull never --wait`.
Installed state is retained under `releases/current/` and the last verified
rollback target under `releases/previous/`. When an update fails partway, the
tool reports the failed service and which services it verified. Follow the
runbook to review state and re-run the plan. A retry keeps the previously
verified rollback target.

### Migrations

When the server digest changes, the candidate image runs `marreq-migrations check`
against the live database. No pending migrations → deploy continues.

Pending migrations → deployment stops before mutation. On this 1 GiB host,
automatic coherent recovery (quiesce → `marreq-backup` → isolated restore
rehearsal → migrate) is an operator procedure. Follow
[database migrations](database-migrations.md), then re-run deploy.

Never use `dev-init` in production. Never auto-restore PostgreSQL or run
`down.sql`.

### Health checks

Success requires running containers, runtime identity matches for backend
(`/api/meta/build`), frontend (`build-info.json`), and MCP (`/build-info`),
unchanged PostgreSQL cluster identity, correct volume mounts, and HTTP 200 from
`${DEPLOY_PUBLIC_URL}/login`. SPA 200 alone is not sufficient; backend identity
must match the release manifest.

Authenticated smoke tests run only when a local non-git credential file is
configured by the operator. Missing credentials are reported; customer data is
never created solely to test a deploy.

## Manual recovery and redeploy

Use **Actions → Deploy Marreq production → Run workflow**
(`.github/workflows/deploy-production.yml`). Manual redeploy is intentionally
separate from the coordinated release workflow so `workflow_dispatch` cannot
share cache-writing release jobs.

| Input | Meaning |
| --- | --- |
| `tag` | Existing published `vX.Y.Z` |
| `action` | `deploy` or `rollback` |
| `dry_run` | Validate without mutation |

Rollback targets the previous retained image references. Apply checks schema
compatibility before passing those references and the retained override to the
same DevOps update mechanism. Database restoration remains an explicit operator
procedure.

If deployment fails after a migration that was applied manually, stop, preserve
recovery evidence, prefer safe forward repair, and require explicit operator
approval before any data-loss recovery.

## Backups

Routine online backups use
[`scripts/marreq-production-backup.sh`](../../scripts/marreq-production-backup.sh).
Marreq selects databases, attachments, timing and retention. The pinned toolbox
holds the shared lock and checksums and publishes the completed snapshot.
Provision the toolbox before updating a checkout consumed by an existing timer.

Install on the VPS:

```sh
scripts/install-production-backup.sh --run-now
```

Defaults:

| Setting | Value |
| --- | --- |
| Schedule | 03:00 local (systemd user timer, cron fallback) |
| Location | `/home/marreq/backups/marreq/` |
| Contents | `marreq` + `umami` dumps, PostgreSQL globals, attachments |
| Checksums | SHA-256 generated and verified before publish |
| Lock | `/home/marreq/.marreq-operations.lock` |
| Retention | 7 daily + 4 weekly |

These online backups are **not** coherent pre-migration recovery bundles.
Application writes may continue during dump/copy. For schema releases, stop
writers and use `marreq-backup`.

### Off-site storage

Set `MARREQ_BACKUP_OFFSITE_CMD` to a local wrapper that receives the published
backup directory path. If unset, the script logs that off-site storage is not
configured and keeps local retention only. Do not invent credentials or send
production data to an unauthorized destination.

## Initial VPS setup checklist

1. Preserve local Compose customizations (Umami nginx mounts, `.env`, Caddy).
2. Confirm persistence override and cluster identity.
3. Prepare the Marreq Git checkout and initialize its pinned toolbox. Preserve
   the host-local Compose files and verify the checkout with
   `scripts/require-devops.sh "$PWD"`.
4. Install `scripts/production-deploy-entry.sh` as
   `/home/marreq/bin/marreq-deploy-entry`.
5. Authorize the Actions deploy public key with the forced-command options above.
6. Verify the toolbox and both operator adapters in a disposable environment
   before approving the host update. The existing timer may then be verified
   with an explicitly authorized backup.
7. Inspect a deployment dry run. Use the protected workflow for an authorized
   deploy only after the host upgrade and schema/persistence checks are ready.

## Prohibited operations

Never run against production:

- `docker compose down -v`
- `docker volume prune` / `docker system prune --volumes`
- Database reset/seed/`dev-init`
- Automatic destructive migrations or down migrations
- Automatic database restoration
- Uncontrolled PostgreSQL image upgrades
- Recreating PostgreSQL during ordinary app deploys
- Removing existing production volumes to reclaim disk

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Deploy blocked by lock | Backup still running; wait or inspect `.marreq-operations.lock` |
| Stale deploy rejected | Requested tag older than `releases/current/installed-state.json` |
| Cluster identity mismatch | Wrong volume mounted; stop and investigate before any write |
| Pending migrations | Perform operator recovery gate, then redeploy |
| Provenance unverified | Runtime checks may still pass; inspect RepoDigests vs digests |
| SSH denied | Forced-command key vs admin key; known_hosts mismatch |

## Outstanding limitations

- Single small VPS: sequential service updates; no staging environment.
- Pending migrations are fail-closed; not auto-applied by CD.
- Offline/off-site backup requires operator-supplied `MARREQ_BACKUP_OFFSITE_CMD`.
- Authenticated end-to-end smoke needs operator-provided non-destructive
  credentials on the host.
- Production Compose base/persistence files remain host-local and are not
  replaced by repository defaults.
