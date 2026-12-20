// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Requirement workflow storage.

use std::collections::HashMap;

use super::{DieselRepo, map_db_error};
use crate::models::{RequirementWorkflowStateRow, RequirementWorkflowTransitionRow};
use crate::repository::errors::RepoError;
use crate::repository::{
    RequirementWorkflowRecord, RequirementWorkflowRepository, RequirementWorkflowSave,
};
use crate::schema;
use diesel::prelude::*;

fn load_record(
    conn: &mut PgConnection,
    project_id: i32,
) -> Result<RequirementWorkflowRecord, RepoError> {
    use schema::{
        requirement_workflow_states, requirement_workflow_transitions, requirement_workflows,
    };
    let header: Option<(bool, chrono::NaiveDateTime, Option<i32>)> = requirement_workflows::table
        .filter(requirement_workflows::project_id.eq(project_id))
        .select((
            requirement_workflows::enabled,
            requirement_workflows::updated_at,
            requirement_workflows::updated_by,
        ))
        .first(conn)
        .optional()?;
    let states = requirement_workflow_states::table
        .filter(requirement_workflow_states::project_id.eq(project_id))
        .order((
            requirement_workflow_states::position,
            requirement_workflow_states::status_id,
        ))
        .select(RequirementWorkflowStateRow::as_select())
        .load(conn)?;
    let transitions = requirement_workflow_transitions::table
        .filter(requirement_workflow_transitions::project_id.eq(project_id))
        .order((
            requirement_workflow_transitions::position,
            requirement_workflow_transitions::id,
        ))
        .select(RequirementWorkflowTransitionRow::as_select())
        .load(conn)?;
    Ok(RequirementWorkflowRecord {
        project_id,
        enabled: header.is_some_and(|(enabled, _, _)| enabled),
        updated_at: header.map(|(_, at, _)| at),
        updated_by: header.and_then(|(_, _, by)| by),
        states,
        transitions,
    })
}

impl RequirementWorkflowRepository for DieselRepo {
    fn get_requirement_workflow(
        &self,
        project_id: i32,
    ) -> Result<RequirementWorkflowRecord, RepoError> {
        let mut conn = self.get_conn()?;
        load_record(conn.as_mut(), project_id)
    }

