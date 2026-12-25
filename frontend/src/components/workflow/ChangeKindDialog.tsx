import { useEffect, useId, useState } from 'react';
import Dialog from '@/components/Dialog';
import type { WorkflowTransition } from '@/api/types';
import ChangeKindChooser, { type ChangeKindOption } from './ChangeKindChooser';
import { editLabel } from './workflowModel';

export type ChangeKindChoice = { change_kind: string | null; change_reason: string | null };

type Props = {
  open: boolean;
  /** Requirement reference shown in the title, e.g. SYS-FUN-004. */
  reference: string;
  /** Title of the requirement's current state. */
  stateTitle: string;
  outcomes: WorkflowTransition[];
  targetOf: (statusId: number | null | undefined) => { title: string; color?: string };
  busy?: boolean;
  error?: string | null;
  onCancel: () => void;
  onConfirm: (choice: ChangeKindChoice) => void;
};

/** Whether saving an edit from a state with these outcomes needs the editor's input first. */
export function editNeedsChoice(outcomes: WorkflowTransition[]): boolean {
  return outcomes.length > 1 || outcomes.some((o) => o.requires_reason);
}

export function changeKindOptions(
  outcomes: WorkflowTransition[],
  targetOf: Props['targetOf'],
): ChangeKindOption[] {
  return outcomes.map((o) => {
    const target = targetOf(o.to_status_id);
    return {
      kind: (o.label ?? '').trim(),
      label: editLabel(o),
      targetTitle: target.title,
      targetColor: target.color,
      requiresReason: Boolean(o.requires_reason),
      reviewersOnly: Boolean(o.reviewers_only),
    };
  });
}

/** Asks which kind of change is being saved (and why, when the outcome needs a reason). */
export default function ChangeKindDialog({
  open,
  reference,
  stateTitle,
  outcomes,
  targetOf,
  busy,
  error,
  onCancel,
  onConfirm,
}: Props) {
  const several = outcomes.length > 1;
  const [kind, setKind] = useState<string | null>(null);
  const [reason, setReason] = useState('');
  const reasonId = useId();

  const onlyKind = several ? null : (outcomes[0]?.label ?? '').trim();
  // Start fresh each time the dialog opens.
  useEffect(() => {
    if (!open) return;
    setKind(onlyKind);
    setReason('');
  }, [open, onlyKind]);

  const chosen = outcomes.find((o) => (o.label ?? '').trim() === kind) ?? null;
  const needsReason = Boolean(chosen?.requires_reason);
  const ready = chosen != null && (!needsReason || reason.trim().length > 0);

  return (
    <Dialog
      open={open}
      onClose={onCancel}
      title={`Save changes to ${reference}`}
      subtitle={
        several
          ? `This requirement is ${stateTitle}. What kind of change is this?`
          : `This requirement is ${stateTitle}. This change needs a reason.`
      }
    >
      <form
        className="space-y-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!ready || !chosen) return;
          onConfirm({
            change_kind: several ? (chosen.label ?? '').trim() : null,
            change_reason: needsReason ? reason.trim() : null,
          });
        }}
      >
        {several ? (
          <ChangeKindChooser
            options={changeKindOptions(outcomes, targetOf)}
            value={kind}
            onChange={setKind}
          />
        ) : null}
        {needsReason ? (
          <div>
            <label
              htmlFor={reasonId}
              className="mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted"
            >
              Reason (required)
            </label>
            <textarea
              id={reasonId}
              rows={3}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              className="w-full rounded-md border border-stitch-border bg-stitch-elevated px-2 py-2 text-sm text-stitch-fg outline-hidden focus:border-stitch-accent focus:ring-1 focus:ring-stitch-accent/40"
              placeholder="Why is this change made?"
            />
          </div>
        ) : null}
        {error ? (
          <p role="alert" className="rounded-md border border-red-500/40 bg-red-500/10 px-3 py-2 text-sm text-red-800 dark:text-red-100">
            {error}
          </p>
        ) : null}
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-md border border-stitch-border px-3 py-1.5 text-xs font-bold text-stitch-fg hover:bg-stitch-elevated"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={!ready || busy}
            className="rounded-md bg-stitch-accent px-3 py-1.5 text-xs font-bold text-stitch-canvas disabled:opacity-40"
          >
            {busy ? 'Saving…' : 'Save version'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
