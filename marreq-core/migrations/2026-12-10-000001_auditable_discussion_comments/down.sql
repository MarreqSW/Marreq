DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM discussion_comment_revisions) THEN
        RAISE EXCEPTION 'Cannot revert after discussion comments have been edited or deleted; restore a pre-upgrade backup';
    END IF;
END;
$$;

-- Older application versions expect full JSON for completed comment claims.
-- Refuse downgrade when it would leave incompatible stored responses.
DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM mcp_idempotency
        WHERE operation IN ('create_requirement_comment', 'create_use_case_comment')
          AND response_json IS NOT NULL AND NOT (response_json ? 'body')
    ) THEN
        RAISE EXCEPTION 'Cannot revert with comment idempotency receipts; restore a pre-upgrade backup';
    END IF;
END;
$$;

DROP TABLE discussion_comment_revisions;

ALTER TABLE requirement_comments
    DROP COLUMN revision, DROP COLUMN updated_at, DROP COLUMN updated_by,
    DROP COLUMN deleted_at, DROP COLUMN deleted_by;
ALTER TABLE use_case_comments
    DROP COLUMN mcp_idempotency_identity, DROP COLUMN revision, DROP COLUMN updated_at, DROP COLUMN updated_by,
    DROP COLUMN deleted_at, DROP COLUMN deleted_by;
