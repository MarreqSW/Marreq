// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Service for creating and managing user notifications.

use crate::app::{AppState, DieselCachedRepo};
use crate::models::{
    NewNotification, NewNotificationPreference, Notification, NotificationPreference, Requirement,
    UseCase, User,
};
use crate::repository::errors::RepoError;
use crate::repository::{NotificationRepository, ProjectReviewersRepository, UserRepository};
use crate::services::email_sender;
use std::collections::HashSet;

pub struct NotificationService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

impl<'a> NotificationService<'a> {
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    // ── Targeted notifications ───────────────────────────────────────────

    /// Notify a user that a requirement has been assigned to them for review.
    pub fn notify_review_assigned(
        &self,
        actor: &User,
        requirement: &Requirement,
        new_reviewer_id: i32,
    ) {
        if new_reviewer_id == actor.id {
            return;
        }
        let title = format!(
            "{} assigned you as reviewer for {}",
            actor.name, requirement.reference_code
        );
        self.create_notification(NewNotification {
            user_id: new_reviewer_id,
            project_id: Some(requirement.project_id),
            notification_type: "review_assigned".into(),
            title,
            body: Some(requirement.title.clone()),
            entity_type: Some("requirement".into()),
            entity_id: Some(requirement.id),
            actor_id: Some(actor.id),
        });
    }

    /// Notify project reviewers that a version has been submitted for approval.
    pub fn notify_approval_requested(
        &self,
        actor: &User,
        requirement: &Requirement,
        project_id: i32,
    ) {
        let reviewer_ids = self
            .state
            .repo_read()
            .list_project_reviewer_ids(project_id)
            .unwrap_or_default();

        let title = format!(
            "{} submitted {} for approval",
            actor.name, requirement.reference_code
        );
        for rid in reviewer_ids {
            if rid == actor.id {
                continue;
            }
            self.create_notification(NewNotification {
                user_id: rid,
                project_id: Some(project_id),
                notification_type: "approval_requested".into(),
                title: title.clone(),
                body: Some(requirement.title.clone()),
                entity_type: Some("requirement".into()),
                entity_id: Some(requirement.id),
                actor_id: Some(actor.id),
            });
        }
    }

    /// Notify the requirement author and reviewer when a comment is added.
    /// Users in `skip` (those already notified of a mention in the same comment)
    /// get nothing, so nobody receives two notifications for one comment.
    pub fn notify_comment_added(
        &self,
        actor: &User,
        requirement: &Requirement,
        skip: &HashSet<i32>,
    ) {
        let title = format!("{} commented on {}", actor.name, requirement.reference_code);
        let mut notified = skip.clone();
        notified.insert(actor.id);
        for uid in [requirement.author_id, requirement.reviewer_id] {
            if notified.insert(uid) {
                self.create_notification(NewNotification {
                    user_id: uid,
                    project_id: Some(requirement.project_id),
                    notification_type: "comment_added".into(),
                    title: title.clone(),
                    body: None,
                    entity_type: Some("requirement".into()),
                    entity_id: Some(requirement.id),
                    actor_id: Some(actor.id),
                });
            }
        }
    }

    /// Notify users mentioned in a comment. The caller resolves mentions to project
    /// members; the actor is never notified of their own mention. Returns the ids
    /// that were notified.
    pub fn notify_mentioned(
        &self,
        actor: &User,
        requirement: &Requirement,
        mentioned_ids: &[i32],
    ) -> HashSet<i32> {
        let title = format!(
            "{} mentioned you on {}",
            actor.name, requirement.reference_code
        );
        let mut notified = HashSet::new();
        for &uid in mentioned_ids {
            if uid == actor.id || !notified.insert(uid) {
                continue;
            }
            self.create_notification(NewNotification {
                user_id: uid,
                project_id: Some(requirement.project_id),
                notification_type: "mentioned".into(),
                title: title.clone(),
                body: None,
                entity_type: Some("requirement".into()),
                entity_id: Some(requirement.id),
                actor_id: Some(actor.id),
            });
        }
        notified
    }

