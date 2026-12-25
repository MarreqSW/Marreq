import type {
  ApprovalLevel,
  RequirementWorkflow,
  RequirementWorkflowDocument,
  WorkflowState,
  WorkflowTransition,
} from '@/api/types';

/** A transition in the editor, with a stable local id (new transitions have no server id). */
export type EditorTransition = WorkflowTransition & { uid: string };

/** The workflow being edited. */
export type WorkflowDraft = {
  enabled: boolean;
  states: WorkflowState[];
  transitions: EditorTransition[];
};

export type TransitionKind = WorkflowTransition['kind'];

export const COLUMN_GAP = 270;
export const ROW_GAP = 210;

let uidCounter = 0;
function nextUid(): string {
  uidCounter += 1;
  return `t${uidCounter}`;
}

export function draftFromDocument(doc: Pick<RequirementWorkflowDocument, 'enabled' | 'states' | 'transitions'>): WorkflowDraft {
  const states = [...doc.states].sort((a, b) => (a.position ?? 0) - (b.position ?? 0));
  return {
    enabled: doc.enabled,
    states: states.map((s, i) => ({
      ...s,
      canvas_x: s.canvas_x ?? (i % 4) * COLUMN_GAP,
      canvas_y: s.canvas_y ?? Math.floor(i / 4) * ROW_GAP,
    })),
    transitions: [...doc.transitions]
      .sort((a, b) => (a.position ?? 0) - (b.position ?? 0))
      .map((t) => ({ ...t, uid: t.id != null ? `id${t.id}` : nextUid() })),
  };
}

/** The request body for PUT and validate: the editable fields only, positions renumbered. */
export function toPayload(draft: WorkflowDraft): RequirementWorkflow {
  const statusIdByKey = new Map(draft.states.map((s) => [s.key, s.status_id ?? null]));
  return {
    enabled: draft.enabled,
    states: draft.states.map((s, i) => ({
      key: s.key,
      status_id: s.status_id ?? null,
      title: s.title.trim(),
      tag: s.tag.trim(),
      description: (s.description ?? '').trim(),
      tag_color: s.tag_color?.trim() || null,
      approval_level: s.approval_level ?? null,
      is_initial: Boolean(s.is_initial),
      is_final: Boolean(s.is_final),
      requires_closed_out: Boolean(s.requires_closed_out),
      position: i,
      canvas_x: s.canvas_x == null ? null : Math.round(s.canvas_x),
      canvas_y: s.canvas_y == null ? null : Math.round(s.canvas_y),
    })),
    transitions: draft.transitions.map((t, i) => ({
      id: t.id ?? null,
      from_key: t.from_key,
      to_key: t.to_key,
      from_status_id: statusIdByKey.get(t.from_key) ?? null,
      to_status_id: statusIdByKey.get(t.to_key) ?? null,
      kind: t.kind,
      label: (t.label ?? '').trim(),
      reviewers_only: Boolean(t.reviewers_only),
      requires_reason: Boolean(t.requires_reason),
      position: i,
    })),
  };
}

function slug(text: string): string {
  return (
    text
      .toLowerCase()
      .normalize('NFKD')
      .replace(/[^a-z0-9]+/g, '_')
      .replace(/^_+|_+$/g, '') || 'state'
  );
}

/** A `new:<slug>` key not used by any state yet. */
export function newStateKey(title: string, states: WorkflowState[]): string {
  const taken = new Set(states.map((s) => s.key));
  const base = `new:${slug(title)}`;
  if (!taken.has(base)) return base;
  for (let n = 2; ; n += 1) {
    const key = `${base}_${n}`;
    if (!taken.has(key)) return key;
  }
}

/** Add a state to the right of the existing ones. */
export function addState(draft: WorkflowDraft, title = 'New state'): { draft: WorkflowDraft; key: string } {
  const key = newStateKey(title, draft.states);
  const maxX = draft.states.reduce((m, s) => Math.max(m, s.canvas_x ?? 0), -COLUMN_GAP);
  const state: WorkflowState = {
    key,
    status_id: null,
    title,
    tag: title.slice(0, 3).toUpperCase(),
    description: '',
    tag_color: '#64748b',
    approval_level: null,
    is_initial: draft.states.length === 0,
    is_final: false,
    requires_closed_out: false,
    position: draft.states.length,
    canvas_x: maxX + COLUMN_GAP,
    canvas_y: ROW_GAP * 1.5,
    is_system: false,
    requirement_count: 0,
  };
  return { draft: { ...draft, states: [...draft.states, state] }, key };
}

export function updateState(
  draft: WorkflowDraft,
  key: string,
  patch: Partial<WorkflowState>,
): WorkflowDraft {
  return {
    ...draft,
    states: draft.states.map((s) => (s.key === key ? { ...s, ...patch } : s)),
  };
}

/** Why a state cannot be deleted, or null when it can. */
export function stateDeleteBlocker(state: WorkflowState): string | null {
  const count = state.requirement_count ?? 0;
  if (count > 0) {
    return `${count} requirement${count === 1 ? ' is' : 's are'} in this state. Move ${
      count === 1 ? 'it' : 'them'
    } to another state before deleting it.`;
  }
  if (state.is_system) return 'This is a default status of the project and cannot be deleted.';
  return null;
}

/** Remove a state and every transition into or out of it. */
export function removeState(draft: WorkflowDraft, key: string): WorkflowDraft {
  return {
    ...draft,
    states: draft.states.filter((s) => s.key !== key),
    transitions: draft.transitions.filter((t) => t.from_key !== key && t.to_key !== key),
  };
}

