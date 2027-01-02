# Marreq HTTP API contract (interchangeable frontends)

This document describes how **any** browser or native client can talk to Marreq when the server runs in **JSON API mode** (`MARREQ_UI_MODE=api_only`). The bundled Vite SPA in `frontend/` is the reference implementation; alternative UIs must follow the same rules.

## Base URL

- **Production (Docker split stack):** same origin as the UI, path prefix `/api` (nginx proxies `/api/*` to Rocket). Example: `https://app.example.com/api/...`.
- **Local Rocket only:** `http://localhost:8000/api/...`.
- **Local Vite dev:** configure `vite.config.ts` to proxy `/api` to Rocket, and use relative URLs such as `/api/auth/me` so the browser origin stays `http://localhost:5173`.

Frontend builds can set `VITE_API_BASE` (empty or `/api`) if you centralize the prefix in code.

## Cookies and CORS

- Session authentication uses **HTTP-only private cookies** set by the server: typically **`session`** on HTTP (e.g. local dev) or **`__Host-session`** when `MARREQ_SECURE_SESSION_COOKIE=1` over HTTPS (see `marreq-core/src/auth/session.rs`). Use `fetch(..., { credentials: 'include' })` for all API calls that need a session.
- **Production:** Prefer a **single origin** (nginx serves SPA + proxies `/api`) so cookies are first-party and CORS is unnecessary.
- **Development (split origins, e.g. Vite `5173` + Rocket `8000`):**
  - Add the dev UI origin to `CORS_ALLOWED_ORIGINS` (defaults include `http://localhost:5173`).
  - Set `CORS_ALLOW_CREDENTIALS=true` so browsers send cookies on cross-origin XHR/fetch.

## CSRF

State-changing requests are protected by the existing CSRF fairing:

- Cookie name: **`csrf`** (Rocket private cookie; not readable from JS).
- Header name: **`X-CSRF-Token`** — must match the value in the `csrf` cookie (same pattern as the HTML `<meta name="csrf-token">` flow).

**Discovery (recommended for SPAs):**

1. `GET /api/auth/csrf` → JSON `{ "csrf_token": "<token>" }` (also ensures the `csrf` cookie is set).
2. For `POST`/`PATCH`/`PUT`/`DELETE`, send header `X-CSRF-Token: <same token>`.

For **`POST /api/auth/login`** and **`POST /api/auth/logout`**, if the browser sends an **`Origin` or `Referer`** that is on the CSRF allowlist (same host as your SPA, e.g. `http://127.0.0.1:8080` in Docker), the request is accepted **even when** `X-CSRF-Token` and the `csrf` cookie disagree (split-stack / proxy edge cases). Other mutating `/api/*` routes still require a matching `X-CSRF-Token` + `csrf` cookie (or Bearer auth). Sending the header from `GET /api/auth/csrf` remains recommended.

## Requirement edits and concurrency

Clients can supply `expected_version_id` and `expected_approval_state` to the requirement PATCH routes. Send the values observed when editing began. The API takes a lock on the requirement and its current version before checking these preconditions and creating the next Draft version. HTTP 409 means the version or approval state changed. Present the current requirement for comparison before applying edits again. Clients that omit the version use the server's snapshot at the start of the request.

The Requirements Table sends one project-scoped PATCH per modified Draft, setting `expected_approval_state` to `draft`. It keeps each requirement's original version and pending fields across changes to the table view. Successful responses include the new `requirement` snapshot. The table removes those edits from its queue and retains failures. The same REST route enforces edit permissions for session and MCP clients, and only project reviewers can submit changes to `status_id`.

The application routes Reviewed and Approved requirements to the detail editor. Both editors use the requirement version service, which preserves the previous version and its approval, carries forward unchanged metadata, and marks linked verification and use case coverage suspect. Baseline snapshots remain fixed.


## Requirement workflow

