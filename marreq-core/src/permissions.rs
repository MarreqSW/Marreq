// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Project-level permissions and role semantics.
//!
//! Roles (stored as `project_members.role`): 1 = Admin, 2 = Reviewer, 3 = Author, 4 = Viewer.
//! All checks are fail-closed: no membership, error, or unknown role → denied.

use crate::models::User;
use crate::repository::errors::RepoError;
use crate::repository::{
    GroupMembersRepository, ProjectMembersRepository, ProjectReviewersRepository,
};
use std::collections::BTreeSet;

/// Fine-grained permission for project-scoped actions.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Permission {
    ViewRequirements,
    EditRequirements,
    /// Role capability retained for UI/compatibility surfaces.
    ///
    /// Status and version-approval transitions are authorized solely by
    /// membership in `project_reviewers` (see `may_change_review_gates` /
    /// `require_project_reviewer`), not by this permission alone.
    ApproveVersions,
    ManageCustomFields,
    ManageProjectConfiguration,
    ManageProjectMembers,
    ModerateComments,
    ViewCommentHistory,
}

/// Role id as stored in `project_members.role`. 1 = Admin, 2 = Reviewer, 3 = Author, 4 = Viewer.
pub const ROLE_ADMIN: i32 = 1;
pub const ROLE_REVIEWER: i32 = 2;
pub const ROLE_AUTHOR: i32 = 3;
pub const ROLE_VIEWER: i32 = 4;

/// Human-readable label for a role id.
pub fn role_label(role: i32) -> &'static str {
    match role {
        ROLE_ADMIN => "Admin",
        ROLE_REVIEWER => "Reviewer",
        ROLE_AUTHOR => "Author",
        ROLE_VIEWER => "Viewer",
        _ => "Member",
    }
}

/// Permissions granted by a role. Unknown role returns empty set (fail-closed).
fn permissions_for_role(role: i32) -> BTreeSet<Permission> {
    use Permission::*;
    match role {
        ROLE_ADMIN => [
            ViewRequirements,
            EditRequirements,
            ApproveVersions,
            ManageCustomFields,
            ManageProjectConfiguration,
            ManageProjectMembers,
            ModerateComments,
            ViewCommentHistory,
        ]
        .into_iter()
        .collect(),
        ROLE_REVIEWER => [ViewRequirements, EditRequirements, ApproveVersions]
            .into_iter()
            .collect(),
        ROLE_AUTHOR => [ViewRequirements, EditRequirements].into_iter().collect(),
        ROLE_VIEWER => [ViewRequirements].into_iter().collect(),
        _ => BTreeSet::new(),
    }
}

/// Effective permissions for a user in a project (for API response). Fail-closed.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub struct EffectivePermissions {
    pub view_requirements: bool,
    pub edit_requirements: bool,
    pub approve_versions: bool,
    /// True when the user may change requirement / verification status and version approval for this project.
    pub is_project_reviewer: bool,
    pub manage_custom_fields: bool,
    pub manage_project_configuration: bool,
    pub manage_project_members: bool,
    /// The project is archived: read-only for everyone (issue #381).
    pub archived: bool,
}

fn user_is_project_reviewer<R>(repo: &R, user: &User, project_id: i32) -> bool
where
    R: ProjectMembersRepository + ProjectReviewersRepository,
{
    if project_is_archived(repo, project_id) {
        return false;
    }
    let Ok(ids) = repo.list_project_reviewer_ids(project_id) else {
        return false;
    };
    if ids.is_empty() {
        // No explicit pool: only site admins (same rule as `require_project_reviewer`).
        return user.is_admin;
    }
    repo.is_project_reviewer(project_id, user.id)
        .unwrap_or(false)
}

/// Whether the user may change requirement/verification status and version approval.
///
/// Canonical source: `project_reviewers` membership, or site admin when that
/// list is still empty. Project role capabilities are not consulted.
pub fn may_change_review_gates<R>(repo: &R, user: &User, project_id: i32) -> bool
where
    R: ProjectMembersRepository + ProjectReviewersRepository,
{
    user_is_project_reviewer(repo, user, project_id)
}

/// Compute effective permissions for a user in a project.
pub fn effective_permissions<R>(repo: &R, user: &User, project_id: i32) -> EffectivePermissions
where
    R: ProjectMembersRepository + ProjectReviewersRepository,
{
    use Permission::*;
    let is_project_reviewer = user_is_project_reviewer(repo, user, project_id);
    EffectivePermissions {
        view_requirements: has_permission(repo, user, project_id, ViewRequirements),
        edit_requirements: has_permission(repo, user, project_id, EditRequirements),
        approve_versions: has_permission(repo, user, project_id, ApproveVersions),
        is_project_reviewer,
        manage_custom_fields: has_permission(repo, user, project_id, ManageCustomFields),
        manage_project_configuration: has_permission(
            repo,
            user,
            project_id,
            ManageProjectConfiguration,
        ),
        manage_project_members: has_permission(repo, user, project_id, ManageProjectMembers),
        archived: project_is_archived(repo, project_id),
    }
}

