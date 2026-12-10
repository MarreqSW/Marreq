-- An untouched comment has a logical revision of 1, including pre-upgrade rows.
ALTER TABLE requirement_comments
    ADD COLUMN revision INTEGER CHECK (revision > 1),
    ADD COLUMN updated_at TIMESTAMP,
    ADD COLUMN updated_by INTEGER,
    ADD COLUMN deleted_at TIMESTAMP,
    ADD COLUMN deleted_by INTEGER,
    ADD CHECK ((updated_at IS NULL) = (updated_by IS NULL)),
    ADD CHECK ((deleted_at IS NULL) = (deleted_by IS NULL)),
    ADD CHECK (deleted_at IS NULL OR body = ''),
    ADD CHECK ((revision IS NULL) = (updated_at IS NULL AND deleted_at IS NULL));

ALTER TABLE use_case_comments
    ADD COLUMN mcp_idempotency_identity TEXT UNIQUE,
    ADD COLUMN revision INTEGER CHECK (revision > 1),
    ADD COLUMN updated_at TIMESTAMP,
    ADD COLUMN updated_by INTEGER,
    ADD COLUMN deleted_at TIMESTAMP,
    ADD COLUMN deleted_by INTEGER,
    ADD CHECK ((updated_at IS NULL) = (updated_by IS NULL)),
    ADD CHECK ((deleted_at IS NULL) = (deleted_by IS NULL)),
    ADD CHECK (deleted_at IS NULL OR body = ''),
    ADD CHECK ((revision IS NULL) = (updated_at IS NULL AND deleted_at IS NULL));

-- Retain preimages across ordinary parent/version deletion. Only project purge
-- erases them. Actor and parent IDs are historical values.
CREATE TABLE discussion_comment_revisions (
    discussion_kind TEXT NOT NULL CHECK (discussion_kind IN ('requirement', 'use_case')),
    comment_id INTEGER NOT NULL,
    revision INTEGER NOT NULL CHECK (revision > 0),
    project_id INTEGER NOT NULL REFERENCES projects(id),
    parent_id INTEGER NOT NULL,
    version_id INTEGER,
    element_id TEXT,
    body TEXT NOT NULL,
    actor_id INTEGER NOT NULL,
    recorded_at TIMESTAMP NOT NULL,
    PRIMARY KEY (discussion_kind, comment_id, revision)
);
CREATE INDEX discussion_comment_revisions_project ON discussion_comment_revisions(project_id);
