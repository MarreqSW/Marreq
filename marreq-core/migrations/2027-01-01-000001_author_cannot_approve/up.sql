-- Separate author and approver, per project (expand phase).
--
-- A project without a row in project_approval_policies, or with
-- author_cannot_approve = false, keeps the current behavior.

CREATE TABLE project_approval_policies (
    project_id INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    author_cannot_approve BOOLEAN NOT NULL DEFAULT false,
    updated_at TIMESTAMP NOT NULL DEFAULT now(),
    updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL
);

COMMENT ON TABLE project_approval_policies IS
    'Per-project approval rules. Absent: no extra rule.';

ALTER TABLE requirement_versions
    ADD COLUMN created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL;

COMMENT ON COLUMN requirement_versions.created_by IS
    'User who wrote this content; a version that only changes the status keeps it. NULL: unknown (older versions and project imports), use author_id';