    fn save_requirement_workflow(
        &mut self,
        project_id: i32,
        save: &RequirementWorkflowSave,
        actor_id: Option<i32>,
    ) -> Result<RequirementWorkflowRecord, RepoError> {
        use schema::{
            projects, requirement_status, requirement_versions, requirement_workflow_states,
            requirement_workflow_transitions, requirement_workflows,
        };
        let mut conn = self.get_conn()?;
        conn.as_mut().transaction::<_, RepoError, _>(|conn| {
            // Serialize saves of the same project.
            projects::table
                .filter(projects::id.eq(project_id))
                .select(projects::id)
                .for_update()
                .first::<i32>(conn)
                .optional()?
                .ok_or(RepoError::NotFound)?;

            let owned: Vec<(i32, String)> = requirement_status::table
                .filter(requirement_status::project_id.eq(project_id))
                .select((requirement_status::id, requirement_status::tag))
                .load(conn)?;
            let owned: HashMap<i32, String> = owned.into_iter().collect();
            let not_owned = |id: &i32| !owned.contains_key(id);
            if save.remove_status_ids.iter().any(not_owned)
                || save
                    .states
                    .iter()
                    .filter_map(|s| s.status_id)
                    .any(|id| not_owned(&id))
            {
                return Err(RepoError::CrossProjectViolation(
                    "a workflow state belongs to another project".into(),
                ));
            }

            for id in &save.remove_status_ids {
                let used: i64 = requirement_versions::table
                    .filter(requirement_versions::status_id.eq(id))
                    .count()
                    .get_result(conn)?;
                if used > 0 {
                    return Err(RepoError::BadInput(format!(
                        "status {id} is used by requirement versions and cannot be removed"
                    )));
                }
                diesel::delete(requirement_status::table.filter(requirement_status::id.eq(id)))
                    .execute(conn)
                    .map_err(map_db_error)?;
            }

            // Free changed tags first so two statuses can swap tags in one save.
            for state in &save.states {
                if let Some(id) = state.status_id
                    && owned.get(&id).is_some_and(|tag| tag != &state.tag)
                {
                    diesel::update(requirement_status::table.filter(requirement_status::id.eq(id)))
                        .set(requirement_status::tag.eq(format!("~{id}")))
                        .execute(conn)?;
                }
            }

            let mut ids: HashMap<&str, i32> = HashMap::new();
            for state in &save.states {
                let id = match state.status_id {
                    Some(id) => {
                        diesel::update(
                            requirement_status::table.filter(requirement_status::id.eq(id)),
                        )
                        .set((
                            requirement_status::title.eq(&state.title),
                            requirement_status::tag.eq(&state.tag),
                            requirement_status::description.eq(&state.description),
                            requirement_status::tag_color.eq(&state.tag_color),
                        ))
                        .execute(conn)
                        .map_err(map_db_error)?;
                        id
                    }
                    None => diesel::insert_into(requirement_status::table)
                        .values((
                            requirement_status::title.eq(&state.title),
                            requirement_status::tag.eq(&state.tag),
                            requirement_status::description.eq(&state.description),
                            requirement_status::tag_color.eq(&state.tag_color),
                            requirement_status::project_id.eq(project_id),
                            requirement_status::is_system.eq(false),
                        ))
                        .returning(requirement_status::id)
                        .get_result(conn)
                        .map_err(map_db_error)?,
                };
                ids.insert(state.key.as_str(), id);
            }

            diesel::delete(
                requirement_workflow_transitions::table
                    .filter(requirement_workflow_transitions::project_id.eq(project_id)),
            )
            .execute(conn)?;
            diesel::delete(
                requirement_workflow_states::table
                    .filter(requirement_workflow_states::project_id.eq(project_id)),
            )
            .execute(conn)?;

            let rows: Vec<RequirementWorkflowStateRow> = save
                .states
                .iter()
                .map(|state| RequirementWorkflowStateRow {
                    status_id: ids[state.key.as_str()],
                    project_id,
                    approval_level: state.approval_level.clone(),
                    is_initial: state.is_initial,
                    is_final: state.is_final,
                    requires_closed_out: state.requires_closed_out,
                    position: state.position,
                    canvas_x: state.canvas_x,
                    canvas_y: state.canvas_y,
                })
                .collect();
            diesel::insert_into(requirement_workflow_states::table)
                .values(&rows)
                .execute(conn)
                .map_err(map_db_error)?;

            for transition in &save.transitions {
                let (Some(from), Some(to)) = (
                    ids.get(transition.from_key.as_str()),
                    ids.get(transition.to_key.as_str()),
                ) else {
                    return Err(RepoError::BadInput(
                        "a transition refers to an unknown state".into(),
                    ));
                };
                diesel::insert_into(requirement_workflow_transitions::table)
                    .values((
                        requirement_workflow_transitions::project_id.eq(project_id),
                        requirement_workflow_transitions::from_status_id.eq(from),
                        requirement_workflow_transitions::to_status_id.eq(to),
                        requirement_workflow_transitions::kind.eq(&transition.kind),
                        requirement_workflow_transitions::label.eq(&transition.label),
                        requirement_workflow_transitions::reviewers_only
                            .eq(transition.reviewers_only),
                        requirement_workflow_transitions::requires_reason
                            .eq(transition.requires_reason),
                        requirement_workflow_transitions::position.eq(transition.position),
                    ))
                    .execute(conn)
                    .map_err(map_db_error)?;
            }

            let now = chrono::Utc::now().naive_utc();
            diesel::insert_into(requirement_workflows::table)
                .values((
                    requirement_workflows::project_id.eq(project_id),
                    requirement_workflows::enabled.eq(save.enabled),
                    requirement_workflows::updated_at.eq(now),
                    requirement_workflows::updated_by.eq(actor_id),
                ))
                .on_conflict(requirement_workflows::project_id)
                .do_update()
                .set((
                    requirement_workflows::enabled.eq(save.enabled),
                    requirement_workflows::updated_at.eq(now),
                    requirement_workflows::updated_by.eq(actor_id),
                ))
                .execute(conn)?;

            load_record(conn, project_id)
        })
    }

    fn count_requirements_by_status(
        &self,
        project_id: i32,
    ) -> Result<HashMap<i32, i64>, RepoError> {
        use schema::{requirement_versions, requirements};
        let mut conn = self.get_conn()?;
        let rows: Vec<(i32, i64)> = requirements::table
            .inner_join(
                requirement_versions::table
                    .on(requirements::current_version_id.eq(requirement_versions::id.nullable())),
            )
            .filter(requirements::project_id.eq(project_id))
            .group_by(requirement_versions::status_id)
            .select((requirement_versions::status_id, diesel::dsl::count_star()))
            .load(conn.as_mut())?;
        Ok(rows.into_iter().collect())
    }
}