Each project has one requirement workflow (`docs/developer/openapi/paths/requirement-workflow.yaml`). Its states are the project's requirement statuses; `move` transitions change the state without changing the text, and `edit` transitions name the state a requirement takes when its text is saved in a state (several from one state are told apart by `label`, the *change kind*).

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/projects/{project_id}/requirement-workflow` | The workflow document: `enabled`, `states`, `transitions`, `issues`. `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/requirement-workflow/template` | The default workflow over the project's statuses; nothing is stored. |
| `POST` | `/api/projects/{project_id}/requirement-workflow/validate` | `{can_save, can_enable, issues}` for a document. |
| `PUT` | `/api/projects/{project_id}/requirement-workflow` | Replace the workflow in one transaction. `ManageProjectConfiguration`; delegated OAuth needs `configuration:write`. States keyed `new:<name>` create statuses; statuses left out are deleted unless in use or default. |
| `GET` | `/api/projects/{project_id}/requirements/{id}/transitions` | Moves from the current state, each `allowed` for the caller or with `blocked_reason`, and the state's edit outcomes. |
| `POST` | `/api/projects/{project_id}/requirements/{id}/transition` | `{to_status_id, reason?, expected_version_id?}`: move along a `move` transition. Creates a version with the target state's approval. |

With `enabled: false` (projects created before the workflow, until they adopt it) the legacy rules apply: only project reviewers change `status_id`, and approval goes through `PUT …/versions/{version_id}/approval`. With an enabled workflow:

- **Create** must use the initial state (422 otherwise); authors may create.
- **PATCH** with text changes lands in the state the edit outcome names; send `change_kind` when the state has several outcomes and `change_reason` when the outcome asks for one (422 lists the options). A PATCH that only sends `status_id` is a move. A different `status_id` in a text edit is refused (422).
- **Moves** follow `move` transitions. Moves marked `reviewers_only`, and moves or edit outcomes that raise approval, need a project reviewer (403); delegated tokens also need `requirements:approve`. A target with `requires_closed_out` needs a closed verification close-out. Reasons are recorded in the requirement's activity (`STATUS_CHANGE`).
- **`PUT …/versions/{version_id}/approval`** becomes the one move from the current state into a state with that approval; 422 when there is none or several.

`GET`/`PUT /api/projects/{project_id}/approval-policy` holds the project's approval rule, `{"author_cannot_approve": false}` by default. When it is on, approving a requirement or use case version answers 403 to its author and to whoever wrote it, on the approval routes, on workflow moves and on edits that land in an approved state.

Imports (Excel, CSV, ReqIF, bundles) set statuses directly and bypass the workflow.

## Authentication (session JSON)

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/auth/csrf` | Return CSRF token string; refreshes cookie if needed. |
| `POST` | `/api/auth/login` | JSON body: `{ "username", "password" }` (same as `LoginForm`). Sets session + CSRF cookies on success. |
| `POST` | `/api/auth/logout` | Clears session and CSRF. |
| `POST` | `/api/auth/change-password` | JSON body: `{ "current_password", "new_password", "confirm_password" }`. Requires a session. On success, all sessions are revoked and cookies cleared. |
| `GET` | `/api/auth/me` | Current user JSON; **401** if not authenticated (JSON body, not HTML). |
| `PUT` | `/api/auth/me` | Update your own profile. JSON `{ "name", "email", "current_password"? }`; returns the updated user. Username and admin flag are never changed here (extra fields are ignored). `current_password` is required when the email changes and the account has a password. **400** for validation errors, a missing/incorrect password, or an email change where emails must be verified (`requires_email_verification`, cloud); **409** when the email is already used; **401** without a session. |
| `GET` | `/api/auth/providers` | Enabled password/external methods; never includes client credentials. |
| `GET` | `/api/auth/external/{provider}/start` | Begin Authorization Code + PKCE login. |
| `GET` | `/api/auth/external/{provider}/callback` | Single-use provider callback. |
| `GET` | `/api/auth/identities` | List connected identities for the current user. |
| `POST` | `/api/auth/external/{provider}/link` | Begin an explicit, CSRF-protected account link. |
| `DELETE` | `/api/auth/identities/{id}` | Disconnect an identity if another login method remains. |
| `GET` | `/api/oauth/grants` | List delegated connected applications for the current user. |
| `DELETE` | `/api/oauth/grants/{id}` | Revoke an owned delegated application grant. |

