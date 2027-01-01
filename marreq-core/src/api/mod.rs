// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

pub mod activity;
pub mod applicability;
pub mod approval_policy;
pub mod attachments;
pub mod auth;
pub mod backup;
pub mod baselines;
pub mod cache;
pub mod catalog;
pub mod categories;
pub mod comments;
pub mod custom_fields;
pub mod dashboard;
pub mod dsm;
pub mod error;
pub mod exports;
pub mod groups;
pub mod guards;
pub mod home;
pub mod idempotency;
pub mod imports;
pub mod logs;
pub mod matrix;
pub mod mcp;
pub mod members;
pub mod meta;
pub mod notifications;
pub mod oauth;
pub mod prelude;
pub mod projects;
pub mod projects_session;
pub mod reports;
pub mod requirement_diff;
pub mod requirement_version_links;
pub mod requirement_workflow;
pub mod requirements;
pub mod saved_views;
pub mod semantic_search;
pub mod status;
pub mod traceability;
pub mod use_cases;
pub mod users;
pub mod verification_control;
pub mod verification_diff;
pub mod verification_methods;
pub mod verification_status;
pub mod verifications;

use rocket::Route;

/// Auditable access-policy declaration for every mounted REST route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoutePolicy {
    Public,
    Authenticated,
    ProjectRead,
    ProjectWrite,
    ProjectApproval,
    ProjectManagement,
    Administrator,
    Internal,
}

/// Pair a policy with a set of Rocket routes (for deployment-specific mounts).
pub fn classify(policy: RoutePolicy, routes: Vec<Route>) -> Vec<(RoutePolicy, Route)> {
    routes.into_iter().map(|route| (policy, route)).collect()
}

macro_rules! policy_routes {
    ($all:ident, $policy:ident; $($route:path),+ $(,)?) => {
        $all.extend(routes![$($route),+].into_iter().map(|route| (RoutePolicy::$policy, route)));
    };
}

