import { useId, useState, type ReactNode } from 'react';
import type { ApprovalLevel, WorkflowIssue, WorkflowState, WorkflowTransition } from '@/api/types';
import TagColorPicker from '@/components/TagColorPicker';
import { inp } from '@/pages/catalog/catalogUi';
import ChangeKindChooser from './ChangeKindChooser';
import {
  APPROVAL_LABELS,
  editLabel,
  editsFrom,
  moveLabel,
  movesFrom,
  stateColor,
  stateDeleteBlocker,
  stateIcon,
  type EditorTransition,
  type TransitionKind,
  type WorkflowDraft,
} from './workflowModel';

const label = 'mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted';
const smallButton =
  'inline-flex items-center gap-1 rounded-md border border-stitch-border px-2.5 py-1.5 text-xs font-semibold text-stitch-fg hover:border-stitch-accent/50 disabled:opacity-40';

function Field({ id, title, children }: { id?: string; title: string; children: ReactNode }) {
  return (
    <div>
      <label htmlFor={id} className={label}>
        {title}
      </label>
      {children}
    </div>
  );
}

function Toggle({
  checked,
  onChange,
  disabled,
  children,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <label className={`inline-flex items-center gap-2 text-sm text-stitch-fg ${disabled ? 'opacity-60' : 'cursor-pointer'}`}>
      <input
        type="checkbox"
        className="h-4 w-4 accent-stitch-accent"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      {children}
    </label>
  );
}

function StateSelect({
  value,
  states,
  onChange,
  disabled,
  ariaLabel,
}: {
  value: string;
  states: WorkflowState[];
  onChange: (key: string) => void;
  disabled?: boolean;
  ariaLabel: string;
}) {
  return (
    <select
      className={inp}
      value={value}
      disabled={disabled}
      aria-label={ariaLabel}
      onChange={(e) => onChange(e.target.value)}
    >
      {states.map((s) => (
        <option key={s.key} value={s.key}>
          {s.title || s.key}
        </option>
      ))}
    </select>
  );
}

function IssueList({ issues }: { issues: WorkflowIssue[] }) {
  if (!issues.length) return null;
  return (
    <ul className="mt-2 space-y-1">
      {issues.map((issue, i) => (
        <li
          key={`${issue.code}-${i}`}
          className={`flex items-start gap-1.5 text-xs ${
            issue.severity === 'error' ? 'text-red-700 dark:text-red-300' : 'text-amber-700 dark:text-amber-300'
          }`}
        >
          <span className="material-symbols-outlined text-sm leading-4" aria-hidden>
            {issue.severity === 'error' ? 'error' : 'warning'}
          </span>
          {issue.message}
        </li>
      ))}
    </ul>
  );
}

type Tab = 'properties' | 'moves' | 'edits';

type StateProps = {
  draft: WorkflowDraft;
  state: WorkflowState;
  issues: WorkflowIssue[];
  editable: boolean;
  onChange: (patch: Partial<WorkflowState>) => void;
  onDelete: () => void;
  onAddTransition: (from: string, kind: TransitionKind) => void;
  onUpdateTransition: (uid: string, patch: Partial<WorkflowTransition>) => void;
  onRemoveTransition: (uid: string) => void;
};

function approvalSummary(state: WorkflowState): string {
  return state.approval_level ? APPROVAL_LABELS[state.approval_level].toLowerCase() : 'keeps approval';
}