Remote MCP OAuth discovery and protocol endpoints are mounted at the origin
root rather than under `/api`: `/.well-known/oauth-authorization-server`,
`/.well-known/oauth-protected-resource`, `/oauth/register`, `/oauth/authorize`,
and `/oauth/token`. See [authentication.md](authentication.md#delegated-applications).

### Dashboard (SPA home)

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/dashboard` | Authenticated dashboard payload: `user`, decorated `projects` (same shape as the legacy HTML index), `projects_count`, `selected_project_id`, `selected_project_slug`, `csrf_token`. **401** if not logged in. |
| `GET` | `/api/home/attention` | What needs the user's attention across the projects listed for them (the start screen, issue #387), newest first, at most 50 `items`. Each item has `kind`, `project_id`, `title`, `at`, and, depending on the kind, `requirement_id`, `reference_code`, `count`, `notification_id`, `notification_type`. Kinds: **`approval`** (one per requirement whose current version is *reviewed*, in projects where the user may change review gates); **`review`** (one per such project, `count` = draft requirements); **`suspect`** (one per project where the user has `EditRequirements`, `count` = suspect matrix links); **`notification`** (unread `review_assigned`, `comment_added` and `mentioned` notifications; `mentioned` is created when a new requirement comment mentions a project member as `@username`, issue #389). Archived projects are skipped, except for notifications. Also returns the totals `approvals`, `reviews`, `suspect_links`, `notifications`. Session or Bearer; delegated OAuth requires `projects:read`, and a token project scope narrows the result. **401** if not logged in. |
| `GET` | `/api/search?q=&limit=` | Requirements whose reference code or title contains `q` (case-insensitive, at least 2 characters; shorter returns `[]`), across the projects the user can view. Ordered exact reference code, code prefix, code substring, then title match; `limit` defaults to 20, at most 50. Returns `[{project_id, requirement_id, reference_code, title}]`. Session only (no Bearer tokens). **401** if not logged in. |

Successful login response (200): `{ "status": "ok", "user": { ... } }` (serialized `User` model).

Errors from API handlers use JSON (see below). Failed login typically returns **400** with a message (e.g. invalid credentials).

## Project-scoped catalog writes

| Method | Path | Request and result |
|--------|------|--------------------|
| `POST` | `/api/projects/{project_id}/categories`, `/api/projects/{project_id}/applicability` | Body `{tag, title, description}`. Required `Idempotency-Key` header. **201** with `{status: "ok", id}` on creation and replay. |
| `PATCH` | `/api/projects/{project_id}/categories/{id}`, `/api/projects/{project_id}/applicability/{id}` | Body with one or more of `tag`, `title`, `description`. **200** with the updated row, including `id` and `project_id`. Omitted fields are preserved. |

These routes accept sessions with CSRF protection and personal API tokens.
Delegated OAuth requires `configuration:write`. Marreq requires
`ManageProjectConfiguration` on an unarchived project for every call. Project
IDs come from the URL. IDs outside that project return **404**. Valid replay
keys match `[A-Za-z0-9_.-]{1,200}`. A key is scoped to the authenticated user,
credential principal, project and create operation. Reuse it with the same
field values to recover the original ID. A different payload under the same
key or a duplicate project tag returns **409**. Missing keys or invalid values
return **400**. Unknown JSON fields or explicit nulls in a PATCH return **422**.

## Session-scoped project list

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/projects` | Projects visible to the logged-in user (admins: all projects; others: memberships). **401** if not authenticated. |
| `PATCH` | `/api/projects/{project_id}` | Edit project properties. Body (all optional; absent fields stay unchanged): `name` (2–100 chars), `description` (≤ 1000; `null`/empty clears), `status` (`Active`, `Completed`, `OnHold`, `Cancelled`), `owner_id` (must be a project member; only the current owner or an instance admin may change it), `group_id` (`null` = personal namespace). The slug is not editable (unknown fields → **422**). Requires `ManageProjectConfiguration` (project Admin) or instance admin; a group move also needs `ManageProjects` in both the current and the target group. Session or Bearer; send `X-CSRF-Token` with a session. Returns the updated project plus `project_base_path`; the change is audit-logged with old and new values. **400** validation, **403** permission or owner change by another project Admin, **404** unknown target group, **422** non-member owner or unknown status. |
| `DELETE` | `/api/projects/{project_id}` | Permanently delete the project and everything in it: requirements (versions, links, comments, custom values), verifications, matrix links, baselines and their snapshots, saved views (locked ones included), attachments and their files (a file shared with another project is kept), catalog, custom field definitions, storage quota, members, reviewers, project-scoped API tokens and notifications. Body: `{"confirm_slug": "<project slug>"}` (unknown fields → **422**). Only the project **owner** or an **instance admin**; session only (no Bearer tokens), send `X-CSRF-Token`. The project's audit history is kept with `project_id` cleared, and a `DELETE`/`PROJECT` entry records the name, slug and counts. **204** on success; **400** if `confirm_slug` does not match; **403** for anyone else; **404** unknown project. |
| `POST` | `/api/projects/{project_id}/archive` | Archive the project: it becomes **read-only for everyone**, instance admins included, until unarchived. Reads and exports (including bundles, ReqIF and reports) keep working, and the project stays in `/api/projects` and `/api/dashboard` (the dashboard entries carry `archived: true` and `archived_at`). Every change to it, through the web API, Bearer tokens or MCP, is refused with **403** `{"message": "This project is archived; unarchive it to make changes."}`; members who cannot view it get the usual **403**/**404**. Deleting it is still allowed. No body. Only the project **owner** or an **instance admin**; session only, send `X-CSRF-Token`. Returns the project with `archived_at` and `archived_by` set; audit-logged as `ARCHIVE`. **403** for anyone else; **409** if already archived. |
| `POST` | `/api/projects/{project_id}/unarchive` | Make an archived project editable again, unchanged. Same rules as archiving; audit-logged as `UNARCHIVE`. **409** if not archived. |
| `GET` | `/api/project-from-path/<slug>` | Resolve a browser path `/{slug}` to project metadata (`id`, `name`, `slug`, `route_slug`). **401** if not authenticated; **403** if not a member (non-admin); **404** if unknown. (Not under `/api/projects/…` to avoid Rocket route collisions.) |
| `GET` | `/api/projects/{project_id}/verifications` | Verifications (tests) in the project. Session or Bearer; requires `ViewRequirements`. |
| `POST` | `/api/projects/{project_id}/imports/excel/preview` | Multipart field `file` (`.xlsx` or `.csv`). Requires `EditRequirements`. Returns guessed `import_type`, `columns`, `sample_rows`, `row_count`, `available_fields`, and unique values per source column. |
| `POST` | `/api/projects/{project_id}/imports/excel` | Multipart `file`, `import_type` (`requirements`, `tests`, or `matrix`), `column_mappings` JSON, and optional `value_mappings` JSON (`target_field`, `source_value`, `target_id`). Unknown catalog/user names fall back to project defaults; supplied target IDs are validated against the project. Creates records; row errors are returned without failing the whole request. `warnings` lists each unknown value that was replaced, with its rows. **`matrix`**: map `requirement_reference_code` and `verification_reference_code` to existing codes in this project; missing codes are reported and no records are invented; existing links are skipped. Send `X-CSRF-Token` and do not set `Content-Type` (browser sets the multipart boundary). |
| `POST` | `/api/projects/{project_id}/imports/reqif` | Multipart field `file`: a `.reqif`/`.xml` document (up to 20 MiB) or a ReqIFZ archive (detected by its ZIP signature, up to `MARREQ_REQIFZ_MAX_MB`, default 100; **413** above). Requires `EditRequirements`. Creates requirements using project catalog defaults (first status, category, applicability, verification method) and the current user as author/reviewer. A status from the file, or a default other than the draft one, needs a project reviewer; for anyone else the requirement starts in the draft status, with a warning. Every `.reqif` in an archive is imported, and files referenced by XHTML `object` elements become attachments (type, size and quota checks as for uploads; failures are warnings). Returns `imported_count`, `created_link_count`, `imported_attachment_count`, `documents`, `errors`, and `warnings`. **400** for an unsafe archive (absolute or `..` paths, symlinks, duplicates, zip bombs) or a `.reqifz` that is not a ZIP. Send `X-CSRF-Token`. |
| `GET` | `/api/projects/{project_id}/exports/requirements.xlsx` | Whole-project requirements workbook (custom field columns plus a `Comments` sheet). Requires `ViewRequirements`. Responds with the xlsx media type and `Content-Disposition: attachment`. |
| `GET` | `/api/projects/{project_id}/exports/verifications.xlsx` | Whole-project verifications workbook. Requires `ViewRequirements`. Responds with the xlsx media type and `Content-Disposition: attachment`. |
| `GET` | `/api/projects/{project_id}/exports/matrix.xlsx` | Traceability matrix workbook: one row per requirement, one column per verification, `Yes` where a link exists. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/dsm` | Dependency structure matrix. Query: `link_types` (comma-separated; default all but `RELATES_TO`; empty = none), `order` (`hierarchy` default, or `partition`), `category_id`, `root_id` (subtree). Returns `requirements` (ordered), sparse `cells` (`row`, `col`, `link_types`, `link_ids`, `upstream_changed`, `in_loop`), `groups`, `loops` (`requirement_ids`, cycle `path`) and `stats`. Session or Bearer with `requirements:read` + `traceability:read`; requires `ViewRequirements`. **400** for an unknown link type or order; **404** if `root_id` is not in the project. |
| `GET` | `/api/projects/{project_id}/exports/dsm.xlsx` | The dependency structure matrix as a workbook (sheets `DSM`, `Loops`, `Legend`); same query parameters as `/dsm`. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/exports/matrix-links.xlsx` | Two-column workbook (`requirement_code`, `verification_code`), one row per existing link. Same layout as Excel/CSV **Matrix links** import. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/exports/requirements.pdf` | Requirements table as PDF (id, title, reference, status plus one column per custom field). Requires `ViewRequirements`. Responds with `application/pdf` and `Content-Disposition: attachment`. |
| `GET` | `/api/projects/{project_id}/exports/report.pdf` | The built-in **Traceability & coverage** report document as PDF (same as `POST …/reports/coverage.pdf` without a body; issue #354). Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/reports/types` | Report document types (`vcd`, `coverage`, `specification`) with `title`, `description`, `formats` (`pdf`, `odt`), their `sections` (`key`, `title`, `description`, `default_enabled`, `options` with `kind` `select`/`multi_select`/`text`, `choices`, `default`) and a `default_definition` filled for this project and the caller. Requires `ViewRequirements`. See [reports.md](reports.md). |
| `GET` | `/api/projects/{project_id}/report_templates` | Saved report templates the caller can see: their own private ones and every shared one (instance admins see all). Each has `id`, `name`, `report_type`, `visibility`, `owner_id`, `owner_name`, `definition` (normalised: sections added since it was saved are listed, disabled), `can_edit`, timestamps. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/report_templates/{template_id}` | One template; **404** if it is in another project or private to someone else. |
| `POST` | `/api/projects/{project_id}/report_templates` | Body `{name, visibility?: "private"\|"shared", definition}`. **201** with the template. Name 1–120 chars, unique per owner ignoring case (**409**); invalid definition **400**. Requires `ViewRequirements`; audit-logged (`REPORT_TEMPLATE`). |
| `PATCH` | `/api/projects/{project_id}/report_templates/{template_id}` | Change `name`, `visibility` and/or `definition` (its `report_type` is fixed: **400**). Only the owner, a project Admin or an instance admin (**403**). Audit-logged. |
| `DELETE` | `/api/projects/{project_id}/report_templates/{template_id}` | **204**. Same rule as `PATCH`. Audit-logged. |
| `POST` | `/api/projects/{project_id}/reports/{vcd\|coverage\|specification}.{pdf\|odt}` | Generate a report document. Optional body `{template_id?, definition?}`: an unsaved `definition` wins over `template_id`; without either the built-in default is used. The definition's `report_type` must match the URL. A specification definition must enable at least one specification section (**400** on invalid input). Returns the file (`application/pdf` or `application/vnd.oasis.opendocument.text`) with `Content-Disposition: attachment; filename="{doc_id}-{date}.{ext}"`. Requires `ViewRequirements`; session (with `X-CSRF-Token`) or Bearer. **404** for an unknown type or format, or a template the caller cannot see. |
| `GET` | `/api/projects/{project_id}/exports/requirements.reqif` | Current project requirements as ReqIF 1.2 XML. Requires `ViewRequirements`. Responds with `application/xml` and `Content-Disposition: attachment`. |
| `GET` | `/api/projects/{project_id}/exports/baselines/{baseline_id}.reqif` | Immutable baseline snapshot as ReqIF 1.2 XML. Requires `ViewRequirements`. **404** if the baseline is missing or belongs to another project. |
| `GET` | `/api/projects/{project_id}/exports/requirements.reqifz` | ReqIFZ archive (`application/zip`): `requirements-project-{id}.reqif` plus each requirement attachment at `files/{attachment_id}/{filename}`, linked from the statement with `<xhtml:object class="marreq-attachment" data=… type=…>`. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/exports/baselines/{baseline_id}.reqifz` | The baseline as a ReqIFZ archive with the files it recorded, including ones deleted since. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/exports/bundle.json` | Versioned JSON project snapshot (`marreq.project-bundle.v1`): catalog, current requirements, verifications, matrix links, comments, members by username, and `use_cases: [{reference_code, document, published, links: [{element_id, requirement_reference_code \| verification_reference_code, rationale}]}]` (the current version's document, or the draft's before the first publish; the section is left out when empty). Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/exports/bundle.zip` | The bundle with files (`application/zip`, filename `project-{slug}-bundle.zip`): `bundle.json` (same format, plus `attachments: [{entity_type, entity_reference_code, filename, content_type, path}]`) and each live attachment of the current requirements and verifications at `files/{attachment_id}/{filename}`. Requires `ViewRequirements`; **500** when attachment storage is not configured. |
| `POST` | `/api/projects/imports/bundle` | Create a **new** project from a bundle (multipart `file`, optional `group_id`): `bundle.json`, or a `bundle.zip` detected by its ZIP signature (up to `MARREQ_REQIFZ_MAX_MB`, default 100 MB; **413** above). Same auth as `POST /api/projects`. All or nothing: if an item cannot be created, the new project is removed and the answer is **400** naming the items, so `errors` is always empty on success. The importer becomes the author of everything; another author named in the bundle is kept as text (a note in comments, `IMPORT` audit entries for requirements and verifications). Members and reviewers are matched by username among the accounts the importer can see (instance admins: all; others: members of their own projects); `warnings` only says how many were skipped. Each listed file is attached with the upload checks (type, per-file limit, the new project's quota); a file that fails, is missing or has an unknown reference becomes a warning (`imported_counts.attachments` counts the rest). An unsafe archive or one without `bundle.json` is **400**. Use cases are created with their document, published as version 1 when they were published, and linked again by reference code (`imported_counts.use_cases`, `use_case_links`); a bundle without them still imports. Does not import into an existing project. |
| `GET` | `/api/projects/{project_id}/requirements/{requirement_id}/versions` | List requirement versions (newest first). Each item is a `RequirementVersion` row (title, statement, catalog FKs, justification, approval). Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/requirements/{requirement_id}/versions/{version_id}` | One version snapshot. Same fields as the version row plus `custom_fields` (`field_id`, `label`, `value`) and `verification_method_ids`. **404** if the version is missing, belongs to another requirement, or the requirement is not in the project. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/requirements/{requirement_id}/versions/{old_version_id}/diff/{new_version_id}` | Structured, read-only requirement version diff. Returns added/removed/unchanged title, statement, and justification lines plus status, category, applicability, verification-method, and custom-field comparisons. Requires `ViewRequirements`; both versions must belong to the requirement. |
| `GET` | `/api/projects/{project_id}/baselines/{baseline_id}/requirements/{requirement_id}/diff/current` | Compare the requirement version frozen in a baseline with its current version. Same structured requirement-diff payload. |
| `GET` | `/api/projects/{project_id}/verifications/{verification_id}/snapshots` | Chronological verification snapshots reconstructed from the audit log (`CREATE` / `UPDATE` / `STATUS_CHANGE`). Snapshot `id` is the producing log id, except `0` which is the state before the first recorded update when no create log exists. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/verifications/{verification_id}/snapshots/{old_snapshot_id}/diff/{new_snapshot_id}` | Structured, read-only verification snapshot diff. Returns added/removed/unchanged name, description, source, and reference lines plus status, verification type, and parent comparisons. Requires `ViewRequirements`; both snapshot ids must belong to the verification. |
| `GET` | `/api/projects/{project_id}/baselines/{baseline_id}/verifications/{verification_id}/diff/current` | Compare the verification definition and status frozen in a baseline with the current verification. Returns the structured verification diff payload. |
| `GET` | `/api/projects/{project_id}/verifications/{verification_id}/control` | Verification control data (issue #353): `verification_level`, `verification_stage`, `evidence_reference` (each `null` when unset), `updated_by`, `updated_at`, and `suggestions` (`levels`, `stages` already used in the project). Requires `ViewRequirements`. **404** if the verification is in another project. |
| `PUT` | `/api/projects/{project_id}/verifications/{verification_id}/control` | Replace the three fields. Body: `verification_level`, `verification_stage` (≤ 40 chars), `evidence_reference` (≤ 2000); values are trimmed and an empty string or a missing field clears it; unknown fields → **422**. Requires `EditRequirements`; send `X-CSRF-Token` with a session. Audit-logged as `UPDATE VERIFICATION`. **400** too long. |
| `GET` | `/api/projects/{project_id}/requirements/{requirement_id}/close_out` | The requirement's `compliance` (`C`, `PC`, `NC` or `null`), `note`, `set_by`, `set_at`, its linked `verifications` (`id`, `reference_code`, `name`, `status_id`, `status_title`, `outcome`) and the derived `close_out` (`status`: `open`/`closed`, `reason`). Closed when at least one verification is linked, all have outcome `passed`, and compliance is `C` or `PC`. Requires `ViewRequirements`. |
| `GET` | `/api/projects/{project_id}/close_out` | The same payload for every requirement of the project, keyed by requirement id. Requires `ViewRequirements`. |
| `PUT` | `/api/projects/{project_id}/requirements/{requirement_id}/compliance` | Body `{"compliance": "C"\|"PC"\|"NC"\|null, "note": …}`; `null` clears the assessment. Project **reviewers** only (like changing a verification status) and `EditRequirements`; send `X-CSRF-Token` with a session. Returns the close-out payload; audit-logged as `UPDATE REQUIREMENT`. **400** invalid value, **403** not a reviewer, **404** requirement in another project. |

Project-scoped CRUD and resources under `/api/projects/{project_id}/...` follow existing routes (Bearer token or session, per handler).

## Attachments and project storage

Files attached to requirements and verifications (issue #241). Session or Bearer token (project-scoped tokens are limited to their project). Reads need `ViewRequirements`, changes need `EditRequirements`. Errors use the usual JSON body (`status`, `error`, `message`).

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/projects/{project_id}/attachments?entity_type=&entity_id=` | Live attachments of one `requirement` or `verification`, oldest first: `id`, `entity_type`, `entity_id`, `filename`, `content_type`, `size_bytes`, `uploaded_by`, `uploaded_by_name`, `created_at`, `deleted` (always `false` here). **400** for another `entity_type`; **404** if the entity is not in the project. |
| `POST` | `/api/projects/{project_id}/attachments` | Multipart `file`, `entity_type`, `entity_id`; CSRF header for sessions. **201** with the attachment. **413** when the file is over `MARREQ_ATTACHMENT_MAX_MB` (default 10) or would take the project over its quota (the message gives the usage); **415** when the extension is not allowed or the content does not match it (checked against magic bytes; text types must be UTF-8); **400** for an empty file or missing name. Identical content is stored once and counts once per project. Audited as `CREATE ATTACHMENT`. |
| `GET` | `/api/projects/{project_id}/attachments/{attachment_id}/download` | The file, streamed with its stored `Content-Type`, `Content-Disposition: attachment; filename="<ascii>"; filename*=UTF-8''<name>`, `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; sandbox`. **404** for deleted attachments. |
| `DELETE` | `/api/projects/{project_id}/attachments/{attachment_id}` | **204**. Soft delete: the row and file are removed unless a baseline keeps them. Audited as `DELETE ATTACHMENT`. |
| `GET` | `/api/projects/{project_id}/storage` | `used_bytes` (distinct files, including ones only baselines keep), `retained_by_baselines_bytes`, `quota_bytes`, `quota_is_default`, `default_quota_bytes`, `max_file_bytes`, `allowed_extensions`. |
| `PUT` | `/api/projects/{project_id}/storage/quota` | **Instance administrators only** (**403** otherwise). JSON `{ "quota_mb": n }` (whole MB, at least 1) or `{ "quota_mb": null }` to use `MARREQ_PROJECT_STORAGE_QUOTA_MB` (default 500). Returns the storage object. A quota below the current usage only blocks new uploads. Audited as a project `UPDATE`. |
| `GET` | `/api/projects/{project_id}/baselines/{baseline_id}/attachments` | Attachments recorded when the baseline was taken (live attachments of its requirements and of all verifications); `deleted: true` for files deleted since. |
| `GET` | `/api/projects/{project_id}/baselines/{baseline_id}/attachments/{attachment_id}/download` | Like the download above, also for files deleted after the baseline. **404** if the attachment is not in that baseline. |

Uploads larger than Rocket's form limits never reach the handler; a JSON **413** catcher answers them. The limits are raised at startup when the per-file maximum needs it, and nginx allows 100 MB on `/api/`.

## Use cases

Use cases with a structured scenario, a shared working draft and approved versions (issue #398) live under `/api/projects/{project_id}/use-cases`. Their routes, document format, draft operations and error codes are described in [use-cases-api.md](use-cases-api.md).

## Error format

Structured errors from `ApiError` responses:

```json
{
  "status": 400,
  "error": "Bad Request",
  "message": "human-readable detail"
}
```

HTTP status matches the error class (400, 401, 403, 404, 409, 410, 422, 500).

For a **500** the message is general: the details are in the server log. A few messages that help the reader stay, such as a storage that is not configured or, for administrators, why a backup failed.

`GET /api/notifications` returns at most 200 items (`limit`, default 50).

## Admin audit logs

Instance-wide (not project-scoped). All four routes require a **global administrator**; other authenticated users receive **403**.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/admin/logs` | JSON `{ items, total, limit, offset }`. Query: `entity_type`, `entity_id`, `user_id`, `action_type`, `project_id`, `since`, `until` (RFC 3339 or `YYYY-MM-DD[THH:MM]`), `limit` (default 50, max 100), `offset`. Each item matches entity activity (`log_id`, `user_id`, `username`, `action_type`, `summary`, `description`, `created_at`, `changes`) plus `entity_type`, `entity_id`, `project_id`. Newest first. |
| `GET` | `/api/admin/logs/export.json` | Same filters; `limit` default/max 10000. JSON attachment `audit-logs.json`. Records an `EXPORT` audit row. |
| `GET` | `/api/admin/logs/stats` | Activity summary. Query: `since`, `until` (same formats as the list; default: the last 30 UTC days ending now; at most 366 days, **400** otherwise or when `since > until`), `entity_type`, `action_type`, `user_id`, `project_id`, `top` (default 10, max 50). Response `{ since, until, total, active_users, by_day: [{ day, count }], by_action: [{ action_type, count }], by_user: [{ user_id, username, count }] }`. `by_day` has one zero-filled entry per UTC day; `by_action` / `by_user` are sorted by count and capped at `top`; `active_users` is not capped. |
| `POST` | `/api/admin/logs/cleanup` | JSON `{ "days": n }` with `n` from 1 to 36500 (**400** otherwise). Response `{ "deleted": <count> }`. Removes rows older than `n` days. |

## Admin database backup

Self-hosted only; requires a **global administrator**.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/admin/backup/info` | `{ attachments_available, attachment_files, attachment_bytes }`: what a backup with files would contain (`attachments_available: false` when attachment storage is not configured). **403** for non-admins, **410** like below. |
| `POST` | `/api/admin/backup` | No body; needs the CSRF header. Query `attachments` (default `true`). Runs `pg_dump --no-owner --no-privileges` against `DATABASE_URL` and returns **200** with `Content-Type: application/gzip` and `Content-Disposition: attachment; filename="marreq-backup_<YYYYMMDD>_<HHMMSS>.tar.gz"`: a tar.gz with `marreq-backup_<…>/database.sql` (plain SQL), `attachments/` (the attachment store, unless `attachments=false` or storage is not configured) and `manifest.json` (`format: "marreq.backup.v1"`, `includes_attachments`, `attachment_files`, `attachment_bytes`). Before issue #341 this was a `.sql.gz`. **403** for non-admins; **410** when the deployment mode disallows backups (`allows_database_backup: false` in `GET /api/meta/deployment`, i.e. cloud); **500** with the `pg_dump` error summary if the dump fails. Success and failure are recorded as `EXPORT` audit rows. The `pg_dump` binary can be overridden with `MARREQ_PG_DUMP`. The Compose nginx allows up to 15 minutes for this route. |

## Admin application cache

Instance-wide (the in-memory cache of the running process); served by both `marreq-server` and `marreq-cloud`. The SPA page is Administration → Cache. Every route except `health` requires a **global administrator**; other authenticated users receive **403**. The `POST` routes take no body and need the CSRF header.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/cache/stats` | `{ total_entries, active_entries, expired_entries, hits, misses, total_requests, hit_rate, miss_rate, average_access_time_ns, total_access_time_ns, last_cleanup, cache_size_bytes }`. `hit_rate` and `miss_rate` are fractions in 0..1. This is the source the SPA uses. |
| `GET` | `/api/cache/recommendations` | `{ recommendations: string[], priority: "high" \| "medium" \| "low", analysis_timestamp }`. |
| `POST` | `/api/cache/clear` | Drops every entry. Response `{ message, timestamp }`. |
| `POST` | `/api/cache/cleanup` | Drops only the expired entries. Response `{ message, cleaned_entries, timestamp }`. |
| `POST` | `/api/cache/reset-counters` | Zeroes the hit/miss counters; entries are kept. Response `{ message, timestamp }`. |
| `GET` | `/api/cache/performance` | Derived metrics (JSON object). Not used by the SPA: `hit_rate_percentage` is the 0..1 fraction rounded to two decimals, not a percentage, and `memory_usage_mb` is not in megabytes. Use `stats` instead. |
| `GET` | `/api/cache/health` | **Public.** `{ status, total_entries, active_entries, expired_entries, memory_usage, cleanup_needed, last_cleanup }`. `memory_usage` is the entry count, and `last_cleanup` is the time of the request. |

## User management

Instance-wide. All routes require a **global administrator** (`users.is_admin`); other authenticated users receive **403**. Mutating routes need the CSRF header like any other SPA write.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/users` | JSON array of users (`id`, `username`, `name`, `email`, `creation_date`, `last_login`, `is_admin`, `email_verified`). Password hashes are never serialized. |
| `GET` | `/api/users/{id}` | One user; **404** if unknown. |
| `POST` | `/api/users` | JSON `{ username, name, email, password, is_admin }` (all required). Response `{ "status": "ok", "id": n }`. **400** for validation, password-policy, or (cloud) admin-promotion errors; **409** when the username/namespace is taken; **410** when the deployment only allows self-registration. |
| `PUT` | `/api/users/{id}` | JSON `{ username, name, email, is_admin }`. Returns the updated user. Username and email are trimmed and lowercased. **400** when changing `is_admin` is disabled in this deployment mode or when an admin removes their own admin flag; **409** when it would leave no administrator or the username is taken. |
| `PUT` | `/api/users/{id}/password` | JSON `{ new_password, confirm_password }`. **204** on success; the target user's sessions are revoked (unless it is the caller). **400** when the passwords differ or violate the password policy (message explains why). Recorded in the audit log without the password. |
| `DELETE` | `/api/users/{id}` | **204** on success. **400** when deleting your own account; **409** for the last administrator or when other records (groups, baselines, saved views, requirements, …) still reference the user. |

## Requirement statement format

`description` on requirements and verifications (create, update, field updates, responses, exports) is **Marreq statement Markdown**: paragraphs separated by a blank line (a single newline is a line break), `- ` / `* ` bulleted and `1. ` numbered lists, `**bold**`, `*italic*` / `_italic_`, `` `code` ``, and `[label](url)` links with `http:`, `https:`, or `mailto:` URLs (others are kept as literal text); `\` escapes a marker character. It is stored and returned as source text; the SPA renders it without HTML (`frontend/src/utils/statementMarkdown.ts`), and ReqIF export converts it to XHTML (`marreq-core/src/rich_text.rs`). The 2000-byte limit counts the Markdown source.

## Full route list

Rocket mounts all JSON routes under `/api` in `marreq-core/src/api/mod.rs` (shared routes) and the deployment crate's `src/routes.rs` (deployment-specific routes). The project [README](../../README.md) includes a human-maintained endpoint summary (requirements, tests, matrix, baselines, MCP audit, etc.).

The consumer-facing OpenAPI contract starts at [`openapi/root.yaml`](openapi/root.yaml); domain modules document its requests, responses and security requirements.

## Server flags (backend)

| Variable | Purpose |
|----------|---------|
| `MARREQ_UI_MODE=api_only` | Do not mount legacy HTML routes (`/`, `/p/...`, `/user/...`). |
| `MARREQ_SERVE_STATIC=0` | Do not serve `/static` from Rocket (SPA container serves assets). Default is off when `api_only`, on otherwise. |

## Docker (Compose frontends)

- **frontend:** nginx on host port **8080** → SPA + `location /api/` → `marreq-server:8000`.
- **frontend-cloud:** nginx on host port **8082** → SPA + `location /api/` → `marreq-cloud:8001` (cloud profile).
- **backend:** Rocket on **8000** or **8001** depending on deployment mode and compose profile.
- **Adminer:** host port **8081** (to avoid clashing with the frontend).

See [`../../docker/README.md`](../../docker/README.md).

## Discussion mutations

Project-scoped requirement and use case comments support revision-checked
`PATCH`, `DELETE`, and permission-controlled history. Existing creation and
list endpoints retain their paths. See [discussion comments](discussion-comments.md)
for request fields, statuses, roles, and idempotent replay behavior.

## Consumer-aware contract verification (#423 / #424)

`docs/developer/openapi/root.yaml` and its domain files are the authoritative wire contract. Only operations used by
frontend or MCP belong in release compatibility checks. A route inventory is not
serialization evidence: `x-marreq-unverified` means the operation still needs an
audit and cannot be used in a releasable consumer bundle. Unconsumed backend
endpoints are outside this contract; adding/changing them does not itself block
an existing consumer.

Selection covers JSON, multipart uploads, downloads, browser navigation,
sessions, OAuth, and Server/Cloud differences. The unconsumed index-status
inventory entry remains outside mandatory consumer compatibility. Newly
consumed operations fail validation until their wire contract is verified.

### Architecture and rationale

The root indexes standard `$ref` path items and components. Edit `paths/<domain>.yaml`
and `schemas/<domain>.yaml`; shared security and error responses live in `components/`.
Requirements history, project settings, notifications and use-case links have their
own modules, matching the backend responsibilities. No bundled snapshot is committed.

`source::load` invokes **Redocly openapi-core 1.34.22**, already used by the type
pipeline and now an exact direct npm dependency with lockfile integrity. The short
`devops/scripts/bundle-openapi.mjs` adapter forbids network/URI references and files outside
the root directory (including symlinks). Redocly resolves the references; errors or
remaining external references fail. Comparison and retained-bundle verification
read self-contained JSON and do not need Node or editable source files.

For a tool that needs one document, generate an ignored, disposable copy:

```sh
node devops/scripts/bundle-openapi.mjs > docs/developer/openapi.yaml
```

Bundling tests check byte determinism, schemas and security metadata, missing
references, circular reference chains, network references and directory escapes.
The modularization was checked against the previous parsed document for exact
semantic equality, including all Marreq extensions. Type declarations are unchanged.

- `marreq-contracts` runs from the pinned DevOps workspace. `source` handles
  editable-document loading; `contract` owns selection, standards validation and
  comparison; `artifact` owns identity/policies; `traffic` checks live evidence.
  `coverage` separates the repository scan, AST/expression handling, transport
  recognition, route matching and call analysis. Path patterns are prepared once
  per file and shared by HTTP/navigation checks; the CLI delegates domain work.
  Focused test modules share a single small wire fixture.
  Serde/serde_yaml_ng parse
  data, `semver` validates versions, `sha2` pins bundle content, and `jsonschema`
  validates actual request/response bodies offline.
- OpenAPI validation and breaking-change analysis use checksum-pinned **oasdiff
  1.34.0**, not a custom JSON Schema subset algorithm. See the upstream
  [breaking-change semantics](https://github.com/oasdiff/oasdiff/blob/main/docs/BREAKING-CHANGES.md).
  Request acceptance and response guarantees are compared in their respective
  directions. Unknown advanced schema semantics fail for the affected selected
  schema; they never silently certify a combination.
- Consumer calls are parsed with the established TypeScript/TSX **tree-sitter**
  grammar. The analyzer follows finite URL helpers, local constants, templates,
  branch alternatives and explicit HTTP methods. It includes awaited generic
  calls, direct fetches, shared transports, multipart/download wrappers, and API
  browser navigation, including location calls and assignments. Unsupported raw
  network transports require an adapter; unknown paths/methods fail; there is no source regex parser,
  source-review checksum or separately maintained full route list.
- The small protocol dependency list covers browser/OAuth callbacks and discovery
  which are not ordinary `fetch` expressions. Its IDs must exist in OpenAPI. All
  other dependencies are discovered from consumer source. The only dynamic href
  link exclusion is `StatementText`'s sanitized user-content link. Login return
  navigation is user-selected, and identity linking follows the URL from its
  audited API response; both existing flows have explicit source associations. It does not exclude
  fetches or fixed API links in that component.
- Compiled Rocket mount tests check every declared consumer operation against
  Server/Cloud registration. Extra backend routes are permitted. Four public
  account routes are Cloud-only; shared deployment capabilities remain runtime
  behavior rather than invented Server/Cloud route differences.
- Standard `openapi-typescript` and the TypeScript compiler emit only schemas
  imported by each consumer and their type dependencies, in sorted order.
  Committed declarations keep Rust/global OpenAPI out of frontend/MCP Docker
  builds. Each consumer owns its minimal build input; the duplicate global type
  snapshots were replaced by independently selected declarations.

The old Python comparator, regex inventory parser, source-review hashes,
generated route JSON and separate reusable workflow were removed. The unrelated
existing requirements-compliance Python script is retained.

### Developer commands

The ordinary Cargo workspace and its coverage run from a plain Marreq clone.
The explicit contract checks use the pinned toolchain from DevOps, Node 22+
and oasdiff. The installer targets Linux x86_64. Other platforms can use the
same pinned upstream version by setting `OASDIFF`.

```sh
scripts/prepare-devops-tools.sh contracts
export PATH="$PWD/devops/target/debug:$HOME/.cache/marreq-contracts:$PATH"
export CONTRACT_CLI="$PWD/devops/target/debug/marreq-contracts"
marreq-contracts validate
marreq-contracts coverage --component frontend
marreq-contracts coverage --component mcp
node devops/scripts/generate-api-types.mjs
node devops/scripts/generate-api-types.mjs --check
export MARREQ_TEST_OPENAPI="$(mktemp)"
node devops/scripts/bundle-openapi.mjs > "$MARREQ_TEST_OPENAPI"
cargo test --locked -p marreq-cloud --features api-contract-tests --test api_contract_inventory
cargo test --locked -p marreq-core --features test-helpers,api-contract-tests --test it
rm "$MARREQ_TEST_OPENAPI"
scripts/test-api-contracts.sh
```

`validate` checks document/policy validity and requires a verified schema for
**every discovered consumer dependency**. `--document-only` checks the document
without certifying consumer coverage; it cannot create a consumer release bundle.
`select` validates the bundled document with the pinned standards engine before
selection/type generation; consumer export validates its selected document too.
Both require verified consumer contracts; there is
no development bypass for an unverified consumer operation.

When adding/changing an HTTP call, update the actual Rocket implementation and
the relevant OpenAPI domain module (and its root index for a new path/schema), then regenerate declarations and extend existing consumer/producer tests.
A new unknown call, unresolved dynamic call, or newly used unverified operation
fails validation. Remove `x-marreq-unverified` only after auditing request defaults,
response nullability/required fields, errors/statuses, media, guards and scopes.
Do not infer a schema from one response or from a TypeScript assertion.

The isolated smoke test runs migrated tmpfs PostgreSQL plus real Server and Cloud
binaries, exercising the actual frontend transport/session flow and MCP HTTP
client. Test processes use a clean directory/environment, loopback addresses and
synthetic credentials; existing `.env`/database/SMTP configuration is excluded.
Transcripts omit headers/cookies and redact login credentials. Default workspace
unit tests can unify `test-helpers`; the separate production-path run is essential.
It validates the recorded exchanges and requires critical evidence from **both**
deployment variants. The existing Rocket integration tests
also assert actual response status, media, required headers and JSON bodies against
OpenAPI. Request mutation tests compare schema acceptance with the real handler
deserializers; report defaults and catalogs use their actual Rust serializers.

### Scope limits

The CLI reports operation and call-site counts; no generated inventory is kept.
Schemas remain reviewed declarations: update them alongside Rust changes and run
the handler/DTO contract checks. Extra backend routes are not completeness blockers.
Exact consumer bundle export also requires committed build configuration, including
Vite settings, rather than just committed source files. Release plans require real
historical evidence as described in the release guide; missing evidence is never
replaced by current main.
The advisory policy is inherited unchanged from `main`, including its
`crypto-bigint` exception tracked in [#425](https://github.com/MarreqSW/Marreq/issues/425).
The newly reported `calamine` advisory RUSTSEC-2026-0436 is fixed with the targeted
0.38.0 update; no additional ignores are introduced. MCP production audit still
reports a moderate advisory below the existing high-severity failure threshold.

Production image regression checks build both `MARREQ_BIN=marreq-server` and
`MARREQ_BIN=marreq-cloud` through `docker/Dockerfile`. The cache layer copies only
product workspace manifests plus stubs. Real sources arrive later. Variant/version/SHA arguments apply after dependency caching. The
runtime copies only the selected backend, migrations and existing operational
scripts. Contract analysis runs outside both backend images. Frontend and MCP images
build from their own inputs and committed declarations.