/// Whether the project is archived (read-only; issue #381). Fail-closed: a
/// repository error counts as archived, so it can only block changes.
pub fn project_is_archived<R>(repo: &R, project_id: i32) -> bool
where
    R: ProjectMembersRepository,
{
    !matches!(repo.project_is_archived(project_id), Ok(false))
}

pub(crate) fn permission_requires_active_project(permission: Permission) -> bool {
    !matches!(
        permission,
        Permission::ViewRequirements | Permission::ViewCommentHistory
    )
}

/// Apply the same role policy to either repository memberships or locked rows.
pub(crate) fn project_role_allows(
    is_admin: bool,
    role: Option<i32>,
    permission: Permission,
) -> bool {
    is_admin || role.is_some_and(|role| permissions_for_role(role).contains(&permission))
}

/// Returns true only if the user has the given permission in the project. Fail-closed.
///
/// In an archived project every permission except `ViewRequirements` is
/// refused, for site administrators too (issue #381).
pub fn has_permission<R>(repo: &R, user: &User, project_id: i32, permission: Permission) -> bool
where
    R: ProjectMembersRepository,
{
    if permission_requires_active_project(permission) && project_is_archived(repo, project_id) {
        return false;
    }
    if user.is_admin {
        return true;
    }
    let memberships = match repo.get_projects_for_user(user.id) {
        Ok(m) => m,
        Err(_) => return false,
    };
    let membership = match memberships.iter().find(|m| m.project_id == project_id) {
        Some(m) => m,
        None => return false,
    };
    project_role_allows(false, Some(membership.role), permission)
}

/// The accounts `actor` can see besides everyone for an instance administrator:
/// themselves and the members of the projects they belong to.
pub(crate) fn visible_user_ids<R>(repo: &R, actor: &User) -> Result<BTreeSet<i32>, RepoError>
where
    R: ProjectMembersRepository,
{
    let mut visible = BTreeSet::from([actor.id]);
    for membership in repo.get_projects_for_user(actor.id)? {
        let members = repo.get_members_by_project(membership.project_id)?;
        visible.extend(members.into_iter().map(|m| m.user_id));
    }
    Ok(visible)
}

/// Refuse an account the actor cannot see with the same answer as an account
/// that does not exist, so that ids cannot be used to list accounts.
pub(crate) fn require_visible_user<R>(repo: &R, actor: &User, user_id: i32) -> Result<(), RepoError>
where
    R: ProjectMembersRepository,
{
    if actor.is_admin || visible_user_ids(repo, actor)?.contains(&user_id) {
        Ok(())
    } else {
        Err(RepoError::NotFound)
    }
}

/// Authors and reviewers are members of the project, or the person who is
/// making the change (an instance administrator need not be a member).
pub(crate) fn require_member_or_actor<R>(
    repo: &R,
    actor: &User,
    project_id: i32,
    user_id: i32,
    field: &str,
) -> Result<(), RepoError>
where
    R: ProjectMembersRepository,
{
    if user_id == actor.id
        || repo
            .get_members_by_project(project_id)?
            .iter()
            .any(|m| m.user_id == user_id)
    {
        Ok(())
    } else {
        Err(RepoError::BadInput(format!(
            "{field} must be a member of the project"
        )))
    }
}

// ── Group-level permissions ─────────────────────────────────────

/// Fine-grained permission for group-scoped actions.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum GroupPermission {
    ViewGroup,
    ManageProjects,
    ManageGroupMembers,
}

/// Group role id as stored in `group_members.role`.
/// 1 = Owner, 2 = Maintainer, 3 = Contributor, 4 = Viewer
pub const GROUP_ROLE_OWNER: i32 = 1;
pub const GROUP_ROLE_MAINTAINER: i32 = 2;
pub const GROUP_ROLE_CONTRIBUTOR: i32 = 3;
pub const GROUP_ROLE_VIEWER: i32 = 4;

/// Human-readable label for a group role id.
pub fn group_role_label(role: i32) -> &'static str {
    match role {
        GROUP_ROLE_OWNER => "Owner",
        GROUP_ROLE_MAINTAINER => "Maintainer",
        GROUP_ROLE_CONTRIBUTOR => "Contributor",
        GROUP_ROLE_VIEWER => "Viewer",
        _ => "Member",
    }
}

