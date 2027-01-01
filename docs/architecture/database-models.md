# Database Models

What each PostgreSQL table holds, grouped by area. The source of truth is the
set of migrations in
[`marreq-core/migrations/`](../../marreq-core/migrations/); the Diesel schema is
[`marreq-core/src/schema.rs`](../../marreq-core/src/schema.rs) and the Rust types
are in [`marreq-core/src/models/entities.rs`](../../marreq-core/src/models/entities.rs).
For a diagram of the core tables see [Database schema](database-schema.md).

## Accounts and access

| Table | Holds |
|---|---|
| `users` | Accounts: username, name, email, Argon2 `password_hash` (never returned by the API), `is_admin`, `email_verified`. |
| `sessions` | Signed-in browser sessions, by hash of the session token. |
| `login_rate_limits` | Failed login counters. Not in `schema.rs`; see [Database setup](../developer/database-setup.md#login-rate-limit-table). |
| `user_identities` | External accounts (OpenID Connect, OAuth) linked to a user. |
| `email_tokens` | Single-use tokens for email verification and password reset (Cloud), by hash. |
| `user_api_tokens` | API tokens, by hash, optionally limited to one project. |
| `oauth_clients`, `oauth_grants`, `oauth_authorization_codes`, `oauth_access_tokens`, `oauth_refresh_tokens` | Delegated access for remote MCP applications; codes and tokens are stored by hash. |
| `workspaces` | The workspace (URL namespace) of a user. |
| `groups`, `group_members` | Groups of projects and the role of each member: 1 owner, 2 maintainer, 3 contributor, 4 viewer. |
| `logs` | Audit trail: who did what, on which entity, with old and new values. |

## Projects

| Table | Holds |
|---|---|
| `projects` | Name, `slug` (used in URLs), status, owner, group, and when and by whom it was archived. |
| `project_members` | Members and their role: 1 admin, 2 reviewer, 3 author, 4 viewer. |
| `project_reviewers` | The members who may change statuses and approve versions. See [Approval workflow](../developer/testing/approval-workflow-testing.md). |
| `project_approval_policies` | Extra approval rules. `author_cannot_approve` keeps authors from approving their own versions. No row means no extra rule. |
| `project_storage_quotas` | Attachment quota set by an instance administrator, when it differs from the default. |
| `categories`, `applicability`, `verification_methods` | Project catalog. |
| `requirement_status`, `verification_status` | Project statuses. `is_system` marks the initial ones; `outcome` says what a verification status means for the close-out. |
| `custom_field_definitions`, `custom_field_values` | Custom fields, and their value in each requirement version. |
| `saved_views` | Saved requirement filters. A view used by a baseline is locked. |
| `report_templates` | Saved report definitions: `vcd`, `coverage` or `specification`. |
| `notifications`, `notification_preferences` | In-app notifications and each user's choices per project. |

## Requirements

| Table | Holds |
|---|---|
| `requirements` | The requirement itself: its reference code (`stable_code`) and its current version. |
| `requirement_versions` | The content: title, description, justification, status, people, category, applicability and approval (`approval_state`, `reviewed_*`, `approved_*`). `created_by` is who wrote the text; it is empty for older versions and project imports. |
| `requirement_version_links` | Links between versions: parent and child, and other relations. |
| `requirement_version_verification_methods` | Verification methods of a version. |
| `requirement_workflows`, `requirement_workflow_states`, `requirement_workflow_transitions` | The project's requirement workflow: whether it is enabled, its states (one per requirement status) and the allowed `move` and `edit` transitions. |
| `requirement_compliance` | Compliance assessment of a requirement. |
| `requirement_comments` | Discussion comments, with a revision number and edit and deletion marks. |
| `requirement_embeddings`, `embedding_index_queue` | Semantic search index and its queue. |

## Verifications and traceability

| Table | Holds |
|---|---|
| `verifications` | Verifications (tests), with status, method, parent, author and reviewer. |
| `verification_control` | Verification level, stage and evidence reference. |
| `matrix` | Links between requirements and verifications, with the suspect flag, its cause and who cleared it. |

## Use cases

| Table | Holds |
|---|---|
| `use_cases`, `use_case_versions` | The use case and its published versions, each with its approval state. |
| `use_case_drafts` | The shared working draft, one per use case, with a revision number. |
| `use_case_links` | Links from a use case, or one of its steps, to requirements and verifications. |
| `use_case_comments` | Discussion comments, with the same edit and deletion marks as requirement comments. |

`discussion_comment_revisions` keeps the earlier text of edited and deleted
comments of both kinds. Only deleting the project erases it; see
[Discussion comments](../developer/discussion-comments.md).

## Attachments

| Table | Holds |
|---|---|
| `attachments` | One row per uploaded file: the requirement or verification it belongs to, file name, type, size and SHA-256. The bytes are in the attachment store, once per SHA-256. |

Deleting a file sets `deleted_at`. The row and the bytes stay while a baseline
still uses them.

## Baselines

| Table | Holds |
|---|---|
| `baselines` | Name, author, date and, when it was made from a saved view, a copy of the view's definition. |
| `baseline_requirements` | The requirement version the baseline recorded. |
| `baseline_verifications` | A copy of each verification of the project. |
| `baseline_traceability` | A copy of the matrix, with the suspect flags. |
| `baseline_use_cases`, `baseline_use_case_links` | The use case versions and a copy of their links. |
| `baseline_attachments` | The files that were attached at that moment. |

Comments are not part of a baseline.

## Changing the schema

Add a new migration; never edit a released one. See
[Database migrations](../developer/database-migrations.md) for the rules and for
how to apply migrations in development and production.
