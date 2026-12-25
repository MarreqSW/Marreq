-- Configurable requirement workflow (expand phase).
--
-- A project's requirement statuses become the states of its workflow. The
-- workflow is stored beside the status catalog, so existing columns,
-- constraints and the behavior of retained binaries do not change. A project
-- without a row in requirement_workflows, or with enabled = false, keeps the
-- legacy behavior: any status change is allowed and approval is separate.

CREATE TABLE requirement_workflows (
    project_id INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    enabled BOOLEAN NOT NULL DEFAULT false,
    updated_at TIMESTAMP NOT NULL DEFAULT now(),
    updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL
);

COMMENT ON TABLE requirement_workflows IS
    'Per-project requirement workflow switch. Absent or disabled: legacy status and approval behavior.';

CREATE TABLE requirement_workflow_states (
    status_id INTEGER PRIMARY KEY REFERENCES requirement_status(id) ON DELETE CASCADE,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    approval_level VARCHAR(20) NULL,
    is_initial BOOLEAN NOT NULL DEFAULT false,
    is_final BOOLEAN NOT NULL DEFAULT false,
    requires_closed_out BOOLEAN NOT NULL DEFAULT false,
    position INTEGER NOT NULL DEFAULT 0,
    canvas_x REAL NULL,
    canvas_y REAL NULL,
    CONSTRAINT requirement_workflow_states_approval_level_check
        CHECK (approval_level IS NULL OR approval_level IN ('draft', 'reviewed', 'approved'))
);

COMMENT ON COLUMN requirement_workflow_states.approval_level IS
    'Approval state a version takes when it enters this state; NULL keeps the previous version''s approval on moves and means draft after an edit';
COMMENT ON COLUMN requirement_workflow_states.requires_closed_out IS
    'Entering this state requires a closed verification close-out';

CREATE INDEX idx_requirement_workflow_states_project_id
    ON requirement_workflow_states(project_id);
CREATE UNIQUE INDEX requirement_workflow_states_one_initial
    ON requirement_workflow_states(project_id) WHERE is_initial;

CREATE TABLE requirement_workflow_transitions (
    id SERIAL PRIMARY KEY,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    from_status_id INTEGER NOT NULL REFERENCES requirement_status(id) ON DELETE CASCADE,
    to_status_id INTEGER NOT NULL REFERENCES requirement_status(id) ON DELETE CASCADE,
    kind VARCHAR(8) NOT NULL,
    label VARCHAR(80) NOT NULL DEFAULT '',
    reviewers_only BOOLEAN NOT NULL DEFAULT false,
    requires_reason BOOLEAN NOT NULL DEFAULT false,
    position INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT requirement_workflow_transitions_kind_check
        CHECK (kind IN ('move', 'edit')),
    CONSTRAINT requirement_workflow_transitions_move_changes_state
        CHECK (kind = 'edit' OR from_status_id <> to_status_id)
);

COMMENT ON COLUMN requirement_workflow_transitions.kind IS
    'move: a status change without editing the text; edit: where a new version starts after its text is edited';
COMMENT ON COLUMN requirement_workflow_transitions.label IS
    'Action name for a move, or the change kind an editor picks for an edit outcome';

CREATE INDEX idx_requirement_workflow_transitions_project_id
    ON requirement_workflow_transitions(project_id);
CREATE UNIQUE INDEX requirement_workflow_transitions_unique_move
    ON requirement_workflow_transitions(from_status_id, to_status_id) WHERE kind = 'move';
CREATE UNIQUE INDEX requirement_workflow_transitions_unique_edit
    ON requirement_workflow_transitions(from_status_id, label) WHERE kind = 'edit';
