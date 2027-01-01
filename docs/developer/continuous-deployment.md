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

These files do not include `docker-compose.prod.yml`, so the operator must set
`MARREQ_TRUSTED_PROXIES: gateway` in the `frontend` service's `environment` of
the first file. Otherwise all users share the TLS proxy's address in the login
rate limits and the audit log; see
[Client addresses](../../docker/README.md#client-addresses).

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

### Administrative approval

Manual deployment is dispatched from `main`. Coordinated publication remains
limited to annotated product tags pointing at protected `main`. The existing
GitHub environments restrict refs. The settings audit found no required
reviewers in either environment. A repository administrator should open
**Settings → Environments** for both `production` and `release-publication`,
add the authorized release/operations reviewer team, enable **Prevent
self-review**, and disable **Allow administrators to bypass configured
protection rules**. Preserve the production allowlist of `main` and product
tags `v*.*.*`. In release-publication, narrow the current `v*` tag rule to
`v*.*.*` after confirming the release convention. Reviewers should confirm the
run refers to the intended reviewed release and that the target host has been
provisioned. [GitHub environment approval settings](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)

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

### Deployment without a Git checkout

New coordinated releases include the immutable `marreq-operations.tar.gz`
asset. The publication job builds it from the exact Marreq revision and its
committed DevOps gitlink. The release manifest records its SHA-256, operations
interface and DevOps revision. The VPS launches the verified scripts directly
with Bash and Python. Image builds and contract compilation run in GitHub
Actions.

During an authorized maintenance window, prepare the bootstrap files on a
trusted workstation from a reviewed Marreq commit with its DevOps submodule
initialized. Build a seed archive with
`python3 scripts/build-operations-package.py marreq-operations.tar.gz`. Record
the seed archive's SHA-256 and the full `git rev-parse HEAD:devops` revision.
Transfer the seed and these four files to a private staging directory owned by
`marreq`: `scripts/install-operations-host.sh`, `scripts/operations-launcher.py`,
the pinned `devops/scripts/operations-package.py`, and the seed archive.

Before installing, save the existing SSH forced-command wrapper and backup
timer configuration for operator recovery. Keep the existing Compose, secret
and release-state paths. As `marreq`, run the installer with the **currently
installed product tag** and the recorded revision and digest:

```sh
bash install-operations-host.sh "$installed_tag" "$devops_sha" "$archive_sha256" \
  ./marreq-operations.tar.gz ./operations-package.py
```

The installer keeps the existing forced-command path, provisions the stable
launcher under `~/.local/share/marreq/operations`, and redirects the backup
timer through it. VPS-specific settings continue to live in the host
environment and Compose files. Subsequent tags automatically use the matching
verified package. A dry run uses temporary storage. A failed apply retains the
previous active package, and application rollback uses the currently active
tools with retained images. Pending migrations still require a separately
authorized operator procedure.

Rehearse the transition away from production before activation. After a
successful deployment and backup with the launcher, archive the old checkout
metadata and source while preserving the original operator-owned data and
configuration at their existing paths. Earlier releases without the operations
asset use the checkout-based deployment until the launcher is installed.
Their retained rollback snapshots remain usable.

### Versioned toolbox provisioning for checkout-based installations

The VPS runs Marreq as the `marreq` account, with the product checkout under
`/home/marreq/Marreq` and its existing home-owned SSH entrypoint and backup
timer. Use an authorized operator session as that account for provisioning.
The routine restricted SSH identity cannot invoke provisioning. Keep the
private store at `$HOME/.local/share/marreq/devops` (mode 0700), or set
`MARREQ_DEVOPS_STORE` consistently in the operator-managed environment. Keep
the checkout, store, lock and operational scripts owned by the same account.

From the deployed product checkout, fetch reviewed Marreq main history.
Stage the toolbox for the reviewed product commit before advancing the host
checkout through the site's normal change control:

```sh
git fetch origin main
reviewed_marreq_sha=FULL_REVIEWED_MARREQ_SHA
scripts/provision-devops.sh "$PWD" "$reviewed_marreq_sha"
# Once reviewed and during the host change window:
git checkout --detach "$reviewed_marreq_sha"
scripts/require-devops.sh "$PWD"
```

For first installation, run the bootstrap script from the reviewed checkout
or an operator's separate trusted copy of that checkout. The bootstrap accepts
only the canonical Marreq origin and a full SHA reachable from local
`origin/main`. It fetches the exact gitlink from the canonical DevOps HTTPS
origin into a private staging directory. It validates origin, SHA, API marker,
executable modes and the operational file bytes, then renames the revision
into the private store under a provisioning lock. Repeated provisioning
verifies the existing revision. A failed fetch, verification or incomplete
stage leaves earlier versions available. Only the product checkout change
switches the selected pin. CD and backup installers can provision a missing
pin when an operator runs them explicitly.

Before every advanced operation, the product adapter verifies the installed
revision. CI and local operators can alternatively initialize the Git
submodule explicitly. Routine deployment and backup never fetch. Preserve the
previous verified product checkout and its pinned store entry. To recover
from a failed upgrade, return to the previously reviewed product checkout and
verify its toolbox. If a stored revision is damaged, isolate it during
operator maintenance, then reprovision the same reviewed pin. This **toolbox
rollback** is separate from the application's previous-image rollback and
does not change database state.

The VPS needs Bash, Git, jq, GNU coreutils, flock, Docker Compose v2, and curl
where used. Legacy YAML release overrides require `python3-yaml`. The
operations tools run directly from the verified checkout.

Apply acquires the existing operations lock shared with online backups.
Marreq verifies the authorized release, evidence, canonical repositories,
Compose layout, PostgreSQL identity, attachment mount and disk space. It
supplies the service order, absolute Compose paths and digest references to
DevOps. DevOps compares the running containers, validates the proposed
override, pulls changed digests, writes the override atomically, then updates
and verifies services in sequence. An empty plan still reconciles the override
without recreating containers. Marreq checks runtime identity and persistence
before recording installed state. PostgreSQL, Adminer
and Umami are outside this service list.

Dry run inspects running services and reports the planned changes. Uncached
release evidence is fetched into a private temporary workspace. It leaves the
existing override, cache, lock and installed state untouched, and does not
pull or launch candidate containers. It reports candidate schema compatibility
as unverified. Apply enforces the schema gate before any application update.

Changed services are updated with `--no-deps --no-build --pull never --wait`.
Installed state is retained under `releases/current/` and the last verified
rollback target under `releases/previous/rollback.json`. The latter atomically
stores the installed state and its override, and both files from earlier
installations are accepted as a fallback. A retry keeps the last verified
rollback target. A failed operation leaves the desired override available for
diagnosis if it was already published. Check the reported phase, service and
verified services, then re-plan before retrying or rolling back.

The VPS shares a 25-minute budget across validation, plan, application and
postflight. The protected runner bounds the SSH session to 27 minutes inside
its 30-minute job. Interruption stops the active Compose client while the
host holds the operations lock. A request accepted by Docker before the
interruption may have changed runtime state. Re-plan to observe what finished.

### Migrations

When the server digest changes, the candidate image runs `marreq-migrations check`
against the live database. No pending migrations → deploy continues.

Pending migrations → deployment stops before mutation. On this 1 GiB host,
automatic coherent recovery (quiesce → `marreq-backup` → isolated restore
rehearsal → migrate) is an operator procedure. Follow
[database migrations](database-migrations.md), then re-run deploy.

For a release with migrations, the `deploy / ssh` job of the release run fails
at this point. That is expected: the images and the GitHub Release are already
published, and the previous version keeps running. The sequence is:

1. Pull the published images while the previous version still runs.
2. Hold the operations lock, stop `mcp-server` and `marreq-server`, and make the
   recovery bundle.
3. Restore the bundle in an isolated database, run `verify-restored`, and try the
   migrations on that copy.
4. Run `marreq-migrations apply` on production, then `marreq-migrations check`.
5. Release the lock and run **Deploy Marreq production** with the same tag. The
   stopped services do not prevent it.

If a step before `apply` fails, start the previous containers again. After
`apply` they refuse to start, because the schema is newer than they know.

Keep `main` at the release commit until the release is published: the product
tag must point at its tip.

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
Marreq selects the single running Compose database and checks its system
identifier against `MARREQ_EXPECTED_PG_CLUSTER_ID` before any dump. Marreq
selects databases, attachments, timing and retention. The pinned toolbox holds
the shared lock and checksums and publishes the completed snapshot.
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
| Retention | 7 verified daily + 4 verified weekly |
| Cleanup | Every seven days after a successful backup and any configured off-site transfer |

The last successful cleanup is recorded in `.last-successful-prune` under the
private backup root. A failed cleanup is retried after the next successful
backup. Corrupt snapshots are reported and preserved for investigation. If the
verified copies cannot fill both quotas, cleanup skips deletion.

Ordinary deploys use the daily backup policy.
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
3. Provision the approved Marreq revision's toolbox in the private store before
   adopting the product checkout on the host. Preserve host-local Compose
   files and verify the pin with `scripts/require-devops.sh "$PWD"`.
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
| `deploy / ssh` fails right after a release with migrations | Expected; see [Migrations](#migrations) |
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