/** Inspector for one state: Properties, Moves to, When edited (with what editors see). */
export function StateInspector({
  draft,
  state,
  issues,
  editable,
  onChange,
  onDelete,
  onAddTransition,
  onUpdateTransition,
  onRemoveTransition,
}: StateProps) {
  const [tab, setTab] = useState<Tab>('properties');
  const ids = useId();
  const moves = movesFrom(draft, state.key);
  const edits = editsFrom(draft, state.key);
  const others = draft.states.filter((s) => s.key !== state.key);
  const blocker = stateDeleteBlocker(state);
  const color = stateColor(state);
  const count = state.requirement_count ?? 0;
  const byKey = new Map(draft.states.map((s) => [s.key, s]));
  const summary = [
    `${count} requirement${count === 1 ? '' : 's'}`,
    approvalSummary(state),
    state.requires_closed_out ? 'entered when the close-out is closed' : null,
    state.is_final ? 'final' : null,
  ]
    .filter(Boolean)
    .join(' · ');

  const tabs: { id: Tab; title: string; count?: number }[] = [
    { id: 'properties', title: 'Properties' },
    { id: 'moves', title: 'Moves to', count: moves.length },
    { id: 'edits', title: 'When edited', count: edits.length },
  ];

  return (
    <section
      aria-label={`State ${state.title}`}
      className="rounded-xl border border-stitch-border bg-stitch-surface p-5"
    >
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <span
            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border-2"
            style={{ borderColor: color, backgroundColor: `${color}26` }}
          >
            <span className="material-symbols-outlined" style={{ color }} aria-hidden>
              {stateIcon(state)}
            </span>
          </span>
          <div>
            <h3 className="text-lg font-bold text-stitch-fg">{state.title || '—'}</h3>
            <p className="text-xs text-stitch-muted">{summary}</p>
            <IssueList issues={issues} />
          </div>
        </div>
        <div className="flex flex-col items-end gap-1">
          <button
            type="button"
            className="inline-flex items-center gap-1 rounded-md border border-red-500/40 px-2.5 py-1.5 text-xs font-semibold text-red-700 hover:bg-red-500/10 disabled:opacity-40 dark:text-red-300"
            disabled={!editable || blocker != null}
            aria-describedby={blocker ? `${ids}-delete` : undefined}
            onClick={onDelete}
          >
            <span className="material-symbols-outlined text-base leading-none" aria-hidden>
              delete
            </span>
            Delete state
          </button>
          {blocker ? (
            <p id={`${ids}-delete`} className="max-w-xs text-right text-[11px] text-stitch-muted">
              {blocker}
            </p>
          ) : null}
        </div>
      </header>

      <div role="tablist" aria-label="State settings" className="mt-4 flex gap-1 border-b border-stitch-border">
        {tabs.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            id={`${ids}-tab-${t.id}`}
            aria-selected={tab === t.id}
            aria-controls={`${ids}-panel`}
            onClick={() => setTab(t.id)}
            className={`-mb-px inline-flex items-center gap-1.5 border-b-2 px-3 py-2 text-sm font-semibold ${
              tab === t.id
                ? 'border-stitch-accent text-stitch-fg'
                : 'border-transparent text-stitch-muted hover:text-stitch-fg'
            }`}
          >
            {t.title}
            {t.count != null ? (
              <span
                className={`rounded-full px-1.5 text-[10px] font-bold ${
                  t.id === 'edits' ? 'bg-amber-500/20 text-amber-700 dark:text-amber-300' : 'bg-stitch-elevated text-stitch-muted'
                }`}
              >
                {t.count}
              </span>
            ) : null}
          </button>
        ))}
      </div>

      <div id={`${ids}-panel`} role="tabpanel" aria-labelledby={`${ids}-tab-${tab}`} className="pt-4">
        {tab === 'properties' ? (
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <Field id={`${ids}-title`} title="Title">
              <input
                id={`${ids}-title`}
                className={inp}
                value={state.title}
                disabled={!editable}
                onChange={(e) => onChange({ title: e.target.value })}
              />
            </Field>
            <Field id={`${ids}-tag`} title="Tag">
              <input
                id={`${ids}-tag`}
                className={inp}
                value={state.tag}
                maxLength={10}
                disabled={!editable}
                onChange={(e) => onChange({ tag: e.target.value })}
              />
            </Field>
            <Field title="Color">
              <TagColorPicker
                value={state.tag_color}
                onChange={(v) => onChange({ tag_color: v })}
                disabled={!editable}
                inputClassName={inp}
              />
            </Field>
            <div className="md:col-span-2">
              <Field id={`${ids}-description`} title="Description">
                <input
                  id={`${ids}-description`}
                  className={inp}
                  value={state.description ?? ''}
                  disabled={!editable}
                  onChange={(e) => onChange({ description: e.target.value })}
                />
              </Field>
            </div>
            <Field id={`${ids}-approval`} title="Approval on entry">
              <select
                id={`${ids}-approval`}
                className={inp}
                value={state.approval_level ?? ''}
                disabled={!editable}
                onChange={(e) =>
                  onChange({ approval_level: (e.target.value || null) as ApprovalLevel | null })
                }
              >
                <option value="">Keep current</option>
                <option value="draft">Draft</option>
                <option value="reviewed">Reviewed</option>
                <option value="approved">Approved</option>
              </select>
            </Field>
            <div className="flex flex-wrap gap-x-6 gap-y-2 md:col-span-3">
              <Toggle checked={Boolean(state.is_initial)} disabled={!editable} onChange={(v) => onChange({ is_initial: v })}>
                Initial (new requirements start here)
              </Toggle>
              <Toggle checked={Boolean(state.is_final)} disabled={!editable} onChange={(v) => onChange({ is_final: v })}>
                Final (no moves out)
              </Toggle>
              <Toggle
                checked={Boolean(state.requires_closed_out)}
                disabled={!editable}
                onChange={(v) => onChange({ requires_closed_out: v })}
              >
                Entry requires closed verification close-out
              </Toggle>
            </div>
          </div>
        ) : null}

        {tab === 'moves' ? (
          <div className="space-y-3">
            <p className="text-xs text-stitch-muted">
              Moves change the state of <strong className="text-stitch-fg">{state.title}</strong> requirements without
              changing their text. Editors pick them from <em>Move to…</em> on the requirement page.
            </p>
            {moves.length === 0 ? (
              <p className="text-sm text-stitch-muted">No moves out of this state.</p>
            ) : (
              <ul className="space-y-2">
                {moves.map((t) => (
                  <TransitionRow
                    key={t.uid}
                    transition={t}
                    states={others.length ? others : draft.states}
                    editable={editable}
                    labelTitle="Label"
                    labelPlaceholder={moveLabel({ label: '' }, byKey.get(t.to_key))}
                    onUpdate={(patch) => onUpdateTransition(t.uid, patch)}
                    onRemove={() => onRemoveTransition(t.uid)}
                  />
                ))}
              </ul>
            )}
            <button
              type="button"
              className={smallButton}
              disabled={!editable || others.length === 0}
              onClick={() => onAddTransition(state.key, 'move')}
            >
              <span className="material-symbols-outlined text-base leading-none" aria-hidden>
                add
              </span>
              Move
            </button>
          </div>
        ) : null}

        {tab === 'edits' ? (
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1fr_300px]">
            <div className="space-y-3">
              <p className="text-xs text-stitch-muted">
                Editing the text of a <strong className="text-stitch-fg">{state.title}</strong> requirement always
                creates a new version. Choose where that version lands. With more than one outcome, the editor picks
                the kind of change.
              </p>
              <div className="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
                {edits.map((t) => (
                  <EditOutcomeCard
                    key={t.uid}
                    transition={t}
                    states={draft.states}
                    several={edits.length > 1}
                    editable={editable}
                    onUpdate={(patch) => onUpdateTransition(t.uid, patch)}
                    onRemove={() => onRemoveTransition(t.uid)}
                  />
                ))}
                <button
                  type="button"
                  disabled={!editable}
                  onClick={() => onAddTransition(state.key, 'edit')}
                  className="flex min-h-28 flex-col items-center justify-center gap-1 rounded-lg border border-dashed border-stitch-border text-sm font-semibold text-stitch-accent hover:border-stitch-accent/60 disabled:opacity-40"
                >
                  <span className="material-symbols-outlined" aria-hidden>
                    add
                  </span>
                  Outcome
                </button>
              </div>
              {edits.length === 0 ? (
                <p className="text-xs text-stitch-muted">
                  No outcome: an edit keeps the requirement in {state.title} and resets its approval to Draft unless
                  this state sets one.
                </p>
              ) : null}
            </div>
            <EditorsPreview state={state} edits={edits} byKey={byKey} />
          </div>
        ) : null}
      </div>
    </section>
  );
}

