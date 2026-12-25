import type { RequirementWorkflowDocument, WorkflowState, WorkflowTransition } from '@/api/types';

/** A small requirement workflow for tests: Draft → In review → Approved → Verified. */
export function state(overrides: Partial<WorkflowState> & Pick<WorkflowState, 'key' | 'title'>): WorkflowState {
  return {
    status_id: Number(overrides.key),
    tag: overrides.title.slice(0, 3).toUpperCase(),
    description: '',
    tag_color: '#64748b',
    approval_level: 'draft',
    is_initial: false,
    is_final: false,
    requires_closed_out: false,
    position: 0,
    canvas_x: 0,
    canvas_y: 0,
    is_system: false,
    requirement_count: 0,
    ...overrides,
  };
}

export function transition(
  id: number,
  from: string,
  to: string,
  kind: WorkflowTransition['kind'],
  label: string,
  extra: Partial<WorkflowTransition> = {},
): WorkflowTransition {
  return {
    id,
    from_key: from,
    to_key: to,
    from_status_id: Number(from),
    to_status_id: Number(to),
    kind,
    label,
    reviewers_only: false,
    requires_reason: false,
    position: id,
    ...extra,
  };
}

export function workflowDocument(overrides: Partial<RequirementWorkflowDocument> = {}): RequirementWorkflowDocument {
  return {
    project_id: 5,
    enabled: true,
    states: [
      state({ key: '1', title: 'Draft', is_initial: true, requirement_count: 4, position: 0 }),
      state({ key: '2', title: 'In review', position: 1, canvas_x: 270 }),
      state({ key: '3', title: 'Approved', approval_level: 'approved', position: 2, canvas_x: 540, requirement_count: 0 }),
      state({
        key: '4',
        title: 'Verified',
        approval_level: 'approved',
        requires_closed_out: true,
        position: 3,
        canvas_x: 810,
        requirement_count: 61,
      }),
    ],
    transitions: [
      transition(1, '1', '2', 'move', 'Submit'),
      transition(2, '2', '3', 'move', 'Approve', { reviewers_only: true }),
      transition(3, '3', '4', 'move', 'Mark verified'),
      transition(4, '4', '2', 'edit', 'Substantive'),
      transition(5, '4', '3', 'edit', 'Editorial', { reviewers_only: true, requires_reason: true }),
    ],
    issues: [],
    updated_at: '2026-12-01T10:00:00Z',
    updated_by: 1,
    ...overrides,
  };
}