    // ── Use cases (issue #401) ───────────────────────────────────────────

    fn use_case_notification(
        &self,
        actor: &User,
        use_case: &UseCase,
        user_id: i32,
        notification_type: &str,
        title: String,
        body: Option<String>,
    ) {
        self.create_notification(NewNotification {
            user_id,
            project_id: Some(use_case.project_id),
            notification_type: notification_type.into(),
            title,
            body,
            entity_type: Some("use_case".into()),
            entity_id: Some(use_case.id),
            actor_id: Some(actor.id),
        });
    }

    /// Notify the members mentioned in a use case comment; returns who was
    /// notified. The actor is never notified of their own mention.
    pub fn notify_use_case_mentioned(
        &self,
        actor: &User,
        use_case: &UseCase,
        mentioned_ids: &[i32],
    ) -> HashSet<i32> {
        let title = format!(
            "{} mentioned you on {}",
            actor.name, use_case.reference_code
        );
        let mut notified = HashSet::new();
        for &uid in mentioned_ids {
            if uid == actor.id || !notified.insert(uid) {
                continue;
            }
            self.use_case_notification(actor, use_case, uid, "mentioned", title.clone(), None);
        }
        notified
    }

    /// Notify `recipients` (the use case's creator and the publisher of its
    /// current version) of a new comment, except the actor and `skip`.
    pub fn notify_use_case_comment(
        &self,
        actor: &User,
        use_case: &UseCase,
        recipients: &[i32],
        skip: &HashSet<i32>,
    ) {
        let title = format!("{} commented on {}", actor.name, use_case.reference_code);
        let mut notified = skip.clone();
        notified.insert(actor.id);
        for &uid in recipients {
            if notified.insert(uid) {
                self.use_case_notification(
                    actor,
                    use_case,
                    uid,
                    "comment_added",
                    title.clone(),
                    None,
                );
            }
        }
    }

    /// Ask the project's reviewers to review a newly published version.
    pub fn notify_use_case_published(
        &self,
        actor: &User,
        use_case: &UseCase,
        version_number: i32,
        title: &str,
    ) {
        let reviewer_ids = self
            .state
            .repo_read()
            .list_project_reviewer_ids(use_case.project_id)
            .unwrap_or_default();
        let heading = format!(
            "{} published {} v{} for review",
            actor.name, use_case.reference_code, version_number
        );
        for rid in reviewer_ids {
            if rid != actor.id {
                self.use_case_notification(
                    actor,
                    use_case,
                    rid,
                    "approval_requested",
                    heading.clone(),
                    Some(title.to_string()),
                );
            }
        }
    }

    // ── Project-subscribed notifications ─────────────────────────────────

    /// Notify project subscribers about a requirement lifecycle event.
    pub fn notify_project_event(
        &self,
        actor: &User,
        project_id: i32,
        event_type: &str,
        requirement: &Requirement,
    ) {
        let subscribers = self
            .state
            .repo_read()
            .get_project_subscribers(project_id)
            .unwrap_or_default();

        let action = match event_type {
            "requirement_created" => "created",
            "requirement_updated" => "updated",
            "requirement_deleted" => "deleted",
            _ => event_type,
        };
        let title = format!("{} {} {}", actor.name, action, requirement.reference_code);
        for sub in &subscribers {
            if sub.user_id == actor.id {
                continue;
            }
            self.create_notification(NewNotification {
                user_id: sub.user_id,
                project_id: Some(project_id),
                notification_type: event_type.into(),
                title: title.clone(),
                body: Some(requirement.title.clone()),
                entity_type: Some("requirement".into()),
                entity_id: Some(requirement.id),
                actor_id: Some(actor.id),
            });
        }
    }

    // ── CRUD for API layer ───────────────────────────────────────────────

