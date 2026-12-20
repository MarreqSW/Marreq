import { StatusBadge } from '@/components/StatusBadge';
import {
  APPROVAL_LABELS,
  editLabel,
  moveLabel,
  type WorkflowDraft,
} from './workflowModel';
import type { WorkflowSelection } from './WorkflowCanvas';

type Props = {
  draft: WorkflowDraft;
  selection: WorkflowSelection;
  onSelect: (selection: WorkflowSelection) => void;
};

const th = 'px-3 py-2 text-left';

/** Keyboard- and screen-reader-friendly view of the workflow: the states and transitions as tables. */
export default function WorkflowListView({ draft, selection, onSelect }: Props) {
  const byKey = new Map(draft.states.map((s) => [s.key, s]));
  return (
    <div className="space-y-4">
      <div className="overflow-x-auto rounded-xl border border-stitch-border bg-stitch-surface">
        <table className="w-full text-sm">
          <caption className="px-3 pt-3 text-left text-xs font-bold uppercase tracking-wider text-stitch-muted">
            States
          </caption>
          <thead className="text-[10px] font-bold uppercase text-stitch-muted">
            <tr>
              <th className={th}>State</th>
              <th className={th}>Approval on entry</th>
              <th className={th}>Flags</th>
              <th className={th}>Requirements</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-stitch-border">
            {draft.states.map((s) => {
              const selected = selection?.type === 'state' && selection.key === s.key;
              return (
                <tr key={s.key} className={selected ? 'bg-stitch-accent/10' : undefined}>
                  <td className="px-3 py-2">
                    <button
                      type="button"
                      aria-pressed={selected}
                      onClick={() => onSelect({ type: 'state', key: s.key })}
                      className="rounded-sm text-left hover:underline focus-visible:outline-2 focus-visible:outline-stitch-accent"
                    >
                      <StatusBadge title={s.title || '—'} tagColor={s.tag_color} />
                    </button>
                  </td>
                  <td className="px-3 py-2 text-stitch-fg">
                    {s.approval_level ? APPROVAL_LABELS[s.approval_level] : 'Keep current'}
                  </td>
                  <td className="px-3 py-2 text-xs text-stitch-muted">
                    {[
                      s.is_initial ? 'initial' : null,
                      s.is_final ? 'final' : null,
                      s.requires_closed_out ? 'needs closed close-out' : null,
                      s.key.startsWith('new:') ? 'new' : null,
                    ]
                      .filter(Boolean)
                      .join(', ') || '—'}
                  </td>
                  <td className="px-3 py-2 text-stitch-fg">{s.requirement_count ?? 0}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="overflow-x-auto rounded-xl border border-stitch-border bg-stitch-surface">
        <table className="w-full text-sm">
          <caption className="px-3 pt-3 text-left text-xs font-bold uppercase tracking-wider text-stitch-muted">
            Transitions
          </caption>
          <thead className="text-[10px] font-bold uppercase text-stitch-muted">
            <tr>
              <th className={th}>Transition</th>
              <th className={th}>Kind</th>
              <th className={th}>From → To</th>
              <th className={th}>Rules</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-stitch-border">
            {draft.transitions.map((t) => {
              const selected = selection?.type === 'transition' && selection.uid === t.uid;
              const to = byKey.get(t.to_key);
              return (
                <tr key={t.uid} className={selected ? 'bg-stitch-accent/10' : undefined}>
                  <td className="px-3 py-2">
                    <button
                      type="button"
                      aria-pressed={selected}
                      onClick={() => onSelect({ type: 'transition', uid: t.uid })}
                      className="font-semibold text-stitch-accent hover:underline"
                    >
                      {t.kind === 'edit' ? editLabel(t) : moveLabel(t, to)}
                    </button>
                  </td>
                  <td className="px-3 py-2 text-stitch-muted">{t.kind === 'edit' ? 'Edit lands' : 'Move'}</td>
                  <td className="px-3 py-2 text-stitch-fg">
                    {byKey.get(t.from_key)?.title ?? t.from_key} → {to?.title ?? t.to_key}
                  </td>
                  <td className="px-3 py-2 text-xs text-stitch-muted">
                    {[t.reviewers_only ? 'reviewers only' : null, t.requires_reason ? 'reason required' : null]
                      .filter(Boolean)
                      .join(', ') || '—'}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {draft.transitions.length === 0 ? (
          <p className="p-4 text-center text-sm text-stitch-muted">No transitions yet.</p>
        ) : null}
      </div>
    </div>
  );
}
