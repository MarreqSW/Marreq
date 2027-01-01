// @generated automatically by Diesel CLI.

pub mod sql_types {
    #[derive(diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "tsvector", schema = "pg_catalog"))]
    pub struct Tsvector;
}

diesel::table! {
    oauth_clients (client_id) {
        client_id -> Varchar,
        name -> Varchar,
        redirect_uris -> Jsonb,
        created_at -> Timestamp,
    }
}

diesel::table! {
    oauth_grants (id) {
        id -> Int4,
        user_id -> Int4,
        client_id -> Varchar,
        scopes -> Array<Text>,
        resource -> Varchar,
        created_at -> Timestamp,
        updated_at -> Timestamp,
        last_used_at -> Nullable<Timestamp>,
        revoked_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    oauth_authorization_codes (code_hash) {
        code_hash -> Varchar,
        grant_id -> Int4,
        client_id -> Varchar,
        redirect_uri -> Varchar,
        code_challenge -> Varchar,
        scopes -> Array<Text>,
        resource -> Varchar,
        expires_at -> Timestamp,
        used_at -> Nullable<Timestamp>,
        created_at -> Timestamp,
    }
}

diesel::table! {
    oauth_access_tokens (token_hash) {
        token_hash -> Varchar,
        grant_id -> Int4,
        client_id -> Varchar,
        scopes -> Array<Text>,
        resource -> Varchar,
        expires_at -> Timestamp,
        created_at -> Timestamp,
        last_used_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    oauth_refresh_tokens (token_hash) {
        token_hash -> Varchar,
        family_id -> Varchar,
        grant_id -> Int4,
        client_id -> Varchar,
        scopes -> Array<Text>,
        resource -> Varchar,
        expires_at -> Timestamp,
        created_at -> Timestamp,
        used_at -> Nullable<Timestamp>,
        revoked_at -> Nullable<Timestamp>,
        replaced_by_hash -> Nullable<Varchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    applicability (id) {
        id -> Int4,
        title -> Varchar,
        description -> Varchar,
        tag -> Varchar,
        project_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    attachments (id) {
        id -> Int4,
        project_id -> Int4,
        #[max_length = 20]
        entity_type -> Varchar,
        entity_id -> Int4,
        #[max_length = 64]
        sha256 -> Bpchar,
        size_bytes -> Int8,
        #[max_length = 255]
        original_filename -> Varchar,
        #[max_length = 100]
        content_type -> Varchar,
        uploaded_by -> Nullable<Int4>,
        created_at -> Timestamp,
        deleted_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_attachments (baseline_id, attachment_id) {
        baseline_id -> Int4,
        attachment_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_requirements (baseline_id, requirement_id) {
        baseline_id -> Int4,
        requirement_id -> Int4,
        version_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_traceability (baseline_id, requirement_id, verification_id) {
        baseline_id -> Int4,
        requirement_id -> Int4,
        verification_id -> Int4,
        suspect -> Bool,
        suspect_at -> Nullable<Timestamp>,
        suspect_reason -> Nullable<Text>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_use_case_links (id) {
        id -> Int4,
        baseline_id -> Int4,
        use_case_id -> Int4,
        #[max_length = 40]
        element_id -> Nullable<Varchar>,
        requirement_id -> Nullable<Int4>,
        verification_id -> Nullable<Int4>,
        suspect -> Bool,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_use_cases (baseline_id, use_case_id) {
        baseline_id -> Int4,
        use_case_id -> Int4,
        version_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baseline_verifications (baseline_id, verification_id) {
        baseline_id -> Int4,
        verification_id -> Int4,
        name -> Varchar,
        reference_code -> Varchar,
        description -> Varchar,
        source -> Varchar,
        status_id -> Int4,
        parent_id -> Nullable<Int4>,
        project_id -> Int4,
        verification_method_id -> Nullable<Int4>,
        author_id -> Int4,
        reviewer_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    baselines (id) {
        id -> Int4,
        project_id -> Int4,
        #[max_length = 255]
        name -> Varchar,
        description -> Nullable<Text>,
        created_at -> Timestamp,
        created_by -> Int4,
        source_saved_view_id -> Nullable<Int4>,
        source_view_definition -> Nullable<Jsonb>,
        #[max_length = 64]
        mcp_idempotency_identity -> Nullable<Bpchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    categories (id) {
        id -> Int4,
        title -> Varchar,
        description -> Varchar,
        tag -> Varchar,
        project_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    custom_field_definitions (id) {
        id -> Int4,
        project_id -> Int4,
        #[max_length = 255]
        label -> Varchar,
        #[max_length = 20]
        field_type -> Varchar,
        enum_values -> Nullable<Jsonb>,
        sort_order -> Int4,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    custom_field_values (requirement_version_id, custom_field_definition_id) {
        requirement_version_id -> Int4,
        custom_field_definition_id -> Int4,
        value -> Nullable<Text>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    discussion_comment_revisions (discussion_kind, comment_id, revision) {
        discussion_kind -> Text,
        comment_id -> Int4,
        revision -> Int4,
        project_id -> Int4,
        parent_id -> Int4,
        version_id -> Nullable<Int4>,
        element_id -> Nullable<Text>,
        body -> Text,
        actor_id -> Int4,
        recorded_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    email_tokens (id) {
        id -> Int4,
        user_id -> Int4,
        #[max_length = 128]
        token_hash -> Varchar,
        #[max_length = 32]
        purpose -> Varchar,
        expires_at -> Timestamp,
        used_at -> Nullable<Timestamp>,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    embedding_index_queue (id) {
        id -> Int4,
        requirement_id -> Int4,
        project_id -> Int4,
        #[max_length = 20]
        status -> Varchar,
        error_message -> Nullable<Text>,
        created_at -> Timestamp,
        processed_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    group_members (group_id, user_id) {
        group_id -> Int4,
        user_id -> Int4,
        role -> Int4,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    groups (id) {
        id -> Int4,
        #[max_length = 255]
        name -> Varchar,
        #[max_length = 255]
        slug -> Varchar,
        description -> Nullable<Text>,
        owner_id -> Nullable<Int4>,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    logs (log_id) {
        log_id -> Int4,
        user_id -> Int4,
        #[max_length = 50]
        action_type -> Varchar,
        #[max_length = 50]
        entity_type -> Varchar,
        entity_id -> Nullable<Int4>,
        project_id -> Nullable<Int4>,
        old_values -> Nullable<Text>,
        new_values -> Nullable<Text>,
        description -> Nullable<Text>,
        #[max_length = 45]
        ip_address -> Nullable<Varchar>,
        user_agent -> Nullable<Text>,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    matrix (req_id, verification_id) {
        req_id -> Int4,
        verification_id -> Int4,
        creation_date -> Timestamp,
        project_id -> Int4,
        suspect -> Bool,
        suspect_at -> Nullable<Timestamp>,
        suspect_reason -> Nullable<Text>,
        cleared_by -> Nullable<Int4>,
        cleared_at -> Nullable<Timestamp>,
        triggering_version_id -> Nullable<Int4>,
        triggering_user_id -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    notification_preferences (id) {
        id -> Int4,
        user_id -> Int4,
        project_id -> Int4,
        notify_in_app -> Bool,
        notify_email -> Bool,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    notifications (id) {
        id -> Int4,
        user_id -> Int4,
        project_id -> Nullable<Int4>,
        #[max_length = 50]
        notification_type -> Varchar,
        #[max_length = 255]
        title -> Varchar,
        body -> Nullable<Text>,
        #[max_length = 50]
        entity_type -> Nullable<Varchar>,
        entity_id -> Nullable<Int4>,
        actor_id -> Nullable<Int4>,
        read -> Bool,
        emailed -> Bool,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    project_members (project_id, user_id) {
        project_id -> Int4,
        user_id -> Int4,
        role -> Int4,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    project_approval_policies (project_id) {
        project_id -> Int4,
        author_cannot_approve -> Bool,
        updated_at -> Timestamp,
        updated_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    project_reviewers (project_id, user_id) {
        project_id -> Int4,
        user_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    project_storage_quotas (project_id) {
        project_id -> Int4,
        quota_bytes -> Int8,
        updated_by -> Nullable<Int4>,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    projects (id) {
        id -> Int4,
        #[max_length = 255]
        name -> Varchar,
        description -> Nullable<Text>,
        creation_date -> Nullable<Timestamp>,
        update_date -> Nullable<Timestamp>,
        #[max_length = 50]
        status -> Varchar,
        owner_id -> Nullable<Int4>,
        #[max_length = 255]
        slug -> Varchar,
        group_id -> Nullable<Int4>,
        archived_at -> Nullable<Timestamp>,
        archived_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    report_templates (id) {
        id -> Int4,
        project_id -> Int4,
        owner_id -> Int4,
        #[max_length = 120]
        name -> Varchar,
        #[max_length = 20]
        report_type -> Varchar,
        #[max_length = 20]
        visibility -> Varchar,
        definition -> Jsonb,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_comments (id) {
        id -> Int4,
        requirement_id -> Int4,
        requirement_version_id -> Nullable<Int4>,
        author_id -> Int4,
        body -> Text,
        created_at -> Timestamp,
        #[max_length = 64]
        mcp_idempotency_identity -> Nullable<Bpchar>,
        revision -> Nullable<Int4>,
        updated_at -> Nullable<Timestamp>,
        updated_by -> Nullable<Int4>,
        deleted_at -> Nullable<Timestamp>,
        deleted_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_compliance (requirement_id) {
        requirement_id -> Int4,
        project_id -> Int4,
        #[max_length = 2]
        compliance -> Bpchar,
        note -> Nullable<Text>,
        set_by -> Nullable<Int4>,
        set_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_embeddings (requirement_id) {
        requirement_id -> Int4,
        project_id -> Int4,
        embedding -> Nullable<Vector>,
        #[max_length = 100]
        embedding_model -> Varchar,
        #[max_length = 64]
        content_hash -> Varchar,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_status (id) {
        id -> Int4,
        title -> Varchar,
        description -> Varchar,
        tag -> Varchar,
        project_id -> Int4,
        is_system -> Bool,
        #[max_length = 20]
        tag_color -> Nullable<Varchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_version_links (id) {
        id -> Int4,
        source_version_id -> Int4,
        target_version_id -> Int4,
        #[max_length = 32]
        link_type -> Varchar,
        rationale -> Nullable<Text>,
        project_id -> Int4,
        created_at -> Timestamp,
        metadata -> Nullable<Jsonb>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_version_verification_methods (requirement_version_id, verification_method_id) {
        requirement_version_id -> Int4,
        verification_method_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;
    use super::sql_types::Tsvector;

    requirement_versions (id) {
        id -> Int4,
        requirement_id -> Int4,
        title -> Varchar,
        description -> Varchar,
        status_id -> Int4,
        author_id -> Int4,
        reviewer_id -> Int4,
        category_id -> Int4,
        applicability_id -> Int4,
        justification -> Nullable<Text>,
        deadline_date -> Nullable<Timestamp>,
        created_at -> Timestamp,
        search_vector -> Nullable<Tsvector>,
        #[max_length = 20]
        approval_state -> Varchar,
        approved_by -> Nullable<Int4>,
        approved_at -> Nullable<Timestamp>,
        reviewed_by -> Nullable<Int4>,
        reviewed_at -> Nullable<Timestamp>,
        created_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_workflow_states (status_id) {
        status_id -> Int4,
        project_id -> Int4,
        #[max_length = 20]
        approval_level -> Nullable<Varchar>,
        is_initial -> Bool,
        is_final -> Bool,
        requires_closed_out -> Bool,
        position -> Int4,
        canvas_x -> Nullable<Float4>,
        canvas_y -> Nullable<Float4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_workflow_transitions (id) {
        id -> Int4,
        project_id -> Int4,
        from_status_id -> Int4,
        to_status_id -> Int4,
        #[max_length = 8]
        kind -> Varchar,
        #[max_length = 80]
        label -> Varchar,
        reviewers_only -> Bool,
        requires_reason -> Bool,
        position -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirement_workflows (project_id) {
        project_id -> Int4,
        enabled -> Bool,
        updated_at -> Timestamp,
        updated_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    requirements (id) {
        id -> Int4,
        project_id -> Int4,
        stable_code -> Varchar,
        current_version_id -> Nullable<Int4>,
        first_created_at -> Timestamp,
        #[max_length = 64]
        mcp_idempotency_identity -> Nullable<Bpchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    saved_views (id) {
        id -> Int4,
        project_id -> Int4,
        owner_id -> Int4,
        #[max_length = 255]
        name -> Varchar,
        description -> Nullable<Text>,
        #[max_length = 20]
        visibility -> Varchar,
        definition -> Jsonb,
        locked -> Bool,
        locked_at -> Nullable<Timestamp>,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    sessions (token_hash) {
        #[max_length = 64]
        token_hash -> Bpchar,
        user_id -> Int4,
        created_at -> Timestamp,
        expires_at -> Timestamp,
        last_seen_at -> Timestamp,
        user_agent -> Nullable<Text>,
        ip_addr -> Nullable<Text>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    use_case_comments (id) {
        id -> Int4,
        use_case_id -> Int4,
        use_case_version_id -> Nullable<Int4>,
        #[max_length = 40]
        element_id -> Nullable<Varchar>,
        author_id -> Int4,
        body -> Text,
        created_at -> Timestamp,
        mcp_idempotency_identity -> Nullable<Text>,
        revision -> Nullable<Int4>,
        updated_at -> Nullable<Timestamp>,
        updated_by -> Nullable<Int4>,
        deleted_at -> Nullable<Timestamp>,
        deleted_by -> Nullable<Int4>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    use_case_drafts (use_case_id) {
        use_case_id -> Int4,
        base_version_id -> Nullable<Int4>,
        document -> Jsonb,
        revision -> Int4,
        updated_by -> Nullable<Int4>,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    use_case_links (id) {
        id -> Int4,
        project_id -> Int4,
        use_case_id -> Int4,
        #[max_length = 40]
        element_id -> Nullable<Varchar>,
        requirement_id -> Nullable<Int4>,
        verification_id -> Nullable<Int4>,
        linked_requirement_version_id -> Nullable<Int4>,
        rationale -> Nullable<Text>,
        suspect -> Bool,
        suspect_at -> Nullable<Timestamp>,
        suspect_reason -> Nullable<Text>,
        triggering_version_id -> Nullable<Int4>,
        triggering_user_id -> Nullable<Int4>,
        cleared_by -> Nullable<Int4>,
        cleared_at -> Nullable<Timestamp>,
        created_by -> Nullable<Int4>,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    use_case_versions (id) {
        id -> Int4,
        use_case_id -> Int4,
        version_number -> Int4,
        document -> Jsonb,
        #[max_length = 255]
        title -> Varchar,
        #[max_length = 255]
        primary_actor -> Nullable<Varchar>,
        #[max_length = 16]
        approval_state -> Varchar,
        reviewed_by -> Nullable<Int4>,
        reviewed_at -> Nullable<Timestamp>,
        approved_by -> Nullable<Int4>,
        approved_at -> Nullable<Timestamp>,
        change_note -> Nullable<Text>,
        created_by -> Nullable<Int4>,
        created_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    use_cases (id) {
        id -> Int4,
        project_id -> Int4,
        #[max_length = 50]
        reference_code -> Varchar,
        current_version_id -> Nullable<Int4>,
        created_by -> Nullable<Int4>,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    user_api_tokens (id) {
        id -> Int4,
        user_id -> Int4,
        #[max_length = 64]
        token_hash -> Varchar,
        #[max_length = 255]
        name -> Nullable<Varchar>,
        project_id -> Nullable<Int4>,
        created_at -> Timestamp,
        last_used_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    users (id) {
        id -> Int4,
        username -> Varchar,
        name -> Varchar,
        email -> Varchar,
        creation_date -> Timestamp,
        last_login -> Timestamp,
        #[max_length = 255]
        password_hash -> Nullable<Varchar>,
        is_admin -> Bool,
        email_verified -> Bool,
    }
}

diesel::table! {
    user_identities (id) {
        id -> Int4,
        user_id -> Int4,
        provider_key -> Varchar,
        issuer -> Varchar,
        subject -> Varchar,
        created_at -> Timestamp,
        last_login_at -> Nullable<Timestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    verification_methods (id) {
        id -> Int4,
        title -> Varchar,
        description -> Varchar,
        tag -> Varchar,
        project_id -> Int4,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    verification_control (verification_id) {
        verification_id -> Int4,
        project_id -> Int4,
        #[max_length = 40]
        verification_level -> Nullable<Varchar>,
        #[max_length = 40]
        verification_stage -> Nullable<Varchar>,
        evidence_reference -> Nullable<Text>,
        updated_by -> Nullable<Int4>,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    verification_status (id) {
        id -> Int4,
        title -> Varchar,
        description -> Varchar,
        tag -> Varchar,
        project_id -> Int4,
        is_system -> Bool,
        #[max_length = 20]
        tag_color -> Nullable<Varchar>,
        #[max_length = 12]
        outcome -> Varchar,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    verifications (id) {
        id -> Int4,
        name -> Varchar,
        reference_code -> Varchar,
        description -> Varchar,
        source -> Varchar,
        status_id -> Int4,
        parent_id -> Nullable<Int4>,
        project_id -> Int4,
        verification_method_id -> Nullable<Int4>,
        author_id -> Int4,
        reviewer_id -> Int4,
        status_set_by -> Nullable<Int4>,
        status_set_at -> Nullable<Timestamp>,
        #[max_length = 64]
        mcp_idempotency_identity -> Nullable<Bpchar>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use pgvector::sql_types::*;

    workspaces (id) {
        id -> Int4,
        #[max_length = 255]
        slug -> Varchar,
        #[max_length = 255]
        name -> Varchar,
        owner_user_id -> Int4,
        #[max_length = 32]
        kind -> Varchar,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::joinable!(applicability -> projects (project_id));
diesel::joinable!(attachments -> projects (project_id));
diesel::joinable!(attachments -> users (uploaded_by));
diesel::joinable!(baseline_attachments -> attachments (attachment_id));
diesel::joinable!(baseline_attachments -> baselines (baseline_id));
diesel::joinable!(baseline_requirements -> baselines (baseline_id));
diesel::joinable!(baseline_requirements -> requirement_versions (version_id));
diesel::joinable!(baseline_requirements -> requirements (requirement_id));
diesel::joinable!(baseline_traceability -> baselines (baseline_id));
diesel::joinable!(baseline_traceability -> requirements (requirement_id));
diesel::joinable!(baseline_traceability -> verifications (verification_id));
diesel::joinable!(baseline_verifications -> baselines (baseline_id));
diesel::joinable!(baseline_verifications -> projects (project_id));
diesel::joinable!(baselines -> projects (project_id));
diesel::joinable!(baselines -> saved_views (source_saved_view_id));
diesel::joinable!(baselines -> users (created_by));
diesel::joinable!(categories -> projects (project_id));
diesel::joinable!(custom_field_definitions -> projects (project_id));
diesel::joinable!(custom_field_values -> custom_field_definitions (custom_field_definition_id));
diesel::joinable!(custom_field_values -> requirement_versions (requirement_version_id));
diesel::joinable!(discussion_comment_revisions -> projects (project_id));
diesel::joinable!(email_tokens -> users (user_id));
diesel::joinable!(embedding_index_queue -> projects (project_id));
diesel::joinable!(embedding_index_queue -> requirements (requirement_id));
diesel::joinable!(group_members -> groups (group_id));
diesel::joinable!(group_members -> users (user_id));
diesel::joinable!(groups -> users (owner_id));
diesel::joinable!(logs -> projects (project_id));
diesel::joinable!(logs -> users (user_id));
diesel::joinable!(matrix -> projects (project_id));
diesel::joinable!(matrix -> requirement_versions (triggering_version_id));
diesel::joinable!(matrix -> requirements (req_id));
diesel::joinable!(matrix -> verifications (verification_id));
diesel::joinable!(notification_preferences -> projects (project_id));
diesel::joinable!(notification_preferences -> users (user_id));
diesel::joinable!(notifications -> projects (project_id));
diesel::joinable!(oauth_access_tokens -> oauth_clients (client_id));
diesel::joinable!(oauth_access_tokens -> oauth_grants (grant_id));
diesel::joinable!(oauth_authorization_codes -> oauth_clients (client_id));
diesel::joinable!(oauth_authorization_codes -> oauth_grants (grant_id));
diesel::joinable!(oauth_grants -> oauth_clients (client_id));
diesel::joinable!(oauth_grants -> users (user_id));
diesel::joinable!(oauth_refresh_tokens -> oauth_clients (client_id));
diesel::joinable!(oauth_refresh_tokens -> oauth_grants (grant_id));
diesel::joinable!(project_members -> projects (project_id));
diesel::joinable!(project_members -> users (user_id));
diesel::joinable!(project_approval_policies -> projects (project_id));
diesel::joinable!(project_approval_policies -> users (updated_by));
diesel::joinable!(project_reviewers -> projects (project_id));
diesel::joinable!(project_reviewers -> users (user_id));
diesel::joinable!(project_storage_quotas -> projects (project_id));
diesel::joinable!(project_storage_quotas -> users (updated_by));
diesel::joinable!(projects -> groups (group_id));
diesel::joinable!(projects -> users (owner_id));
diesel::joinable!(requirement_comments -> requirement_versions (requirement_version_id));
diesel::joinable!(requirement_comments -> requirements (requirement_id));
diesel::joinable!(requirement_comments -> users (author_id));
diesel::joinable!(requirement_embeddings -> projects (project_id));
diesel::joinable!(requirement_embeddings -> requirements (requirement_id));
diesel::joinable!(requirement_status -> projects (project_id));
diesel::joinable!(requirement_version_links -> projects (project_id));
diesel::joinable!(requirement_version_verification_methods -> requirement_versions (requirement_version_id));
diesel::joinable!(requirement_version_verification_methods -> verification_methods (verification_method_id));
diesel::joinable!(requirement_versions -> applicability (applicability_id));
diesel::joinable!(requirement_versions -> categories (category_id));
diesel::joinable!(requirement_versions -> requirement_status (status_id));
diesel::joinable!(requirements -> projects (project_id));
diesel::joinable!(requirement_workflow_states -> projects (project_id));
diesel::joinable!(requirement_workflow_states -> requirement_status (status_id));
diesel::joinable!(requirement_workflow_transitions -> projects (project_id));
diesel::joinable!(requirement_workflows -> projects (project_id));
diesel::joinable!(saved_views -> projects (project_id));
diesel::joinable!(saved_views -> users (owner_id));
diesel::joinable!(sessions -> users (user_id));
diesel::joinable!(user_api_tokens -> projects (project_id));
diesel::joinable!(user_api_tokens -> users (user_id));
diesel::joinable!(user_identities -> users (user_id));
diesel::joinable!(verification_methods -> projects (project_id));
diesel::joinable!(verification_status -> projects (project_id));
diesel::joinable!(verifications -> projects (project_id));
diesel::joinable!(verifications -> verification_methods (verification_method_id));
diesel::joinable!(verifications -> verification_status (status_id));
diesel::joinable!(workspaces -> users (owner_user_id));

// Report templates (issue #354).
diesel::joinable!(report_templates -> projects (project_id));
// Verification control data (issue #353).
diesel::joinable!(requirement_compliance -> projects (project_id));
diesel::joinable!(requirement_compliance -> requirements (requirement_id));
diesel::joinable!(verification_control -> projects (project_id));
diesel::joinable!(verification_control -> verifications (verification_id));
// Use cases (issue #398).
diesel::joinable!(baseline_use_cases -> baselines (baseline_id));
diesel::joinable!(baseline_use_case_links -> baselines (baseline_id));
diesel::joinable!(use_case_comments -> use_cases (use_case_id));
diesel::joinable!(use_case_drafts -> use_cases (use_case_id));
diesel::joinable!(use_cases -> projects (project_id));
diesel::joinable!(use_case_links -> use_cases (use_case_id));

diesel::allow_tables_to_appear_in_same_query!(
    applicability,
    attachments,
    baseline_attachments,
    baseline_requirements,
    baseline_traceability,
    baseline_use_case_links,
    baseline_use_cases,
    baseline_verifications,
    baselines,
    categories,
    custom_field_definitions,
    custom_field_values,
    discussion_comment_revisions,
    email_tokens,
    embedding_index_queue,
    group_members,
    groups,
    logs,
    matrix,
    notification_preferences,
    notifications,
    oauth_access_tokens,
    oauth_authorization_codes,
    oauth_clients,
    oauth_grants,
    oauth_refresh_tokens,
    project_members,
    project_approval_policies,
    project_reviewers,
    project_storage_quotas,
    projects,
    report_templates,
    requirement_comments,
    requirement_compliance,
    requirement_embeddings,
    requirement_status,
    requirement_version_links,
    requirement_version_verification_methods,
    requirement_versions,
    requirement_workflow_states,
    requirement_workflow_transitions,
    requirement_workflows,
    requirements,
    saved_views,
    sessions,
    use_case_comments,
    use_case_drafts,
    use_case_links,
    use_case_versions,
    use_cases,
    user_api_tokens,
    user_identities,
    users,
    verification_methods,
    verification_control,
    verification_status,
    verifications,
    workspaces,
);