    pub fn list_for_user(
        &self,
        user_id: i32,
        limit: i64,
        unread_only: bool,
    ) -> Result<Vec<Notification>, RepoError> {
        self.state
            .repo_read()
            .get_notifications_for_user(user_id, limit, unread_only)
    }

    pub fn unread_count(&self, user_id: i32) -> Result<i64, RepoError> {
        self.state.repo_read().count_unread_notifications(user_id)
    }

    pub fn mark_read(&self, id: i32, user_id: i32) -> Result<bool, RepoError> {
        self.state.repo_write().mark_notification_read(id, user_id)
    }

    pub fn mark_all_read(&self, user_id: i32) -> Result<usize, RepoError> {
        self.state.repo_write().mark_all_read(user_id)
    }

    pub fn get_preferences(&self, user_id: i32) -> Result<Vec<NotificationPreference>, RepoError> {
        self.state.repo_read().get_notification_preferences(user_id)
    }

    pub fn set_preference(&self, pref: &NewNotificationPreference) -> Result<(), RepoError> {
        self.state.repo_write().upsert_notification_preference(pref)
    }

    pub fn delete_preference(&self, user_id: i32, project_id: i32) -> Result<(), RepoError> {
        self.state
            .repo_write()
            .delete_notification_preference(user_id, project_id)
    }

    // ── Internal helpers ─────────────────────────────────────────────────

    /// Store a notification, and email it if the user asked for that. Skipped when
    /// the recipient may not read the project: titles and bodies quote its content.
    fn create_notification(&self, new: NewNotification) {
        let user_id = new.user_id;
        if !self.can_read_project(&new) {
            return;
        }
        let wants_email = self.user_wants_email(user_id, new.project_id);

        let title_for_email = new.title.clone();
        let body_for_email = new.body.clone();

        if let Err(_e) = self.state.repo_write().insert_notification(&new) {
            #[cfg(debug_assertions)]
            eprintln!("notification: failed to insert for user {user_id}: {_e}");
            return;
        }

        if wants_email && email_sender::is_email_enabled() {
            self.try_send_email(user_id, &title_for_email, body_for_email.as_deref());
        }
    }

    /// Edit notices are inserted in the comment transaction. Email is only attempted
    /// after commit, using a generic subject and the recipient's current access.
    pub(crate) fn deliver_discussion_mention(&self, notice: &NewNotification) {
        if self.can_read_project(notice)
            && email_sender::is_email_enabled()
            && self.user_wants_email(notice.user_id, notice.project_id)
        {
            self.try_send_email(notice.user_id, &notice.title, None);
        }
    }

    fn can_read_project(&self, notice: &NewNotification) -> bool {
        use crate::permissions::{Permission, has_permission};

        let Some(project_id) = notice.project_id else {
            return false;
        };
        self.state.try_repo_read().is_ok_and(|repo| {
            let repo = repo.inner_repo();
            repo.get_user_by_id(notice.user_id).is_ok_and(|user| {
                has_permission(repo, &user, project_id, Permission::ViewRequirements)
            })
        })
    }

    fn user_wants_email(&self, user_id: i32, project_id: Option<i32>) -> bool {
        let Some(pid) = project_id else {
            return false;
        };
        self.state
            .repo_read()
            .get_notification_preferences(user_id)
            .unwrap_or_default()
            .iter()
            .any(|p| p.project_id == pid && p.notify_email)
    }

