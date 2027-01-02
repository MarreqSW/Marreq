# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- Importing a project bundle makes you the author of everything in it. Comments by other people say who wrote them originally, and the audit log keeps the original authors of requirements and verifications. Members are added only if you can already see their accounts.
- Ten wrong passwords lock a username only from the address they came from, so nobody can lock another person's account from elsewhere. An account is locked for everybody after 100 failures from any address.
- Changing the password or the email address counts wrong current passwords as failed logins, with the same limits.
- Through the API, project managers and group owners can add only people who already share a project with them; instance administrators can add anyone. Only instance administrators can create a group for somebody else.
- The author and the reviewer of a requirement or verification must be members of the project, or the person who saves it. People who left the project stay on what they wrote.
- When the server fails, the API answers with a general message. The details of the database or the AI provider are only in the server log.
- Changes of project and group members, roles, reviewers and requirement links are recorded in the audit log.

### Fixed
- An Excel or CSV import lists the values that it replaced because they do not exist in the project, with their rows.
- Signs such as `(`, `&` or `:` in a semantic search no longer make it fail.
- ReqIF exports leave out control characters, which made the file impossible to open.
- Failures to send e-mail, and to write to the audit log, appear in the server log.
- The use case editor says which changes were not saved, and can send them again. It no longer says "all changes saved" after a failed change, and a draft cannot be published meanwhile.
- Marreq says so when signing out fails, instead of doing nothing.
- The administration pages no longer show "Access denied" when the server fails.
- The **Recent** list of the start screen is cleared when you sign out or when another person signs in with the same browser.
- The last Admin of a project can no longer be demoted.
- With several server instances, removing a member or an administrator takes effect on all of them at once instead of after up to five minutes.
- Cleaning up the logs with a huge number of days is refused; it could make the server stop answering.
- A project bundle that cannot be imported completely no longer leaves an incomplete project behind.
- A database that fails for a moment no longer signs people out.
- An application can be authorized right after another authorization was abandoned.
- The CSRF cookie is `Secure` when `MARREQ_SECURE_SESSION_COOKIE` is set, and the server warns at startup if it is not set on an HTTPS site.
- A site whose `MARREQ_PUBLIC_BASE_URL` is HTTPS no longer accepts requests from pages on `localhost`. To use such a site through a local port, add that origin to `CSRF_ALLOWED_ORIGINS`.

## [0.2.5] - 2027-01-01

**Before updating:** this release has four database migrations. Make a recovery backup and apply them first; see [database migrations](docs/developer/database-migrations.md). Behind an outer HTTPS proxy, set `MARREQ_TRUSTED_PROXIES` on the frontend. The backend does not start while an account has the published demo password, unless `MARREQ_ALLOW_DEMO_CREDENTIALS` is `true`.