function TransitionRow({
  transition,
  states,
  editable,
  labelTitle,
  labelPlaceholder,
  onUpdate,
  onRemove,
}: {
  transition: EditorTransition;
  states: WorkflowState[];
  editable: boolean;
  labelTitle: string;
  labelPlaceholder: string;
  onUpdate: (patch: Partial<WorkflowTransition>) => void;
  onRemove: () => void;
}) {
  const ids = useId();
  return (
    <li className="grid grid-cols-1 items-end gap-3 rounded-lg border border-stitch-border bg-stitch-elevated/40 p-3 md:grid-cols-[1fr_1fr_auto_auto]">
      <Field id={`${ids}-label`} title={labelTitle}>
        <input
          id={`${ids}-label`}
          className={inp}
          value={transition.label ?? ''}
          maxLength={80}
          placeholder={labelPlaceholder}
          disabled={!editable}
          onChange={(e) => onUpdate({ label: e.target.value })}
        />
      </Field>
      <Field title="Target">
        <StateSelect
          value={transition.to_key}
          states={states}
          disabled={!editable}
          ariaLabel="Target state"
          onChange={(to_key) => onUpdate({ to_key })}
        />
      </Field>
      <div className="flex flex-col gap-1 pb-1">
        <Toggle checked={Boolean(transition.reviewers_only)} disabled={!editable} onChange={(v) => onUpdate({ reviewers_only: v })}>
          Reviewers only
        </Toggle>
        <Toggle checked={Boolean(transition.requires_reason)} disabled={!editable} onChange={(v) => onUpdate({ requires_reason: v })}>
          Reason required
        </Toggle>
      </div>
      <button
        type="button"
        className="mb-1 rounded-md p-1.5 text-stitch-muted hover:bg-red-500/10 hover:text-red-600 disabled:opacity-40"
        aria-label={`Remove ${transition.label || 'transition'}`}
        disabled={!editable}
        onClick={onRemove}
      >
        <span className="material-symbols-outlined" aria-hidden>
          close
        </span>
      </button>
    </li>
  );
}

