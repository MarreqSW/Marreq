# Discussion comments

Requirement and use case discussions are flat chronological lists. Requirement
comments may target a version. Use case comments may also target a step or
condition using its stable element ID. Neither model has a reply relation or
owns attachments. Entity attachments use the existing independent authorization
and retention rules. Text links in a comment cannot grant access to attachments.

The requirement repository list supplies the REST API, Excel, ReqIF (including
new baseline exports), and project bundles. The use case list supplies the
discussion and element counts. Neither list caches comments. MCP uses the
project-scoped REST API. Comment creation replay has separate persisted state.
Mention and comment-added notifications historically contained excerpts. The
audit event for classic requirement comment creation contains metadata only.

The mutation boundary is the project-scoped REST resource and a shared
transaction in the comment repository. The transaction verifies the parent,
actor, project membership, recorded version, and expected revision. Current
comments and prior revisions are stored separately. Exports and MCP use the
same visible repository results as ordinary discussion reads.

## Project permissions

| Actor | Edit | Delete | Read restricted history |
| --- | --- | --- | --- |
| Author with project write permission | Own | Own | Requires history permission |
| Other member with project write permission | No | No | Requires history permission |
| View-only member | No | No | No |
| Project administrator or site administrator | Own | Any | Yes |
| Former member or non-member | No | No | No |
| Unauthenticated caller | No | No | No |

Project owners and managers use their existing effective project role.
`ModerateComments` and `ViewCommentHistory` are granted to the project Admin
role. Site administrators follow the existing site-wide project policy.
Archives block every mutation, including moderation. When
`LOCK_APPROVED_VERSION_COMMENTS` is enabled, comments associated with an
approved version are read-only. General comments retain their independent
association. Restricted history remains readable in archived projects by
authorized administrators.

Sessions use the standard CSRF fairing for writes. Project-scoped API tokens
remain limited to their project. Delegated OAuth additionally requires
`requirements:write` or `use_cases:write` for mutation and the corresponding
`:read` scope for history. PostgreSQL locks the project, actor, membership,
credential, comment, and associated version rows used to decide a mutation.
Actor and parent associations come from authenticated state and persisted rows.

## API behavior

The resource is `/api/projects/{project_id}/requirements/{parent_id}/comments/{comment_id}`
or `/api/projects/{project_id}/use-cases/{parent_id}/comments/{comment_id}`.

- `PATCH` accepts `{"expected_revision":1,"body":"Revised comment"}` and returns
  the current body, revision and modification timestamp. Whitespace is trimmed.
  An identical body with a matching revision makes no changes.
- `DELETE ?expected_revision=1` returns **204**. The deleted row retains its ID
  and associations, and its body is cleared. Flat lists can omit it because
  they have no reply links.
- A stale revision or an already deleted comment returns **409**. The caller
  must load the current comment and explicitly submit another edit. Repeated
  deletion makes no changes and returns **409**.
- `GET .../{comment_id}/history` returns ascending revisions to the authorized
  caller. The deletion revision records its actor and time and has a null body.
  This endpoint and ordinary comment responses carry `Cache-Control: no-store`.

Existing list and creation routes expose optional contract fields `revision`,
`updated_at`, `can_edit`, and `can_delete`. Capability flags are advisory.
Creation idempotency receipts contain only the comment ID. Replays resolve the
current visible record for the original target and caller, and return **404**
after deletion. Ordinary discussion, Excel, ReqIF, and bundle outputs exclude
deleted comments. These restrictions also apply to newly requested exports of
existing baselines. Previously downloaded files and separately delivered email
cannot be recalled.

## Database, audit, and notifications

Migration `2026-12-10-000001_auditable_discussion_comments` adds nullable
revision and actor/timestamp columns to both comment tables. A null revision
means logical revision 1. This preserves existing rows, authorship, and creation
timestamps without a data backfill. The migration adds
`discussion_comment_revisions` and a unique use case creation idempotency ID.

The repository appends the previous body and its metadata when a comment first
changes and on every later mutation. It also writes an event to `logs` with
the operation, actor, principal type, project, entity, and revision transition.
Generic audit events carry no body. Prior revisions survive ordinary parent
deletion. The history endpoint requires a current parent, and explicit project
purge removes stored bodies. Metadata follows the existing audit retention
policy. Application code only inserts historical revisions except during that
purge. Database operators retain their normal direct SQL privileges.

Creation still sends comment-added and mention notices under existing
notification policies. Editing computes new mentions against the previous body
and inserts eligible in-app notices in the same transaction. Unchanged mentions
are skipped. External mail uses the existing best-effort delivery after commit
and carries a generic subject. A process failure after commit can prevent email
delivery. The in-app inbox suppresses excerpts, including legacy excerpts, and
filters discussion notices by current project access. Existing notices link to
the parent discussion. On mutation, the transaction clears older excerpts for
the parent and compacts matching legacy idempotency receipts. Old notices lack
comment IDs, so excerpt cleanup applies to the whole parent.

The upgrade is additive. Complete the application rollout before allowing
comment writes so every instance understands the receipt format and the deleted
row filter. The down migration refuses to discard recorded revisions or compact
creation receipts. A schema downgrade after use requires restoring a pre-upgrade
backup. Restoration of an individual deleted comment is unavailable.