    fn try_send_email(&self, user_id: i32, subject: &str, body: Option<&str>) {
        let email = match self.state.repo_read().get_user_by_id(user_id) {
            Ok(u) => u.email,
            Err(_) => return,
        };
        let body_text = body.unwrap_or(subject);
        if let Err(_e) = email_sender::send_email(&email, subject, body_text) {
            #[cfg(debug_assertions)]
            eprintln!("notification: email to {email} failed: {_e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::diesel_repo_mock::DieselRepoMock;
    use std::sync::{Arc, RwLock};

    type DieselCachedRepo = crate::app::DieselCachedRepo;

    fn state_with_repo(repo: DieselRepoMock) -> AppState<DieselCachedRepo> {
        AppState {
            repo: Arc::new(RwLock::new(DieselCachedRepo::new(repo, 0))),
        }
    }

    fn actor() -> User {
        DieselRepoMock::make_user(1, "alice", "")
    }

    /// Give a mock user Viewer access to project 10.
    fn join_project(repo: &mut DieselRepoMock, user_id: i32) {
        repo.project_members.push(crate::models::ProjectMember {
            project_id: 10,
            user_id,
            role: crate::permissions::ROLE_VIEWER,
            created_at: actor().creation_date,
            updated_at: actor().creation_date,
        });
    }

    fn requirement(id: i32, project_id: i32) -> Requirement {
        use chrono::NaiveDate;
        let ts = NaiveDate::from_ymd_opt(2024, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        Requirement {
            id,
            current_version_id: None,
            same_as_current: None,
            title: format!("Req {id}"),
            description: String::new(),
            status_id: 1,
            author_id: 1,
            reviewer_id: 2,
            reference_code: format!("REQ-{id:03}"),
            category_id: 1,
            parent_id: None,
            creation_date: ts,
            update_date: ts,
            deadline_date: None,
            applicability_id: 1,
            justification: None,
            project_id,
            approval_state: "draft".into(),
            approved_by: None,
            approved_at: None,
            custom_fields: None,
        }
    }

    #[test]
    fn notify_review_assigned_creates_notification() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        join_project(&mut repo, 2);
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        service.notify_review_assigned(&actor(), &req, 2);

        let count = service.unread_count(2).unwrap();
        assert_eq!(count, 1);

        let notifs = service.list_for_user(2, 10, false).unwrap();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].notification_type, "review_assigned");
        assert!(notifs[0].title.contains("name"));
        assert_eq!(notifs[0].entity_id, Some(1));
    }

    #[test]
    fn notify_review_assigned_skips_self() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        service.notify_review_assigned(&actor(), &req, 1);

        let count = service.unread_count(1).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn notify_comment_added_notifies_author_and_reviewer() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        repo.users
            .insert(3, DieselRepoMock::make_user(3, "carol", ""));
        for user_id in [2, 3] {
            repo.project_members.push(crate::models::ProjectMember {
                project_id: 10,
                user_id,
                role: crate::permissions::ROLE_VIEWER,
                created_at: actor().creation_date,
                updated_at: actor().creation_date,
            });
        }
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let mut req = requirement(1, 10);
        req.author_id = 2;
        req.reviewer_id = 3;
        service.notify_comment_added(&actor(), &req, &HashSet::new());

        assert_eq!(service.unread_count(2).unwrap(), 1);
        assert_eq!(service.unread_count(3).unwrap(), 1);
        assert_eq!(service.unread_count(1).unwrap(), 0);
    }

    #[test]
    fn notify_mentioned_notifies_each_member_once_and_skips_the_actor() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        repo.users
            .insert(3, DieselRepoMock::make_user(3, "carol", ""));
        for user_id in [2, 3] {
            repo.project_members.push(crate::models::ProjectMember {
                project_id: 10,
                user_id,
                role: crate::permissions::ROLE_VIEWER,
                created_at: actor().creation_date,
                updated_at: actor().creation_date,
            });
        }
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        let notified = service.notify_mentioned(&actor(), &req, &[2, 3, 2, 1]);