export function addTransition(
  draft: WorkflowDraft,
  fromKey: string,
  toKey: string,
  kind: TransitionKind,
  label = '',
): { draft: WorkflowDraft; uid: string } {
  const uid = nextUid();
  const transition: EditorTransition = {
    uid,
    id: null,
    from_key: fromKey,
    to_key: toKey,
    from_status_id: null,
    to_status_id: null,
    kind,
    label,
    reviewers_only: false,
    requires_reason: false,
    position: draft.transitions.length,
  };
  return { draft: { ...draft, transitions: [...draft.transitions, transition] }, uid };
}

export function updateTransition(
  draft: WorkflowDraft,
  uid: string,
  patch: Partial<WorkflowTransition>,
): WorkflowDraft {
  return {
    ...draft,
    transitions: draft.transitions.map((t) => (t.uid === uid ? { ...t, ...patch } : t)),
  };
}

export function removeTransition(draft: WorkflowDraft, uid: string): WorkflowDraft {
  return { ...draft, transitions: draft.transitions.filter((t) => t.uid !== uid) };
}

export function movesFrom(draft: WorkflowDraft, key: string): EditorTransition[] {
  return draft.transitions.filter((t) => t.kind === 'move' && t.from_key === key);
}

export function editsFrom(draft: WorkflowDraft, key: string): EditorTransition[] {
  return draft.transitions.filter((t) => t.kind === 'edit' && t.from_key === key);
}

/** Layered layout: columns by distance from the initial states along moves, rows within a column. */
export function tidyLayout(draft: WorkflowDraft): WorkflowDraft {
  const depth = new Map<string, number>();
  const queue = draft.states.filter((s) => s.is_initial).map((s) => s.key);
  if (!queue.length && draft.states[0]) queue.push(draft.states[0].key);
  for (const key of queue) depth.set(key, 0);
  while (queue.length) {
    const key = queue.shift()!;
    const d = depth.get(key)!;
    for (const t of draft.transitions) {
      if (t.kind !== 'move' || t.from_key !== key || depth.has(t.to_key)) continue;
      depth.set(t.to_key, d + 1);
      queue.push(t.to_key);
    }
  }
  const maxDepth = Math.max(0, ...depth.values());
  const rows = new Map<number, number>();
  const placed = new Map<string, { x: number; y: number }>();
  for (const s of draft.states) {
    // Final states go to the bottom row, unreachable ones after the last column.
    const column = depth.get(s.key) ?? maxDepth + 1;
    const row = rows.get(column) ?? 0;
    rows.set(column, row + 1);
    placed.set(s.key, { x: column * COLUMN_GAP, y: row * ROW_GAP });
  }
  return {
    ...draft,
    states: draft.states.map((s) => ({
      ...s,
      canvas_x: placed.get(s.key)!.x,
      canvas_y: placed.get(s.key)!.y,
    })),
  };
}

function stateSignature(s: WorkflowState): string {
  return JSON.stringify([
    s.title.trim(),
    s.tag.trim(),
    (s.description ?? '').trim(),
    s.tag_color ?? null,
    s.approval_level ?? null,
    Boolean(s.is_initial),
    Boolean(s.is_final),
    Boolean(s.requires_closed_out),
    Math.round(s.canvas_x ?? 0),
    Math.round(s.canvas_y ?? 0),
  ]);
}

function transitionSignature(t: WorkflowTransition): string {
  return JSON.stringify([
    t.from_key,
    t.to_key,
    t.kind,
    (t.label ?? '').trim(),
    Boolean(t.reviewers_only),
    Boolean(t.requires_reason),
  ]);
}

/** How many states and transitions differ between the saved workflow and the draft. */
export function countChanges(saved: WorkflowDraft, draft: WorkflowDraft): number {
  let changes = saved.enabled === draft.enabled ? 0 : 1;
  const savedStates = new Map(saved.states.map((s) => [s.key, stateSignature(s)]));
  const draftKeys = new Set(draft.states.map((s) => s.key));
  for (const s of draft.states) {
    if (savedStates.get(s.key) !== stateSignature(s)) changes += 1;
  }
  for (const key of savedStates.keys()) if (!draftKeys.has(key)) changes += 1;
  const remaining = saved.transitions.map(transitionSignature);
  for (const t of draft.transitions) {
    const at = remaining.indexOf(transitionSignature(t));
    if (at >= 0) remaining.splice(at, 1);
    else changes += 1;
  }
  return changes + remaining.length;
}

export const APPROVAL_LABELS: Record<ApprovalLevel, string> = {
  draft: 'Draft',
  reviewed: 'Reviewed',
  approved: 'Approved',
};

/** Material Symbols icon for a state tile. */
export function stateIcon(state: WorkflowState): string {
  if (state.is_final) return 'inventory_2';
  if (state.requires_closed_out) return 'task_alt';
  switch (state.approval_level) {
    case 'approved':
      return 'verified';
    case 'reviewed':
      return 'rate_review';
    case 'draft':
      return state.is_initial ? 'edit_note' : 'pending_actions';
    default:
      return 'radio_button_checked';
  }
}

/** Label shown for an edit outcome: its change kind, or "Any edit" when it is the only one. */
export function editLabel(t: Pick<WorkflowTransition, 'label'>): string {
  return (t.label ?? '').trim() || 'Any edit';
}

/** Label shown for a move. */
export function moveLabel(t: Pick<WorkflowTransition, 'label'>, target?: WorkflowState): string {
  return (t.label ?? '').trim() || (target ? `To ${target.title}` : 'Move');
}

const HEX6 = /^#[0-9a-f]{6}$/i;
export function stateColor(state: Pick<WorkflowState, 'tag_color'>): string {
  return state.tag_color && HEX6.test(state.tag_color) ? state.tag_color : '#64748b';
}
