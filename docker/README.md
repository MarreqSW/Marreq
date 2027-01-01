# Docker Layout and Usage

All of these Docker and Compose commands work from an ordinary Marreq clone.
The optional `devops/` checkout is excluded from the application image build contexts.

Backend startup now checks schema history without applying migrations or seeds. Run the explicit one-shot migration job before starting a new schema release; see [the migration and recovery runbook](../docs/developer/database-migrations.md). Development initialization uses `marreq-migrations dev-init`. Production auto seeding is disabled.

For a fresh **development** light stack (production uses the recovery-gated runbook):

```sh
docker compose -f docker/docker-compose.light.yml up -d db
docker compose -f docker/docker-compose.light.yml build marreq-server
docker compose -f docker/docker-compose.light.yml run --rm \
  --entrypoint /usr/local/bin/marreq-migrations marreq-server dev-init
MARREQ_ALLOW_DEMO_CREDENTIALS=true docker compose -f docker/docker-compose.light.yml up -d --build
```


All container-related files live in this directory.

Copy the project env template before first use:

```bash
cp .env.example .env
```

For the end-to-end setup flows for **`marreq-server`** and **`marreq-cloud`** (Docker and non-Docker), start with [../docs/developer/setup.md](../docs/developer/setup.md).

## Files

- `docker-compose.yml`: Primary local stack — database, optional Ollama, Rocket, the dedicated MCP Node service, nginx + SPA, and Adminer. Cloud variants use the `cloud` profile.
- `docker-compose.light.yml`: Self-contained lightweight stack with the same Marreq services but no Ollama; embeddings and RAG are forced off (see [LIGHT.md](LIGHT.md))
- `docker-compose.prod.yml`: Production hardening override for HTTPS deployments behind an external TLS reverse proxy; works with either the full or light base stack
- `docker-compose.dev.yml`: Developer override for running Marreq via `cargo run` inside Docker (`marreq-dev` on host port **8000**)
- `docker-compose.ci.yml`: CI-specific compose overrides
- `Dockerfile`: Marreq image (Rust binary; build context: repository root). Accepts `MARREQ_BIN` build-arg (`marreq-server` by default; `marreq-cloud` for the cloud variant).
- `frontend/Dockerfile`: **Frontend** image (multi-stage: `npm run build` + nginx)
- `frontend/nginx.conf.template`: nginx template used by both frontend containers; serves the SPA and proxies `/api/`, `/oauth/`, and `/.well-known/` to Rocket and `/mcp` to Node
- `../mcp-server/Dockerfile`: production MCP image (TypeScript build stage; non-root Node runtime). Tagged releases push `ghcr.io/<owner>/marreq-mcp-server`.
- `Dockerfile.dockerignore`: Build context exclusions for `Dockerfile`
- `docker-entrypoint.sh`: Backend container startup (read-only schema preflight + start app)

## Split stack (default compose)

The default `docker-compose.yml` uses a **split SPA stack**: nginx serves the Vite build and proxies `/api/` to the selected Rocket backend so the browser stays on a single origin. Host-published services bind to loopback by default so they are not exposed on public network interfaces.

