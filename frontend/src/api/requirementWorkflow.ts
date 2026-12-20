import type {
  Requirement,
  RequirementTransitions,
  RequirementWorkflow,
  RequirementWorkflowDocument,
  TransitionRequest,
  WorkflowValidation,
} from './types';
import { fetchJson, JSON_HEADERS } from './transport';

/** The project's requirement workflow: states, transitions and validation issues. */
export async function getRequirementWorkflow(projectId: number): Promise<RequirementWorkflowDocument> {
  return fetchJson<RequirementWorkflowDocument>(`/api/projects/${projectId}/requirement-workflow`);
}

/** The default workflow laid over the project's statuses; nothing is stored. */
export async function getRequirementWorkflowTemplate(
  projectId: number,
): Promise<RequirementWorkflowDocument> {
  return fetchJson<RequirementWorkflowDocument>(
    `/api/projects/${projectId}/requirement-workflow/template`,
  );
}

/** Check a workflow document without saving it. */
export async function validateRequirementWorkflow(
  projectId: number,
  body: RequirementWorkflow,
  csrfToken: string,
): Promise<WorkflowValidation> {
  return fetchJson<WorkflowValidation>(`/api/projects/${projectId}/requirement-workflow/validate`, {
    method: 'POST',
    headers: { ...JSON_HEADERS, 'X-CSRF-Token': csrfToken },
    body: JSON.stringify(body),
  });
}

/** Replace the project's workflow; statuses missing from the document are deleted. */
export async function saveRequirementWorkflow(
  projectId: number,
  body: RequirementWorkflow,
  csrfToken: string,
): Promise<RequirementWorkflowDocument> {
  return fetchJson<RequirementWorkflowDocument>(`/api/projects/${projectId}/requirement-workflow`, {
    method: 'PUT',
    headers: { ...JSON_HEADERS, 'X-CSRF-Token': csrfToken },
    body: JSON.stringify(body),
  });
}

/** Moves out of the requirement's current state and the edit outcomes of that state. */
export async function getRequirementTransitions(
  projectId: number,
  requirementId: number,
): Promise<RequirementTransitions> {
  return fetchJson<RequirementTransitions>(
    `/api/projects/${projectId}/requirements/${requirementId}/transitions`,
  );
}

/** Move a requirement along a `move` transition of the workflow. */
export async function transitionRequirement(
  projectId: number,
  requirementId: number,
  body: TransitionRequest,
  csrfToken: string,
): Promise<{ success: boolean; requirement: Requirement }> {
  return fetchJson<{ success: boolean; requirement: Requirement }>(
    `/api/projects/${projectId}/requirements/${requirementId}/transition`,
    {
      method: 'POST',
      headers: { ...JSON_HEADERS, 'X-CSRF-Token': csrfToken },
      body: JSON.stringify(body),
    },
  );
}
