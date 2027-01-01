// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use super::DieselRepo;
use crate::models::entities::*;
use crate::models::forms::*;
use crate::repository::NotificationRepository;
use crate::repository::errors::RepoError;
use crate::schema;
use diesel::prelude::*;

/// The user's notifications, without those of projects they may not (or no
/// longer) read: every project notification quotes project content.
fn visible_notifications(
    user_id: i32,
) -> schema::notifications::BoxedQuery<'static, diesel::pg::Pg> {
    use crate::permissions::{
        Permission, ROLE_ADMIN, ROLE_AUTHOR, ROLE_REVIEWER, ROLE_VIEWER, project_role_allows,
    };
    use diesel::dsl::exists;
    use schema::{
        notifications::dsl as notice, project_members::dsl as member, users::dsl as user,
    };

    let reader_roles = [ROLE_ADMIN, ROLE_REVIEWER, ROLE_AUTHOR, ROLE_VIEWER]
        .into_iter()
        .filter(|role| project_role_allows(false, Some(*role), Permission::ViewRequirements))
        .collect::<Vec<_>>();
    let administrator = exists(
        user::users
            .filter(user::id.eq(user_id))
            .filter(user::is_admin),
    );
    let membership = exists(
        member::project_members
            .filter(member::user_id.eq(user_id))
            .filter(member::project_id.nullable().eq(notice::project_id))
            .filter(member::role.eq_any(reader_roles)),
    );
    notice::notifications
        .filter(notice::user_id.eq(user_id))
        .filter(
            notice::project_id
                .is_null()
                .or(administrator.or(membership)),
        )
        .into_boxed()
}

impl NotificationRepository for DieselRepo {
    fn insert_notification(&mut self, new: &NewNotification) -> Result<i32, RepoError> {
        use schema::notifications::dsl;
        let mut conn = self.get_conn()?;
        diesel::insert_into(dsl::notifications)
            .values(new)
            .returning(dsl::id)
            .get_result(conn.as_mut())
            .map_err(RepoError::from)
    }

    fn get_notifications_for_user(
        &self,
        user_id: i32,
        limit: i64,
        unread_only: bool,
    ) -> Result<Vec<Notification>, RepoError> {
        use schema::notifications::dsl;
        let mut conn = self.get_conn()?;
        let mut query = visible_notifications(user_id)
            .order((dsl::read.asc(), dsl::created_at.desc()))
            .limit(limit);
        if unread_only {
            query = query.filter(dsl::read.eq(false));
        }
        let mut notifications = query.load::<Notification>(conn.as_mut())?;
        for notification in &mut notifications {
            if matches!(
                notification.notification_type.as_str(),
                "comment_added" | "mentioned"
            ) {
                notification.body = None;
            }
        }
        Ok(notifications)
    }

    fn count_unread_notifications(&self, user_id: i32) -> Result<i64, RepoError> {
        use schema::notifications::dsl;
        let mut conn = self.get_conn()?;
        visible_notifications(user_id)
            .filter(dsl::read.eq(false))
            .count()
            .get_result(conn.as_mut())
            .map_err(RepoError::from)
    }

    fn mark_notification_read(&mut self, id: i32, user_id: i32) -> Result<bool, RepoError> {
        use schema::notifications::dsl;
        let mut conn = self.get_conn()?;
        let count = diesel::update(
            dsl::notifications
                .filter(dsl::id.eq(id))
                .filter(dsl::user_id.eq(user_id)),
        )
        .set(dsl::read.eq(true))
        .execute(conn.as_mut())
        .map_err(RepoError::from)?;
        Ok(count > 0)
    }

    fn mark_all_read(&mut self, user_id: i32) -> Result<usize, RepoError> {
        use schema::notifications::dsl;
        let mut conn = self.get_conn()?;
        diesel::update(
            dsl::notifications
                .filter(dsl::user_id.eq(user_id))
                .filter(dsl::read.eq(false)),
        )
        .set(dsl::read.eq(true))
        .execute(conn.as_mut())
        .map_err(RepoError::from)
    }

    fn get_notification_preferences(
        &self,
        user_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError> {
        use schema::notification_preferences::dsl;
        let mut conn = self.get_conn()?;
        dsl::notification_preferences
            .filter(dsl::user_id.eq(user_id))
            .load::<NotificationPreference>(conn.as_mut())
            .map_err(RepoError::from)
    }

    fn upsert_notification_preference(
        &mut self,
        pref: &NewNotificationPreference,
    ) -> Result<(), RepoError> {
        use schema::notification_preferences::dsl;
        let mut conn = self.get_conn()?;
        diesel::insert_into(dsl::notification_preferences)
            .values(pref)
            .on_conflict((dsl::user_id, dsl::project_id))
            .do_update()
            .set((
                dsl::notify_in_app.eq(pref.notify_in_app),
                dsl::notify_email.eq(pref.notify_email),
            ))
            .execute(conn.as_mut())
            .map_err(RepoError::from)?;
        Ok(())
    }

    fn delete_notification_preference(
        &mut self,
        user_id: i32,
        project_id: i32,
    ) -> Result<(), RepoError> {
        use schema::notification_preferences::dsl;
        let mut conn = self.get_conn()?;
        diesel::delete(
            dsl::notification_preferences
                .filter(dsl::user_id.eq(user_id))
                .filter(dsl::project_id.eq(project_id)),
        )
        .execute(conn.as_mut())
        .map_err(RepoError::from)?;
        Ok(())
    }

    fn get_project_subscribers(
        &self,
        project_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError> {
        use schema::notification_preferences::dsl;
        let mut conn = self.get_conn()?;
        dsl::notification_preferences
            .filter(dsl::project_id.eq(project_id))
            .filter(dsl::notify_in_app.eq(true))
            .load::<NotificationPreference>(conn.as_mut())
            .map_err(RepoError::from)
    }
}
