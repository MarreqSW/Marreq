import { afterEach, describe, vi } from 'vitest';
import { CSRF, itSendsEachRequest } from '@/test/apiHarness';
import {
  getRequirementTransitions,
  getRequirementWorkflow,
  getRequirementWorkflowTemplate,
  saveRequirementWorkflow,
  transitionRequirement,
  validateRequirementWorkflow,
} from '../requirementWorkflow';

const body = {
  enabled: true,
  states: [{ key: 'new:draft', status_id: null, title: 'Draft', tag: 'DRF', is_initial: true }],
  transitions: [],
};

describe('requirement workflow API', () => {
  afterEach(() => vi.unstubAllGlobals());

  itSendsEachRequest([
    {
      name: 'getRequirementWorkflow',
      call: () => getRequirementWorkflow(5),
      method: 'GET',
      url: '/api/projects/5/requirement-workflow',
    },
    {
      name: 'getRequirementWorkflowTemplate',
      call: () => getRequirementWorkflowTemplate(5),
      method: 'GET',
      url: '/api/projects/5/requirement-workflow/template',
    },
    {
      name: 'validateRequirementWorkflow',
      call: () => validateRequirementWorkflow(5, body, CSRF),
      method: 'POST',
      url: '/api/projects/5/requirement-workflow/validate',
      body,
      response: { json: { can_save: true, can_enable: true, issues: [] } },
      returns: { can_save: true, can_enable: true, issues: [] },
    },
    {
      name: 'saveRequirementWorkflow',
      call: () => saveRequirementWorkflow(5, body, CSRF),
      method: 'PUT',
      url: '/api/projects/5/requirement-workflow',
      body,
    },
    {
      name: 'getRequirementTransitions',
      call: () => getRequirementTransitions(5, 42),
      method: 'GET',
      url: '/api/projects/5/requirements/42/transitions',
    },
    {
      name: 'transitionRequirement',
      call: () => transitionRequirement(5, 42, { to_status_id: 7, reason: 'Duplicate', expected_version_id: 102 }, CSRF),
      method: 'POST',
      url: '/api/projects/5/requirements/42/transition',
      body: { to_status_id: 7, reason: 'Duplicate', expected_version_id: 102 },
    },
  ]);
});