### Added
- Configurable requirement workflow per project, in the web UI, the API and the MCP server (#509).
- Optional project setting that keeps authors from approving their own requirement and use case versions.
- Edit and delete discussion comments with revision checks, project moderation, and restricted history (#483).
- Separate requirement and use case reports (#484).
- **About Marreq** page with versions, build dates and a diagnostic summary (#461).
- MCP tools for categories and applicability (#475).
- Allow hyphens inside usernames, such as `ramon-valles`, and treat `@ramon-valles` as one mention in comments, autocomplete, and notifications (#478).

### Changed
- New layout of the requirement page (#481), one toolbar for the requirement views (#465), and an edit mode for the requirements table (#464).
- Security hardening: limits on logins, spreadsheet imports and the public Cloud account pages, security headers in the web UI, stricter project access checks, and a clearer OAuth consent page.
- Keep the PostgreSQL data of the Compose files in the named volume.

### Fixed
- Save verifications, approvals and password changes completely or not at all when people or servers work at the same time.
- Keep the page and unsaved drafts when the server cannot be reached for a moment or when switching project or requirement.
- Record every MCP operation in the audit log.
- Show linked verification descriptions in PDF and ODT Verification Control Documents (#488).
- Include complete Description and Rationale in requirements CSV exports and neutralize formula-like cells (#479).
- Preserve the Requirements page across browser reloads and fall back to the last available page when results shrink (#477).

## [0.2.4] - 2026-12-02

### Fixed
- Pass the production SSH key to the shared deployment workflow for coordinated releases and manual deploys (#457).
- Update locked Rust dependencies and release validation actions (#454, #437).

## [0.2.3] - 2026-12-02

### Changed
- Adopt the optional DevOps toolbox at its published `v0.0.0` revision for release, contract, deployment, and backup tooling (#453).
- Restore the aggregate JavaScript tests and workspace Cargo wrappers, preserve libpq settings in standalone database backups, and update the MCP transitive Hono dependencies.
- Isolate coverage comments from read-only PR test jobs and restrict manual production deployment requests to reviewed `main`.
- Stage and verify exact toolbox versions before adopting a Marreq checkout. Use DevOps for atomic operational files and dated backup retention.
- Keep CI, release, and deployment policy in Marreq. Use the optional DevOps toolbox for selective digest-pinned Compose updates, SSH transport, operation locks, health checks, and verified backup publication.
- Plan production updates without writes to the installed deployment, launch of a candidate container, or changes to release state. Apply still requires Marreq's schema and persistence safety checks.

### Fixed
- Allow deployments from coordinated release tags and generate a valid Compose override for digest-pinned images (#452).
- Update locked Rust, Frontend, and MCP dependencies to address security advisories.

## [0.2.2] - 2026-11-26

### Added
- Automatically deploy successful coordinated releases to production, selecting only the services whose image digests changed and deploying them by digest (#450, #451).
- Add manual redeployment and schema-aware application rollback with deployment state retained for recovery (#450, #451).
- Schedule daily online backups of PostgreSQL and attachments with archive integrity checks and retention (#450, #451).

### Changed
- Update the shared PostgreSQL migration runner to `diesel_migrations` 2.4.0 from 2.3.2, with Diesel 2.4.0 (#446).

## [0.2.1] - 2026-11-24

### Added
- A coordinated release publishes independently versioned Server, Cloud, Frontend, and MCP images from one reviewed product tag. This first release establishes fresh artifacts and retains source, digest, and contract evidence for both deployment variants (#423).
- Project use cases with review workflows, traceability links, flow views, and support in project baselines, search, and MCP (#404–#409).
- Remote MCP access through delegated OAuth, with scoped project access and revocable connected applications (#262).
- External sign-in via OpenID Connect and OAuth 2.0, with account provisioning and identity linking.
- Attachment files in administration backups and project bundles, and ReqIFZ support for exchanging ReqIF data with associated files (#348, #371).
- Versioned HTTP API contracts and automated compatibility checks for Frontend and MCP against both backend variants (#424).
- A cache administration page with statistics and cache eviction controls (#250).
- Explicit, serialized PostgreSQL migration commands and a one-shot Compose job shared by Server and Cloud, with migration-history validation and bounded lock acquisition (#423).
- Production migration preflight requiring a verified database and attachment backup plus an isolated restore rehearsal, reusing the existing backup archive format. Added PostgreSQL concurrency, failure/retry, recovery, and backend image regression tests.
- An expand/transition/contract migration policy and operator runbook covering write quiescence, compatibility checks, application rollback limits, and manual database recovery.
- Integration coverage for successful `/api/auth/login` responses, including returned user data, session/CSRF cookies, and password-hash omission from JSON output.

### Fixed
- Cache statistics derive entry counts from the cache contents, keeping totals accurate after updates and evictions.

### Changed
- Frontend can start and serve the SPA while the optional MCP service is unavailable (#436).
- Server and Cloud startup now validate the prepared schema without applying migrations. Development initialization uses explicit `dev-init`; automatic container seeding is disabled, and production migration progression is blocked while the historical public bootstrap credential remains enabled.
- Database-only backups now use private temporary files and publish the gzip archive only after successful dump and integrity checks. Released migration files and identities remain unchanged.
- Project workspace URLs are now `/{project-slug}/...` (for example `/space-project/dashboard`). Owner usernames and group slugs are no longer part of the path; bookmarked `/{namespace}/{slug}/...` URLs redirect to the slug-only form.
- Repository restructured into a 3-crate Cargo workspace: `marreq-core` (shared library), `marreq-server` (self-hosted binary, admin-managed users), and `marreq-cloud` (hosted SaaS binary, self-registration with email verification and a single bootstrap site administrator). The legacy `backend/` single-crate layout is retired. The Cargo features `--features server` and `--features cloud` are removed; choose the binary with `cargo run -p marreq-server` or `cargo run -p marreq-cloud` instead. Deployment-mode behaviour is now selected at compile time via the chosen binary and queried at runtime through the `marreq_core::deployment::DeploymentMode` trait.
- Simplified `/api/auth/login` to return the already-authenticated user from the login flow instead of reloading it from the session, removing a redundant repository lookup and internal error path after successful authentication.

## [0.2.0] - Bootstrap

- Establish the pre-1.0 product release baseline; the historical `v1.0.0` Git tag is not a coordinated product release.

## [0.1.0] - 05/03/2026

### Added
- Multi-project requirements and tests management with project-scoped isolation.
- Requirement versioning with approval states (`draft`, `reviewed`, `approved`) and version diff endpoints/UI.
- Requirement comments on requirement/version detail views, including export support.
- Traceability matrix with suspect-link metadata and requirement/test relationship views.
- Immutable project baselines (snapshot of requirement versions + traceability) with baseline detail and diff-vs-current UI.
- Excel export/import workflows and ReqIF 1.2 import/export for current project and baseline snapshots.
- REST API coverage for requirements, tests, categories, applicability, matrix, baselines, and project-scoped endpoints.
- Bearer API tokens (including optional project scoping) for headless clients.
- Optional MCP server integration with read-only and controlled draft-write tool modes plus audit logging.
- Semantic search infrastructure with embedding storage, indexing queue, and reindex utility script.
- Audit/event logging for core user and entity operations.
- Group management with full CRUD operations and role-based member access control (Owner, Maintainer, Contributor, Viewer).
- Group-scoped project creation and listing with inline UI within group view page.
- Slug-based URL routing (`/:namespace/:projectSlug`) replacing numeric project IDs in all frontend routes.
- React pages for group management: list, create, view, edit, and member management.
- `POST /api/projects` endpoint for programmatic project creation with optional group assignment.

### Removed
- Legacy SSR-based group pages (static assets removed).

### Changed
- Frontend URL scheme from `/p/:projectId` to namespace-scoped `/:namespace/:projectSlug` across all pages.
- ProjectLayout to resolve projects dynamically by namespace and slug using `getProjectFromPath()` API fallback.
- All child pages updated to use `basePath` from outlet context instead of hardcoded numeric ID patterns.

### Fixed