        assert_eq!(notified, HashSet::from([2, 3]));
        assert_eq!(service.unread_count(1).unwrap(), 0);
        let bob = service.list_for_user(2, 10, false).unwrap();
        assert_eq!(bob.len(), 1);
        assert_eq!(bob[0].notification_type, "mentioned");
        assert!(bob[0].title.ends_with("mentioned you on REQ-001"));
        assert_eq!(bob[0].entity_id, Some(1));
    }

    #[test]
    fn notify_comment_added_skips_users_already_mentioned() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        repo.users
            .insert(3, DieselRepoMock::make_user(3, "carol", ""));
        for user_id in [2, 3] {
            repo.project_members.push(crate::models::ProjectMember {
                project_id: 10,
                user_id,
                role: crate::permissions::ROLE_VIEWER,
                created_at: actor().creation_date,
                updated_at: actor().creation_date,
            });
        }
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let mut req = requirement(1, 10);
        req.author_id = 2;
        req.reviewer_id = 3;
        let mentioned = service.notify_mentioned(&actor(), &req, &[2]);
        service.notify_comment_added(&actor(), &req, &mentioned);

        let bob = service.list_for_user(2, 10, false).unwrap();
        assert_eq!(bob.len(), 1);
        assert_eq!(bob[0].notification_type, "mentioned");
        let carol = service.list_for_user(3, 10, false).unwrap();
        assert_eq!(carol.len(), 1);
        assert_eq!(carol[0].notification_type, "comment_added");
    }

    #[test]
    fn notify_project_event_only_notifies_subscribers() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        repo.users
            .insert(3, DieselRepoMock::make_user(3, "carol", ""));
        repo.notification_preferences.push(NotificationPreference {
            id: 1,
            user_id: 2,
            project_id: 10,
            notify_in_app: true,
            notify_email: false,
        });
        join_project(&mut repo, 2);
        join_project(&mut repo, 3);
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        service.notify_project_event(&actor(), 10, "requirement_created", &req);

        assert_eq!(service.unread_count(2).unwrap(), 1);
        assert_eq!(service.unread_count(3).unwrap(), 0);
    }

    #[test]
    fn project_notifications_skip_users_who_cannot_read_the_project() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "outsider", ""));
        // A subscription left from before the membership check, or from a former member.
        repo.notification_preferences.push(NotificationPreference {
            id: 1,
            user_id: 2,
            project_id: 10,
            notify_in_app: true,
            notify_email: false,
        });
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        for event in [
            "requirement_created",
            "requirement_updated",
            "requirement_deleted",
        ] {
            service.notify_project_event(&actor(), 10, event, &req);
        }
        service.notify_review_assigned(&actor(), &req, 2);

        assert_eq!(service.unread_count(2).unwrap(), 0);
    }

    #[test]
    fn mark_read_and_mark_all_read() {
        let mut repo = DieselRepoMock::default();
        repo.users.insert(1, actor());
        repo.users
            .insert(2, DieselRepoMock::make_user(2, "bob", ""));
        join_project(&mut repo, 2);
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        let req = requirement(1, 10);
        service.notify_review_assigned(&actor(), &req, 2);
        let req2 = requirement(2, 10);
        service.notify_review_assigned(&actor(), &req2, 2);

        assert_eq!(service.unread_count(2).unwrap(), 2);

        let notifs = service.list_for_user(2, 10, false).unwrap();
        service.mark_read(notifs[0].id, 2).unwrap();
        assert_eq!(service.unread_count(2).unwrap(), 1);

        service.mark_all_read(2).unwrap();
        assert_eq!(service.unread_count(2).unwrap(), 0);
    }

    #[test]
    fn preference_crud() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = NotificationService::new(&state);

        service
            .set_preference(&NewNotificationPreference {
                user_id: 1,
                project_id: 10,
                notify_in_app: true,
                notify_email: false,
            })
            .unwrap();

        let prefs = service.get_preferences(1).unwrap();
        assert_eq!(prefs.len(), 1);
        assert!(prefs[0].notify_in_app);
        assert!(!prefs[0].notify_email);

        service
            .set_preference(&NewNotificationPreference {
                user_id: 1,
                project_id: 10,
                notify_in_app: true,
                notify_email: true,
            })
            .unwrap();

        let prefs = service.get_preferences(1).unwrap();
        assert_eq!(prefs.len(), 1);
        assert!(prefs[0].notify_email);

        service.delete_preference(1, 10).unwrap();
        assert_eq!(service.get_preferences(1).unwrap().len(), 0);
    }
}
