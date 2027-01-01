# Marreq frontend (React + Vite)

SPA built with **React 19**, **TypeScript**, **Tailwind CSS**, and **React Flow** for the traceability graph. API calls use same-origin **`/api`** (Vite dev proxy → `http://127.0.0.1:8000`).

## Scripts

- `npm install` — dependencies
- `npm run dev` — Vite dev server (default `http://localhost:5173`), proxies `/api` → `http://127.0.0.1:8000`
- `npm run build` — typecheck + production build to `dist/`
- `npm run preview` — serve `dist/` locally (default `http://localhost:4173`); **`/api` is proxied to `http://127.0.0.1:8000` like dev** — start the backend first

## Routes

The full list is in `src/App.tsx`. Project pages live under `/{projectSlug}`:

- `/login`; `/register`, `/verify-email`, `/forgot-password` and `/reset-password` (Cloud mode)
- `/account`, `/change-password`, `/groups`, `/projects/new`, `/settings/about`
- `/admin/…` — users, logs, backup and cache (site administrators)
- `/{projectSlug}/dashboard`
- `/{projectSlug}/requirements`, `/{projectSlug}/requirements/{id}` and `…/edit`
- `/{projectSlug}/verifications`, `/{projectSlug}/use-cases`, `/{projectSlug}/traceability`
- `/{projectSlug}/baselines`, `/{projectSlug}/reports`
- `/{projectSlug}/settings/…` — general, members, catalog (with the workflow), storage, notifications and import

`GET /api/project-from-path/{slug}` resolves the slug to the numeric project id that the API uses. Old `/{namespace}/{slug}/…` links redirect.

## API mapping (vs generic `/api/v1/…` guides)

| Guide / placeholder | Marreq endpoint |
|---------------------|-----------------|
| `GET /api/v1/projects/{id}/requirements` | `GET /api/projects/{project_id}/requirements` |
| Matrix / trace links | `GET /api/projects/{project_id}/matrix` |
| Requirement status labels | `GET /api/status` (join `status_id` on each requirement) |
| Verifications | `GET /api/projects/{project_id}/verifications` |
| Session + CSRF | `GET /api/dashboard`, `GET /api/auth/csrf`; mutating calls need `X-CSRF-Token` |
| Deployment capabilities | `GET /api/meta/deployment` |
| Cloud auth | `POST /api/auth/register`, `GET /api/auth/verify-email`, `POST /api/auth/forgot-password`, `POST /api/auth/reset-password` |

See [docs/developer/http-api-contract.md](../docs/developer/http-api-contract.md) for the full HTTP contract.

## Docker

Built from `docker/frontend/Dockerfile` (build context: repository root). The image uses an env-templated nginx config, so the same SPA image can proxy `/api/` to either `marreq-server` or `marreq-cloud`.

- Self-hosted Docker frontend: **http://localhost:8080** → `marreq-server:8000`
- Cloud Docker frontend: **http://localhost:8082** → `marreq-cloud:8001` (cloud profile)

For cloud-mode SPA testing, the simplest local path is `cargo run -p marreq-cloud` on the default Rocket port (`8000`), because the Vite proxy already targets `http://127.0.0.1:8000`.

## Legacy static (optional)

`vite.config.ts` keeps a `@static` alias to `frontend/static` (legacy JS/CSS from the pre-React SPA) for gradual migration. The React shell does not import those assets by default.
