# Statuses

Statuses belong to a project: each project has its own rows in
`requirement_status` and `verification_status`, and administrators can rename
them or add more. The code that gives them meaning is in
[`marreq-core/src/status_enums.rs`](../../marreq-core/src/status_enums.rs) and
[`marreq-core/src/requirement_workflow.rs`](../../marreq-core/src/requirement_workflow.rs).

Never rely on a numeric status id: ids differ between projects.

## Requirement statuses

`ProjectService::create` gives a new project six statuses, then sets up the
default workflow, which renames four of them:

| Created as | First tag | In the default workflow |
|---|---|---|
| Draft | `Drf` | Draft |
| Proposal | `Pro` | In review |
| Accepted | `Acc` | Approved |
| Finished | `Fsh` | Verified |
| Rejected | `Rej` | Rejected |
| Cancelled | `Can` | Obsolete |

With the workflow enabled, the statuses are its states: the workflow says which
changes are allowed, who can make them and which approval a requirement takes.
Projects created before the workflow keep the first column, and only project
reviewers change the status, until an administrator adopts the workflow. See
[Requirement workflow](../user-manual/user-manual.md#81-requirement-workflow)
and the [HTTP API contract](../developer/http-api-contract.md).

A requirement's **approval** (draft, reviewed, approved) is stored apart from its
status, on each version.

## Verification statuses

New projects start with Passed, Failed, Pending and In Progress. Each status has
an `outcome` (`passed`, `failed`, `in_progress` or `not_run`), and the
verification close-out uses the outcome, not the title. A status created
without an outcome gets one guessed from its title, or `not_run`.

Only project reviewers can change the status of a verification.

## Project statuses

A project is Active, Completed, OnHold or Cancelled. Archiving is separate: an
archived project is read-only whatever its status.

## Tests

```bash
cargo test -p marreq-core --lib status_enums
cargo test -p marreq-core --lib requirement_workflow
```