/// Return routes paired with their declared policy. Adding a mounted route
/// requires choosing a policy here, so authorization coverage cannot silently
/// drift from route registration.
pub fn routes_with_policies() -> Vec<(RoutePolicy, Route)> {
    let mut r = Vec::new();
    policy_routes!(r, Public;
        meta::api_root,
        meta::build_info,
        meta::deployment_info,
        meta::health,
        auth::auth_csrf,
        auth::auth_providers,
        auth::auth_external_start,
        auth::auth_external_callback,
        auth::auth_login,
        cache::health,
    );
    policy_routes!(r, Authenticated;
        auth::auth_identities,
        auth::auth_external_link_start,
        auth::auth_identity_delete,
        auth::auth_logout,
        auth::auth_change_password,
        auth::auth_me,
        auth::auth_update_me,
        dashboard::dashboard_json,
        home::attention,
        home::search,
        projects_session::list_for_session,
        projects_session::project_from_path,
        catalog::get,
        notifications::list,
        notifications::unread_count,
        notifications::mark_read,
        notifications::mark_all_read,
        notifications::get_preferences,
        notifications::set_preference,
        notifications::delete_preference,
    );
    policy_routes!(r, ProjectRead;
        attachments::list,
        attachments::download,
        attachments::get_storage,
        attachments::list_for_baseline,
        attachments::download_for_baseline,
        baselines::list,
        baselines::get,
        baselines::get_requirements,
        baselines::get_traceability,
        baselines::get_verifications,
        baselines::diff_baselines,
        requirements::list,
        requirements::list_by_project,
        requirements::get,
        requirements::get_by_project,
        requirements::list_transitions,
        requirement_workflow::get,
        approval_policy::get,
        requirement_workflow::template,
        requirement_workflow::validate,
        activity::requirement_activity_by_project,
        requirements::list_versions,
        requirements::list_versions_by_project,
        requirements::get_version,
        requirements::get_version_by_project,
        requirements::get_impacted_tests,
        requirements::get_impacted_tests_by_project,
        comments::list,
        comments::list_by_project,
        comments::history_requirement,
        comments::history_use_case,
        requirement_diff::diff_versions,
        requirement_diff::diff_versions_by_project,
        requirement_diff::diff_baseline_vs_current,
        verifications::list,
        verifications::list_by_project,
        verifications::get,
        verifications::get_by_project,
        verification_control::get_verification_control,
        verification_control::get_requirement_close_out,
        verification_control::get_project_close_out,
        reports::list_types,
        reports::list_templates,
        reports::get_template,
        reports::generate,
        activity::verification_activity_by_project,
        verification_methods::list_by_project,
        verification_diff::list_snapshots_by_project,
        verification_diff::diff_snapshots_by_project,
        verification_diff::diff_baseline_vs_current,
        categories::list,
        categories::get,
        applicability::list,
        applicability::get,
        custom_fields::list_by_project,
        custom_fields::get,
        status::list_requirement_statuses,
        status::get_requirement_status,
        verification_status::list_verification_statuses,
        verification_status::get_verification_status,
        matrix::list,
        matrix::list_by_project,
        matrix::get_verification_matrix,
        traceability::trace_up,
        traceability::trace_down,
        traceability::coverage_report,
        dsm::get_dsm,
        requirement_version_links::list,
        requirement_version_links::link_types,
        members::get_my_permissions,
        members::list_members,
        members::list_project_reviewers,
        saved_views::list,
        saved_views::get,
        exports::export_requirements_xlsx,
        exports::export_verifications_xlsx,
        exports::export_matrix_xlsx,
        exports::export_matrix_links_xlsx,
        exports::export_dsm_xlsx,
        exports::export_requirements_pdf,
        exports::export_report_pdf,
        exports::export_requirements_reqif,
        exports::export_baseline_reqif,
        exports::export_requirements_reqifz,
        exports::export_project_bundle,
        exports::export_project_bundle_zip,
        semantic_search::semantic_search,
        semantic_search::ask,
        semantic_search::index_status,
        semantic_search::search_status,
        use_cases::list,
        use_cases::next_code,
        use_cases::get,
        use_cases::get_draft,
        use_cases::list_versions,
        use_cases::get_version,
        use_cases::list_links,
        use_cases::requirement_use_cases,
        use_cases::verification_use_cases,
        use_cases::draft_diff,
        use_cases::version_diff,
        use_cases::list_comments,
        use_cases::baseline_use_cases,
        use_cases::baseline_use_case_diff,
    );
    policy_routes!(r, ProjectWrite;
        attachments::upload,
        attachments::delete,
        baselines::create,
        requirements::create,
        requirements::create_by_project,
        requirements::delete,
        requirements::patch_requirement,
        requirements::patch_by_project,
        requirements::transition,
        comments::create,
        comments::create_by_project,
        comments::edit_requirement,
        comments::delete_requirement,
        comments::edit_use_case,
        comments::delete_use_case,
        verifications::create,
        verifications::create_by_project,
        verifications::update_by_project,
        verifications::delete,
        verifications::update_field,
        verifications::update_field_by_project,
        verification_control::put_verification_control,
        verification_control::put_requirement_compliance,
        reports::create_template,
        reports::update_template,
        reports::delete_template,
        verification_methods::create_by_project,
        verification_methods::update_by_project,
        verification_methods::delete_by_project,
        categories::create,
        categories::update,
        categories::delete,
        applicability::create,
        applicability::update,
        applicability::delete,
        custom_fields::create,
        custom_fields::update,
        custom_fields::delete,
        status::create_requirement_status,
        requirement_workflow::put,
        approval_policy::put,
        status::update_requirement_status,
        status::delete_requirement_status,
        verification_status::create_verification_status,
        verification_status::update_verification_status,
        verification_status::delete_verification_status,
        matrix::put_verification_matrix,
        traceability::clear_suspect,
        traceability::clear_suspect_by_project,
        requirement_version_links::create,
        requirement_version_links::delete,
        saved_views::create,
        saved_views::update,
        saved_views::delete,
        imports::preview_excel,
        imports::commit_excel,
        imports::commit_reqif,
        imports::import_project_bundle,
        use_cases::create,
        use_cases::delete,
        use_cases::put_draft,
        use_cases::draft_operations,
        use_cases::discard_draft,
        use_cases::publish,
        use_cases::create_link,
        use_cases::delete_link,
        use_cases::clear_link_suspect,
        use_cases::create_comment,
    );
    policy_routes!(r, ProjectApproval;
        requirements::set_version_approval,
        requirements::set_version_approval_by_project,
        use_cases::set_version_approval,
    );
    policy_routes!(r, ProjectManagement;
        categories::create_by_project,
        categories::patch_by_project,
        applicability::create_by_project,
        applicability::patch_by_project,
        members::set_member_role,
        members::remove_member,
        members::put_project_reviewers,
        projects::create,
        projects::update,
        projects::delete,
        projects::archive,
        projects::unarchive,
        groups::list,
        groups::list_creatable,
        groups::get,
        groups::create,
        groups::update,
        groups::delete,
        groups::list_projects,
        groups::list_members,
        groups::set_member_role,
        groups::remove_member,
    );
    policy_routes!(r, Administrator;
        attachments::set_quota,
        users::list,
        users::get,
        users::create,
        users::update,
        users::set_password,
        users::delete,
        logs::list,
        logs::stats,
        logs::export_json,
        logs::cleanup,
        backup::create,
        backup::info,
        cache::stats,
        cache::clear,
        cache::cleanup,
        cache::performance,
        cache::recommendations,
        cache::reset_counters,
        semantic_search::reindex,
    );
    policy_routes!(r, Internal;
        mcp::audit,
        mcp::internal_audit,
        mcp::principal,
    );
    r
}

pub fn routes() -> Vec<Route> {
    routes_with_policies()
        .into_iter()
        .map(|(_, route)| route)
        .collect()
}

/// Root-mounted handlers that are not part of `routes()` or OAuth.
pub fn root_routes_with_policies() -> Vec<(RoutePolicy, Route)> {
    let mut r = Vec::new();
    policy_routes!(r, Public;
        crate::routes::api_info::root_index,
    );
    policy_routes!(r, Internal;
        crate::fairings::csrf_denied,
    );
    r
}