| Service   | Role |
|-----------|------|
| `db` | PostgreSQL published on host **`127.0.0.1:5433`** → container `5432` (avoids conflict with a local Postgres on **5432**). From the host, use `DATABASE_URL=postgres://rust:rust@127.0.0.1:5433/marreq` for `diesel`/scripts. |
| `ollama` | Published on host **`127.0.0.1:11435`** → container `11434` (avoids conflict with a local Ollama on **11434**). The Marreq container still uses `http://ollama:11434` on the Docker network. Omitted entirely by `docker-compose.light.yml`. |
| `marreq-server` | Self-hosted Rocket binary on **`127.0.0.1:8000`**: **`/api`**, plus HTML + **`/static`** when **`MARREQ_DOCKER_SSR_PROXY=1`**. **`GET /`** on :8000 is the classic dashboard; use **:8080/** for the SPA. **`ROCKET_SECRET_KEY`**: compose default if missing. |
| `marreq-cloud` | Hosted (SaaS) Rocket binary on **`127.0.0.1:8001`**. Started only by the **`cloud`** compose profile. Reads cloud-only env (`MARREQ_SITE_ADMIN_EMAIL`, `MARREQ_SITE_ADMIN_BOOTSTRAP_PASSWORD`, `MARREQ_PUBLIC_BASE_URL`, `SMTP_*`) from `../.env`. Compose defaults `MARREQ_PUBLIC_BASE_URL` to **http://localhost:8082**. |
| `frontend` | Nginx: SPA on **http://127.0.0.1:8080** (configurable with `MARREQ_FRONTEND_PORT`) with `/api/` proxied to **`marreq-server:8000`**. |
| `frontend-cloud` | Nginx: same SPA on host **http://127.0.0.1:8082** (configurable with `MARREQ_CLOUD_FRONTEND_PORT`) with `/api/` proxied to **`marreq-cloud:8001`**. Started only by the **`cloud`** compose profile. |
| `mcp-server` / `mcp-cloud` | Internal-only Streamable HTTP MCP services. nginx exposes them at the selected frontend origin's exact `/mcp` path. |
| `adminer` | Database UI on host **http://127.0.0.1:8081** (avoids clashing with frontend **8080**). |

Use the UI at **http://localhost:8080** for self-hosted mode, or **http://localhost:8082** for cloud mode, so session cookies stay on the same origin as `/api`.

## Optional MCP and independent service lifecycles

`frontend` waits only for a healthy `marreq-server`; `frontend-cloud` waits only
for a healthy `marreq-cloud`. MCP still waits for its backend. Backend database
readiness (and Ollama startup in the full stack) is unchanged. Neither Compose
file configures dependency restart propagation.

Starting only `frontend` (or `frontend-cloud` with `--profile cloud`) brings up
its required backend dependencies, **without starting MCP**. `up -d` without a
service list still starts all enabled services, including MCP. Examples that
need MCP must name `mcp-server` or `mcp-cloud` explicitly.

nginx already uses a variable in `proxy_pass $mcp_upstream`, with Docker's
embedded DNS resolver `127.0.0.11` and `valid=10s`. Keep both: a literal MCP
hostname in `proxy_pass` would resolve during configuration loading and fail
startup if MCP has no DNS record. The variable defers lookup until a request;
subsequent lookups discover new container addresses without an nginx reload.
See the nginx [proxy_pass](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_pass)
and [resolver](https://nginx.org/en/docs/http/ngx_http_core_module.html#resolver) documentation.

When MCP is missing or unreachable, `/mcp` returns an upstream error (typically
502); the SPA, `/api/`, `/oauth/`, and `/.well-known/` remain available. Recovery
is request-driven and may take a DNS cache/lookup cycle after startup or
replacement. Existing MCP streams/sessions can disconnect on replacement;
clients must reconnect. No frontend rebuild or restart is required.

After the backend is ready, these commands operate on MCP independently (use
the same base/production files and project name as the running deployment):

```sh
docker compose -f docker/docker-compose.light.yml up -d mcp-server
docker compose -f docker/docker-compose.light.yml stop mcp-server
docker compose -f docker/docker-compose.light.yml restart mcp-server
# Replace only MCP after selecting/pulling the desired image; no dependent recreation:
docker compose -f docker/docker-compose.light.yml up -d --no-deps mcp-server
```

For Cloud, add `--profile cloud` and select `mcp-cloud`. `--no-deps` assumes the
backend is already ready; omit it for first startup. A full-stack `down` still
stops the whole project. Production continues to require MCP/OAuth environment
values when parsing the complete Compose model even if MCP is not selected.
No public ports or authentication/proxy settings change.

### Regression checks

```sh
# Fast graph validation: 20 full/light + base/dev/CI/prod/migration/profile combinations.
python3 scripts/test-frontend-mcp.py --config-only
# Focused runtime tests (Docker Compose >= 2.35, Python 3, no npm on the host):
docker build -f docker/frontend/Dockerfile -t marreq-frontend:ci .
docker pull node:22-alpine
python3 scripts/test-frontend-mcp.py
```

The runtime matrix uses the actual full/light Compose definitions, with and
without production overrides, for Server and Cloud (eight cases). It runs the
built SPA/nginx image; disposable HTTP fixtures replace only the backend/MCP
processes to isolate routing/lifecycle behavior from database setup and OAuth
application logic. It does not prove application-level MCP authentication.
The fixtures do not expose host ports. Tests use unique project networks,
ephemeral loopback frontend ports, and no database volumes. All eight cases run
from temporary copies of the Compose files and HTTP fixture with no `.env`;
both backend `env_file` lists are cleared before any Compose command.
They poll observable readiness with deadlines and clean up on exit. Container
IDs, start times, and restart counts verify independence; reserving the removed
MCP container's address forces a different replacement IP and prevents a false
DNS recovery pass from address reuse. CI runs graph checks in
`compose-validation` and runtime checks in `frontend-build`, using both the
runner's Compose version and pinned Compose 2.35.1.

## Common Commands (from repo root)

Start only the database:

```bash
docker compose -f docker/docker-compose.yml up -d db
```

Start the full self-hosted stack (db, ollama, marreq-server, frontend, adminer):

```bash
docker compose -f docker/docker-compose.yml up -d
```

Start the lightweight self-hosted stack without downloading or starting Ollama:

```bash
docker compose -f docker/docker-compose.light.yml up -d --build
```

`docker-compose.light.yml` is an alternative base file, not an override for `docker-compose.yml`. It forces `EMBEDDINGS_ENABLED=false` and `RAG_ENABLED=false`; see [LIGHT.md](LIGHT.md) for details.

Start the cloud variant with its own frontend:

```bash
docker compose -f docker/docker-compose.yml --profile cloud up -d marreq-cloud mcp-cloud frontend-cloud
```

For the light cloud variant, replace `docker-compose.yml` with `docker-compose.light.yml` in that command.

The cloud service expects the following entries in `../.env`:
`MARREQ_SITE_ADMIN_EMAIL`, `MARREQ_SITE_ADMIN_BOOTSTRAP_PASSWORD`,
`MARREQ_PUBLIC_BASE_URL`, and the `SMTP_*` block (see
[../docs/developer/workspace-layout.md](../docs/developer/workspace-layout.md#cloud-mode-environment-variables)).

The Docker Compose files load the project `../.env` for shared app settings.
Docker-specific connection values such as the in-container `DATABASE_URL` and
`OLLAMA_URL` stay in the full Compose file so they do not duplicate host-local
values in `.env`. The light stack does not configure or require Ollama.

## Production HTTPS deployment

Marreq does not need to terminate TLS inside Rocket. In production, run either the full or light split stack on loopback and terminate TLS in a host-level reverse proxy such as Caddy, nginx, or Traefik. The reverse proxy owns public ports **80/443** and forwards the HTTPS origin to the frontend on **127.0.0.1:8080**. The frontend nginx then serves the SPA and proxies `/api/` to Rocket over the internal Docker network.

### 1. Configure DNS and environment

Point the public hostname (for example `marreq.example.com`) at the server, then set production values in the repository-root `.env`:

```dotenv
ROCKET_SECRET_KEY=<output of: openssl rand -base64 32>
MARREQ_SECURE_SESSION_COOKIE=1
MARREQ_PUBLIC_BASE_URL=https://marreq.example.com
MARREQ_MCP_PUBLIC_URL=https://marreq.example.com/mcp
MARREQ_MCP_ALLOWED_HOSTS=marreq.example.com
MARREQ_MCP_AUDIT_SECRET=<output of: openssl rand -hex 32>
CSRF_ALLOWED_ORIGINS=https://marreq.example.com
```

`docker-compose.prod.yml` also requires the canonical HTTPS MCP URL, its allowed public hostname, and a random internal audit secret shared only by Rocket and MCP. For cloud deployments set `MARREQ_CLOUD_PUBLIC_BASE_URL`, `MARREQ_CLOUD_MCP_PUBLIC_URL`, `MARREQ_CLOUD_MCP_ALLOWED_HOSTS`, and `MARREQ_CLOUD_CSRF_ALLOWED_ORIGINS`. Rocket and Node receive the exact same MCP resource URL. Compose fails during configuration when a required value is missing.

### 2. Start the production stack

For the full stack with Ollama, validate the merged Compose configuration first:

```bash
docker compose \
  -f docker/docker-compose.yml \
  -f docker/docker-compose.prod.yml \
  config >/dev/null
```

Then build and start the self-hosted production services:

```bash
docker compose \
  -f docker/docker-compose.yml \
  -f docker/docker-compose.prod.yml \
  up -d --build db ollama marreq-server mcp-server frontend
```

For a resource-constrained host that does not need semantic search or RAG, use the light base instead:

```bash
docker compose \
  -f docker/docker-compose.light.yml \
  -f docker/docker-compose.prod.yml \
  config >/dev/null

docker compose \
  -f docker/docker-compose.light.yml \
  -f docker/docker-compose.prod.yml \
  up -d --build db marreq-server mcp-server frontend
```

Adminer is opt-in with the production override. If it is needed temporarily, start it with the `admin` profile and keep access local or through an SSH tunnel. Use the same base file (`docker-compose.yml` or `docker-compose.light.yml`) selected for the deployment:

```bash
docker compose \
  -f docker/docker-compose.light.yml \
  -f docker/docker-compose.prod.yml \
  --profile admin up -d adminer
```

### 3. Terminate TLS in the host reverse proxy

For example, a minimal Caddy configuration is:

```caddyfile
marreq.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

With DNS pointing to the server and ports 80/443 reachable, Caddy can obtain and renew the public certificate automatically. Equivalent nginx or Traefik configurations are also valid.

The frontend nginx preserves the trusted outer scheme across all proxied routes. `/mcp` uses HTTP/1.1 with response and request buffering disabled and forwards `Authorization`, `Mcp-Session-Id`, and `Last-Event-ID`. The default access log does not include request headers or bodies.

The frontend nginx adds `Content-Security-Policy`, `Strict-Transport-Security` and `X-Content-Type-Options` to the web UI, so the outer proxy does not need to. The policy only allows scripts from the same origin: a script added from another host does not run.

#### Client addresses

Login rate limits and the audit log use the client address, which the frontend nginx only sees through the outer proxy. `MARREQ_TRUSTED_PROXIES` on the frontend container lists the proxies whose `X-Forwarded-For` it believes (addresses, CIDR ranges or `gateway`, separated by spaces or commas). `docker-compose.prod.yml` sets `gateway`: a proxy on the same host reaches the loopback-bound port through the Docker gateway. Without the setting, all users share the proxy's address, and 20 failed logins by anyone lock everyone out for 15 minutes.

- A Compose stack that does not include `docker-compose.prod.yml` must set the variable on the frontend service itself.
- The outer proxy must add or set `X-Forwarded-For`. Caddy and Traefik do by default; in nginx add `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`. With a CDN or another proxy in front of it, list those addresses too.
- Trust only proxies you control, and keep the port bound to loopback: whoever connects from a trusted address can choose the client address.

To check it, sign in with a wrong password through the public URL and look for your own address in the `login_rate_limits` table.

### 4. Firewall and exposure

A typical production host only needs public inbound access to:

- **80/tcp** — HTTP, normally redirected to HTTPS by the TLS proxy
- **443/tcp** — HTTPS
- **22/tcp** — SSH, if the host is administered over SSH

Both base stacks bind PostgreSQL (`5433`), Rocket (`8000`/`8001`), the SPA frontend (`8080`/`8082`), and Adminer (`8081`) to `127.0.0.1`. The full stack also binds Ollama (`11435`) to loopback; the light stack does not define Ollama at all.

### 5. Verify the deployment

After the proxy is configured, verify the public origin rather than the internal `:8080` endpoint:

```bash
curl -I https://marreq.example.com/
curl -I https://marreq.example.com/api/auth/csrf
curl https://marreq.example.com/.well-known/oauth-authorization-server
curl https://marreq.example.com/.well-known/oauth-protected-resource/mcp
curl -i -X POST https://marreq.example.com/mcp
```

The last request should reach MCP and return an OAuth challenge (normally 401), not SPA HTML. The same origin exposes `/oauth/authorize` and `/oauth/token`; the authorization endpoint is browser-driven and the token endpoint requires a valid OAuth request.

For cloud mode, start `marreq-cloud mcp-cloud frontend-cloud` with `--profile cloud` and use the cloud MCP environment variables. Both `docker-compose.yml` and `docker-compose.light.yml` implement this topology; `docker-compose.prod.yml` is the hardening overlay for either base.

The browser should receive Marreq over HTTPS and authenticated sessions should use the secure `__Host-session` cookie.

Start a Docker-only developer loop (Rocket **with** classic HTML UI on port 8000 — not the split SPA stack):

```bash
docker compose \
  -f docker/docker-compose.yml \
  -f docker/docker-compose.dev.yml \
  up --build db marreq-dev
```

This override adds `marreq-dev` (bind-mounted checkout + Cargo caches). The app is exposed at **http://localhost:8000**. To work on the SPA locally, run `npm run dev` in `frontend/` against a Rocket instance (e.g. `marreq-dev`, `cargo run -p marreq-server`, or `cargo run -p marreq-cloud`) with CORS configured; see [../docs/developer/http-api-contract.md](../docs/developer/http-api-contract.md).

For local development outside Docker, run either binary directly:

```bash
cargo run -p marreq-server   # standard server
cargo run -p marreq-cloud    # cloud variant
```

View logs:

```bash
docker compose -f docker/docker-compose.yml logs -f
```

Stop the stack:

```bash
docker compose -f docker/docker-compose.yml down
```

## Build images directly

Build the self-hosted server image (`marreq-server`, the default):

```bash
docker build -f docker/Dockerfile -t marreq-server:local .
```

To build the `marreq-cloud` binary instead:

```bash
docker build -f docker/Dockerfile --build-arg MARREQ_BIN=marreq-cloud -t marreq-cloud:local .
```

The `MARREQ_BIN` build-arg selects which workspace crate to compile. Valid values:

| `MARREQ_BIN` | Binary compiled | `Rocket.toml` source |
|---|---|---|
| `marreq-server` (default) | `target/release/marreq-server` | `marreq-server/Rocket.toml` |
| `marreq-cloud` | `target/release/marreq-cloud` | `marreq-cloud/Rocket.toml` |

Diesel migrations are embedded from `marreq-core/migrations/` when the runner is compiled; a copy remains at `/app/migrations` for inspection. Editing that runtime copy does not change the compiled migration plan.

Frontend (from repo root):

```bash
docker build -f docker/frontend/Dockerfile -t marreq-frontend:local ..
```

MCP server (from repo root):

```bash
docker build -f mcp-server/Dockerfile -t marreq-mcp-server:local .
```

## CI Compose Overrides

When you need CI-like behavior locally, combine both files:

```bash
docker compose \
  -f docker/docker-compose.yml \
  -f docker/docker-compose.ci.yml \
  up -d db
```

## Script Compatibility

The DB helper scripts in `marreq-core/scripts/` already use `docker/docker-compose.yml` internally, so existing commands like `./marreq-core/scripts/db_setup.sh` keep working.

## Usage statistics (optional, Umami)

The frontend image can add a self-hosted [Umami](https://umami.is) tracker to the app (issue #412). It is off unless configured. The browser only talks to Marreq's own origin: the frontend nginx proxies the tracker script and its endpoint under `/stats/`, so there is no third-party request and no CSP change. Umami sets no cookies; Marreq asks it to drop query strings and to respect Do Not Track.

1. Run Umami on the same Docker network as the frontend. It can use Marreq's PostgreSQL with its own database and role:
   ```bash
   docker exec -it docker-db-1 psql -U rust -d marreq \
     -c "CREATE ROLE umami LOGIN PASSWORD 'change-me';" -c "CREATE DATABASE umami OWNER umami;"
   ```
   ```yaml
   # /opt/umami/docker-compose.yml
   services:
     umami:
       image: ghcr.io/umami-software/umami:postgresql-latest
       restart: always
       environment:
         DATABASE_URL: postgresql://umami:change-me@db:5432/umami
         APP_SECRET: <openssl rand -hex 32>
       ports: ["127.0.0.1:3001:3000"]   # dashboard, local only
       networks: [marreq]
   networks:
     marreq:
       external: true
       name: docker_default              # the network of Marreq's compose project
   ```
2. In the Umami dashboard (default login `admin` / `umami`; change it), add a website and copy its id.
3. Give the id to the frontend container and recreate it:
   ```yaml
   frontend:
     environment:
       MARREQ_UMAMI_WEBSITE_ID: 0b5d1a2c-…   # empty or unset: statistics off
       # MARREQ_UMAMI_HOST: umami           # defaults; change if Umami runs elsewhere
       # MARREQ_UMAMI_PORT: '3000'
   ```
   The log shows `40-marreq-umami: usage statistics enabled`. Removing the id and recreating the container removes the tracker.

Umami's own database is not in Marreq's backup; dump it separately (`pg_dump -U umami umami`).

## Troubleshooting

### Port 5432 already in use

Compose maps the DB to host **5433**, not 5432, so it should not collide with system PostgreSQL. If you still see bind errors, another local service may be using **5433** — change the loopback mapping in the selected base Compose file (e.g. `127.0.0.1:5434:5432`).

### Port 11434 already in use

This section applies only to the full `docker-compose.yml` stack. Compose maps Ollama to host **11435**, not 11434, so it should not collide with a host-installed Ollama. To call the **container** Ollama from your machine (e.g. `curl`), use `http://localhost:11435`. If **11435** is taken, change the loopback mapping (e.g. `127.0.0.1:11436:11434`).

### `InsecureSecretKey` / Rocket exits during startup

The container runs a **release** binary; Rocket needs **`ROCKET_SECRET_KEY`** (256-bit, `openssl rand -base64 32`). Both base Compose files inject a **development default** when the variable is unset. The production override rejects a missing key, so set `ROCKET_SECRET_KEY` in `.env` before using `docker-compose.prod.yml`.

`MARREQ_MCP_AUDIT_SECRET` follows the same pattern: base/light Compose supply a development-only fallback so `docker compose … up -d db` and CI database bring-up work without remote MCP configuration. `docker-compose.prod.yml` requires a strong secret and will not silently reuse the development fallback.

### Orphan containers

If Compose warns about orphan containers (old service names), run `up -d --remove-orphans` with the same base Compose file used for the deployment.

### Database Connection Issues

```bash
# Check if database container is running
docker compose -f docker/docker-compose.yml ps db

# Check database connectivity
docker compose -f docker/docker-compose.yml exec -T db psql -U rust -d marreq -c "SELECT 1;"

# Restart database container
docker compose -f docker/docker-compose.yml restart db
```

For light deployments, replace `docker-compose.yml` with `docker-compose.light.yml` in these commands.

### Database Reset

```bash
# Complete database reset
docker compose -f docker/docker-compose.yml exec -T db psql -U rust -d postgres -c "DROP DATABASE IF EXISTS marreq;"
./marreq-core/scripts/db_setup.sh --seed
```

### Verification Commands

```bash
# Verify database setup
docker compose -f docker/docker-compose.yml exec -T db psql -U rust -d marreq -c "\dt"

# Check user creation
docker compose -f docker/docker-compose.yml exec -T db psql -U rust -d marreq -c "SELECT username, name, is_admin FROM users;"

# Verify sample data
docker compose -f docker/docker-compose.yml exec -T db psql -U rust -d marreq -c "SELECT COUNT(*) as requirements FROM requirements;"
```

### SPA cannot reach API

Ensure you open the app on the **frontend** port (**8080**), not only the API port. The browser must call `/api/...` on the same host/port as the SPA so cookies are first-party.

### nginx `502` / `connect() failed (111: Connection refused)` to upstream

Usually means a frontend container started before its backend was listening (schema preflight/startup) or nginx had a **stale IP** for `marreq-server` / `marreq-cloud` after a recreate. Both base stacks use backend `healthcheck`s and `depends_on: condition: service_healthy` so nginx starts only after `GET /api/auth/csrf` succeeds on the target backend; nginx is configured with **Docker DNS resolver** + variable `proxy_pass` so upstream names are re-resolved. Check backend health and nginx logs first; allow a DNS cache/lookup cycle after backend replacement. A current frontend re-resolves upstream names without recreation.