/// Permissions granted by a group role. Unknown role returns empty set (fail-closed).
fn group_permissions_for_role(role: i32) -> BTreeSet<GroupPermission> {
    use GroupPermission::*;
    match role {
        GROUP_ROLE_OWNER => [ViewGroup, ManageProjects, ManageGroupMembers]
            .into_iter()
            .collect(),
        GROUP_ROLE_MAINTAINER => [ViewGroup, ManageProjects].into_iter().collect(),
        GROUP_ROLE_CONTRIBUTOR => [ViewGroup].into_iter().collect(),
        GROUP_ROLE_VIEWER => [ViewGroup].into_iter().collect(),
        _ => BTreeSet::new(),
    }
}

/// Returns whether a stored group role grants the requested permission.
/// Unknown roles are denied.
pub fn group_role_has_permission(role: i32, permission: GroupPermission) -> bool {
    group_permissions_for_role(role).contains(&permission)
}

/// Returns true only if the user has the given permission in the group. Fail-closed.
pub fn has_group_permission<R>(
    repo: &R,
    user: &User,
    group_id: i32,
    permission: GroupPermission,
) -> bool
where
    R: GroupMembersRepository,
{
    if user.is_admin {
        return true;
    }
    let memberships = match repo.get_groups_for_user(user.id) {
        Ok(m) => m,
        Err(_) => return false,
    };
    let membership = match memberships.iter().find(|m| m.group_id == group_id) {
        Some(m) => m,
        None => return false,
    };
    group_role_has_permission(membership.role, permission)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_label_mapping() {
        assert_eq!(role_label(ROLE_ADMIN), "Admin");
        assert_eq!(role_label(ROLE_REVIEWER), "Reviewer");
        assert_eq!(role_label(ROLE_AUTHOR), "Author");
        assert_eq!(role_label(ROLE_VIEWER), "Viewer");
        assert_eq!(role_label(99), "Member");
    }

    #[test]
    fn admin_has_all_permissions() {
        let perms = permissions_for_role(ROLE_ADMIN);
        assert!(perms.contains(&Permission::ViewRequirements));
        assert!(perms.contains(&Permission::EditRequirements));
        assert!(perms.contains(&Permission::ApproveVersions));
        assert!(perms.contains(&Permission::ManageCustomFields));
        assert!(perms.contains(&Permission::ManageProjectConfiguration));
        assert!(perms.contains(&Permission::ManageProjectMembers));
        assert!(perms.contains(&Permission::ModerateComments));
        assert!(perms.contains(&Permission::ViewCommentHistory));
        assert_eq!(perms.len(), 8);
    }

    #[test]
    fn reviewer_has_view_edit_approve() {
        let perms = permissions_for_role(ROLE_REVIEWER);
        assert!(perms.contains(&Permission::ViewRequirements));
        assert!(perms.contains(&Permission::EditRequirements));
        assert!(perms.contains(&Permission::ApproveVersions));
        assert!(!perms.contains(&Permission::ManageCustomFields));
        assert!(!perms.contains(&Permission::ManageProjectConfiguration));
        assert!(!perms.contains(&Permission::ManageProjectMembers));
    }

    #[test]
    fn author_has_view_edit_only() {
        let perms = permissions_for_role(ROLE_AUTHOR);
        assert!(perms.contains(&Permission::ViewRequirements));
        assert!(perms.contains(&Permission::EditRequirements));
        assert!(!perms.contains(&Permission::ApproveVersions));
        assert!(!perms.contains(&Permission::ManageCustomFields));
        assert!(!perms.contains(&Permission::ManageProjectConfiguration));
        assert!(!perms.contains(&Permission::ManageProjectMembers));
    }

    #[test]
    fn viewer_has_view_only() {
        let perms = permissions_for_role(ROLE_VIEWER);
        assert!(perms.contains(&Permission::ViewRequirements));
        assert!(!perms.contains(&Permission::EditRequirements));
        assert!(!perms.contains(&Permission::ApproveVersions));
        assert!(!perms.contains(&Permission::ManageCustomFields));
        assert!(!perms.contains(&Permission::ManageProjectConfiguration));
        assert!(!perms.contains(&Permission::ManageProjectMembers));
    }

    #[test]
    fn comment_moderation_and_history_require_admin_privileges() {
        for role in [ROLE_REVIEWER, ROLE_AUTHOR, ROLE_VIEWER] {
            assert!(!project_role_allows(
                false,
                Some(role),
                Permission::ModerateComments
            ));
            assert!(!project_role_allows(
                false,
                Some(role),
                Permission::ViewCommentHistory
            ));
        }
    }

    #[test]
    fn unknown_role_has_no_permissions() {
        let perms = permissions_for_role(0);
        assert!(perms.is_empty());
        let perms = permissions_for_role(99);
        assert!(perms.is_empty());
    }

    #[test]
    fn group_role_permission_mapping_is_centralized_and_fail_closed() {
        assert!(group_role_has_permission(
            GROUP_ROLE_OWNER,
            GroupPermission::ManageProjects
        ));
        assert!(group_role_has_permission(
            GROUP_ROLE_MAINTAINER,
            GroupPermission::ManageProjects
        ));
        assert!(!group_role_has_permission(
            GROUP_ROLE_CONTRIBUTOR,
            GroupPermission::ManageProjects
        ));
        assert!(!group_role_has_permission(
            GROUP_ROLE_VIEWER,
            GroupPermission::ManageProjects
        ));
        assert!(group_role_has_permission(
            GROUP_ROLE_CONTRIBUTOR,
            GroupPermission::ViewGroup
        ));
        assert!(!group_role_has_permission(
            GROUP_ROLE_MAINTAINER,
            GroupPermission::ManageGroupMembers
        ));
        assert!(!group_role_has_permission(99, GroupPermission::ViewGroup));
    }

    #[test]
    fn author_in_reviewer_pool_is_project_reviewer_without_approve_capability() {
        use crate::models::ProjectMember;
        use crate::repository::diesel_repo_mock::DieselRepoMock;

        let mut actor = DieselRepoMock::make_user(7, "tester", "");
        actor.is_admin = false;
        let mut repo = DieselRepoMock::default();
        repo.project_members.push(ProjectMember {
            project_id: 10,
            user_id: 7,
            role: ROLE_AUTHOR,
            created_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            updated_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        });
        repo.project_reviewers.insert(10, vec![7]);

        let perms = effective_permissions(&repo, &actor, 10);
        assert!(perms.is_project_reviewer);
        assert!(!perms.approve_versions);
        assert!(may_change_review_gates(&repo, &actor, 10));
    }

    #[test]
    fn reviewer_role_outside_pool_is_not_project_reviewer() {
        use crate::models::ProjectMember;
        use crate::repository::diesel_repo_mock::DieselRepoMock;

        let mut actor = DieselRepoMock::make_user(7, "tester", "");
        actor.is_admin = false;
        let mut repo = DieselRepoMock::default();
        repo.project_members.push(ProjectMember {
            project_id: 10,
            user_id: 7,
            role: ROLE_REVIEWER,
            created_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            updated_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        });
        repo.project_reviewers.insert(10, vec![8]);

        let perms = effective_permissions(&repo, &actor, 10);
        assert!(!perms.is_project_reviewer);
        assert!(perms.approve_versions);
        assert!(!may_change_review_gates(&repo, &actor, 10));
    }

    #[test]
    fn an_archived_project_grants_only_view_even_to_site_admins() {
        use crate::models::{Project, ProjectMember};
        use crate::repository::diesel_repo_mock::DieselRepoMock;

        let when = chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(
            10,
            Project {
                id: 10,
                name: "Archived".into(),
                slug: "archived".into(),
                description: None,
                creation_date: Some(when),
                update_date: Some(when),
                owner_id: Some(1),
                status: crate::status_enums::ProjectStatus::Active,
                group_id: None,
                archived_at: Some(when),
                archived_by: Some(1),
            },
        );
        repo.project_members.push(ProjectMember {
            project_id: 10,
            user_id: 7,
            role: ROLE_ADMIN,
            created_at: when,
            updated_at: when,
        });
        repo.project_reviewers.insert(10, vec![7]);
        let member = DieselRepoMock::make_user(7, "lead", "");
        let mut site_admin = DieselRepoMock::make_user(1, "root", "");
        site_admin.is_admin = true;

        for user in [&member, &site_admin] {
            assert!(has_permission(
                &repo,
                user,
                10,
                Permission::ViewRequirements
            ));
            assert!(!has_permission(
                &repo,
                user,
                10,
                Permission::EditRequirements
            ));
            assert!(!has_permission(
                &repo,
                user,
                10,
                Permission::ManageProjectMembers
            ));
            let perms = effective_permissions(&repo, user, 10);
            assert!(perms.archived);
            assert!(perms.view_requirements);
            assert!(!perms.edit_requirements);
        }
        assert!(!effective_permissions(&repo, &member, 10).is_project_reviewer);
        assert!(!may_change_review_gates(&repo, &member, 10));
    }
}