function EditOutcomeCard({
  transition,
  states,
  several,
  editable,
  onUpdate,
  onRemove,
}: {
  transition: EditorTransition;
  states: WorkflowState[];
  several: boolean;
  editable: boolean;
  onUpdate: (patch: Partial<WorkflowTransition>) => void;
  onRemove: () => void;
}) {
  const ids = useId();
  const target = states.find((s) => s.key === transition.to_key);
  return (
    <div className="space-y-3 rounded-lg border border-amber-500/40 bg-amber-500/5 p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10px] font-bold uppercase tracking-wider text-amber-700 dark:text-amber-300">
          {several || transition.label ? `${editLabel(transition)} change` : 'Any edit'}
        </span>
        <button
          type="button"
          className="rounded-md p-1 text-stitch-muted hover:bg-red-500/10 hover:text-red-600 disabled:opacity-40"
          aria-label={`Remove outcome ${editLabel(transition)}`}
          disabled={!editable}
          onClick={onRemove}
        >
          <span className="material-symbols-outlined text-base leading-none" aria-hidden>
            close
          </span>
        </button>
      </div>
      <Field id={`${ids}-kind`} title="Change kind">
        <input
          id={`${ids}-kind`}
          className={inp}
          value={transition.label ?? ''}
          maxLength={80}
          placeholder={several ? 'e.g. Editorial' : 'Any edit'}
          disabled={!editable}
          onChange={(e) => onUpdate({ label: e.target.value })}
        />
      </Field>
      <Field title="Lands in">
        <div className="flex items-center gap-2">
          <span
            aria-hidden
            className="inline-block h-2.5 w-2.5 shrink-0 rounded-full"
            style={{ backgroundColor: target ? stateColor(target) : undefined }}
          />
          <StateSelect
            value={transition.to_key}
            states={states}
            disabled={!editable}
            ariaLabel="State the edit lands in"
            onChange={(to_key) => onUpdate({ to_key })}
          />
        </div>
      </Field>
      <div className="flex flex-wrap gap-x-4 gap-y-1">
        <Toggle checked={Boolean(transition.reviewers_only)} disabled={!editable} onChange={(v) => onUpdate({ reviewers_only: v })}>
          Reviewers only
        </Toggle>
        <Toggle checked={Boolean(transition.requires_reason)} disabled={!editable} onChange={(v) => onUpdate({ requires_reason: v })}>
          Reason required
        </Toggle>
      </div>
    </div>
  );
}

function EditorsPreview({
  state,
  edits,
  byKey,
}: {
  state: WorkflowState;
  edits: EditorTransition[];
  byKey: Map<string, WorkflowState>;
}) {
  const [picked, setPicked] = useState<string | null>(null);
  const options = edits.map((t) => {
    const target = byKey.get(t.to_key);
    return {
      kind: (t.label ?? '').trim(),
      label: editLabel(t),
      targetTitle: target?.title ?? '?',
      targetColor: target ? stateColor(target) : undefined,
      requiresReason: Boolean(t.requires_reason),
      reviewersOnly: Boolean(t.reviewers_only),
    };
  });
  const value = picked != null && options.some((o) => o.kind === picked) ? picked : (options[0]?.kind ?? null);
  return (
    <aside aria-label="Preview of what editors see" className="rounded-xl border border-stitch-border bg-stitch-elevated/50 p-4">
      <p className="text-[10px] font-bold uppercase tracking-wider text-stitch-muted">Preview · what editors see</p>
      <p className="mt-2 text-sm font-bold text-stitch-fg">Save changes to the requirement</p>
      {edits.length > 1 ? (
        <>
          <p className="mb-3 text-xs text-stitch-muted">
            This requirement is <strong className="text-stitch-fg">{state.title}</strong>. What kind of change is this?
          </p>
          <ChangeKindChooser options={options} value={value} onChange={setPicked} />
        </>
      ) : edits.length === 1 ? (
        <p className="mt-1 text-xs text-stitch-muted">
          No question: the new version lands in{' '}
          <strong className="text-stitch-fg">{options[0]!.targetTitle}</strong>
          {options[0]!.requiresReason ? ', and the editor is asked for a reason.' : '.'}
        </p>
      ) : (
        <p className="mt-1 text-xs text-stitch-muted">No question: the new version stays in {state.title}.</p>
      )}
      <div className="mt-3 flex justify-end gap-2" aria-hidden>
        <span className="rounded-md border border-stitch-border px-3 py-1 text-xs font-bold text-stitch-fg">Cancel</span>
        <span className="rounded-md bg-stitch-accent px-3 py-1 text-xs font-bold text-stitch-canvas">Save version</span>
      </div>
    </aside>
  );
}

type TransitionProps = {
  draft: WorkflowDraft;
  transition: EditorTransition;
  editable: boolean;
  onUpdate: (patch: Partial<WorkflowTransition>) => void;
  onRemove: () => void;
  onSelectState: (key: string) => void;
};

/** Inspector for a selected edge: one move or edit outcome. */
export function TransitionInspector({ draft, transition, editable, onUpdate, onRemove, onSelectState }: TransitionProps) {
  const ids = useId();
  const byKey = new Map(draft.states.map((s) => [s.key, s]));
  const from = byKey.get(transition.from_key);
  const to = byKey.get(transition.to_key);
  const isEdit = transition.kind === 'edit';
  return (
    <section
      aria-label="Transition"
      className={`rounded-xl border bg-stitch-surface p-5 ${isEdit ? 'border-amber-500/40' : 'border-stitch-border'}`}
    >
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-wider text-stitch-muted">
            {isEdit ? 'Edit outcome · where an edit lands' : 'Move'}
          </p>
          <h3 className="text-lg font-bold text-stitch-fg">
            {isEdit ? editLabel(transition) : moveLabel(transition, to)}
          </h3>
          <p className="text-xs text-stitch-muted">
            <button type="button" className="font-semibold text-stitch-accent hover:underline" onClick={() => onSelectState(transition.from_key)}>
              {from?.title ?? transition.from_key}
            </button>
            {' → '}
            <button type="button" className="font-semibold text-stitch-accent hover:underline" onClick={() => onSelectState(transition.to_key)}>
              {to?.title ?? transition.to_key}
            </button>
          </p>
        </div>
        <button
          type="button"
          className="inline-flex items-center gap-1 rounded-md border border-red-500/40 px-2.5 py-1.5 text-xs font-semibold text-red-700 hover:bg-red-500/10 disabled:opacity-40 dark:text-red-300"
          disabled={!editable}
          onClick={onRemove}
        >
          <span className="material-symbols-outlined text-base leading-none" aria-hidden>
            delete
          </span>
          Delete transition
        </button>
      </header>
      <div className="mt-4 grid grid-cols-1 gap-4 md:grid-cols-4">
        <Field id={`${ids}-kind`} title="Kind">
          <select
            id={`${ids}-kind`}
            className={inp}
            value={transition.kind}
            disabled={!editable}
            onChange={(e) => onUpdate({ kind: e.target.value as TransitionKind })}
          >
            <option value="move">Move (state only)</option>
            <option value="edit">Edit (where an edit lands)</option>
          </select>
        </Field>
        <Field id={`${ids}-label`} title={isEdit ? 'Change kind' : 'Label'}>
          <input
            id={`${ids}-label`}
            className={inp}
            value={transition.label ?? ''}
            maxLength={80}
            placeholder={isEdit ? 'Any edit' : moveLabel({ label: '' }, to)}
            disabled={!editable}
            onChange={(e) => onUpdate({ label: e.target.value })}
          />
        </Field>
        <Field title="From">
          <StateSelect
            value={transition.from_key}
            states={draft.states}
            disabled={!editable}
            ariaLabel="From state"
            onChange={(from_key) => onUpdate({ from_key })}
          />
        </Field>
        <Field title="To">
          <StateSelect
            value={transition.to_key}
            states={draft.states}
            disabled={!editable}
            ariaLabel="To state"
            onChange={(to_key) => onUpdate({ to_key })}
          />
        </Field>
        <div className="flex flex-wrap gap-x-6 gap-y-2 md:col-span-4">
          <Toggle checked={Boolean(transition.reviewers_only)} disabled={!editable} onChange={(v) => onUpdate({ reviewers_only: v })}>
            Reviewers only
          </Toggle>
          <Toggle checked={Boolean(transition.requires_reason)} disabled={!editable} onChange={(v) => onUpdate({ requires_reason: v })}>
            Reason required
          </Toggle>
        </div>
      </div>
    </section>
  );
}
