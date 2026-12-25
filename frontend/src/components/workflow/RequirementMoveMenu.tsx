import { useCallback, useId, useRef, useState } from 'react';
import { transitionRequirement } from '@/api/client';
import { ApiError } from '@/api/transport';
import type { AvailableMove, RequirementTransitions } from '@/api/types';
import Dialog from '@/components/Dialog';
import {
  focusFirstMenuItem,
  useDismissOnOutsidePointer,
  useMenuKeyboard,
} from '@/hooks/useMenuKeyboard';
import { moveLabel, stateColor } from './workflowModel';

type Props = {
  projectId: number;
  requirementId: number;
  transitions: RequirementTransitions;
  csrfToken: string;
  /** Called after a successful move, to reload the page data. */
  onMoved: () => void | Promise<void>;
};

const CONFLICT_MESSAGE =
  'This requirement changed since you opened it. Reload to see the current version, then move it again.';

/** "Move to…" menu over the workflow moves out of a requirement's current state. */
export default function RequirementMoveMenu({
  projectId,
  requirementId,
  transitions,
  csrfToken,
  onMoved,
}: Props) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<{ message: string; conflict: boolean } | null>(null);
  const [reasonFor, setReasonFor] = useState<AvailableMove | null>(null);
  const [reason, setReason] = useState('');
  const rootRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuId = useId();
  const reasonId = useId();

  const close = useCallback((returnFocus: boolean) => {
    setOpen(false);
    if (returnFocus) triggerRef.current?.focus();
  }, []);
  const onMenuKeyDown = useMenuKeyboard(menuRef, close);
  useDismissOnOutsidePointer(open, rootRef, () => setOpen(false));

  async function move(target: AvailableMove, why: string | null) {
    const toStatusId = target.to_state.status_id ?? target.transition.to_status_id;
    if (toStatusId == null) return;
    setBusy(true);
    setError(null);
    try {
      await transitionRequirement(
        projectId,
        requirementId,
        {
          to_status_id: toStatusId,
          reason: why,
          expected_version_id: transitions.current_version_id ?? null,
        },
        csrfToken,
      );
      setReasonFor(null);
      await onMoved();
    } catch (e) {
      const conflict = e instanceof ApiError && e.status === 409;
      setError({
        message: conflict ? CONFLICT_MESSAGE : e instanceof Error ? e.message : 'Move failed',
        conflict,
      });
    } finally {
      setBusy(false);
    }
  }

  function choose(target: AvailableMove) {
    if (!target.allowed) return;
    setOpen(false);
    if (target.transition.requires_reason) {
      setReason('');
      setError(null);
      setReasonFor(target);
      return;
    }
    void move(target, null);
  }

  const moves = transitions.moves;

  return (
    <div ref={rootRef} className="relative inline-flex flex-col items-start">
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        disabled={busy || moves.length === 0 || !csrfToken}
        title={moves.length === 0 ? 'No moves out of this state' : undefined}
        onClick={() => {
          setOpen((v) => !v);
          requestAnimationFrame(() => focusFirstMenuItem(menuRef.current));
        }}
        className="inline-flex items-center gap-1 rounded-md border border-stitch-accent/50 px-2.5 py-1 text-[10px] font-bold uppercase tracking-wider text-stitch-accent hover:bg-stitch-accent/10 disabled:opacity-40"
      >
        <span className="material-symbols-outlined text-sm" aria-hidden>
          moving
        </span>
        {busy ? 'Moving…' : 'Move to…'}
        <span className="material-symbols-outlined text-sm" aria-hidden>
          expand_more
        </span>
      </button>
      {open ? (
        <div
          ref={menuRef}
          id={menuId}
          role="menu"
          aria-label="Move to"
          onKeyDown={onMenuKeyDown}
          className="absolute left-0 top-full z-40 mt-1 w-80 rounded-lg border border-stitch-border bg-stitch-surface p-1 shadow-2xl"
        >
          {moves.map((m) => {
            const label = moveLabel(m.transition, m.to_state);
            return (
              <button
                key={`${m.transition.id ?? m.transition.to_key}-${label}`}
                type="button"
                role="menuitem"
                aria-disabled={!m.allowed}
                title={m.allowed ? undefined : m.blocked_reason}
                onClick={() => choose(m)}
                className={`flex w-full items-start gap-2 rounded-md px-3 py-2 text-left text-sm ${
                  m.allowed
                    ? 'text-stitch-fg hover:bg-stitch-elevated focus:bg-stitch-elevated'
                    : 'cursor-not-allowed text-stitch-muted'
                } outline-hidden`}
              >
                <span
                  aria-hidden
                  className="mt-1.5 inline-block h-2 w-2 shrink-0 rounded-full"
                  style={{ backgroundColor: stateColor(m.to_state) }}
                />
                <span className="min-w-0 flex-1">
                  <span className="flex items-center gap-1 font-semibold">
                    {label}
                    {m.transition.reviewers_only ? (
                      <span className="material-symbols-outlined text-sm text-amber-500" title="Reviewers only">
                        shield
                      </span>
                    ) : null}
                  </span>
                  <span className="block text-xs text-stitch-muted">
                    → {m.to_state.title}
                    {m.transition.requires_reason ? ' · reason required' : ''}
                  </span>
                  {!m.allowed && m.blocked_reason ? (
                    <span className="mt-0.5 block text-xs text-amber-700 dark:text-amber-300">
                      {m.blocked_reason}
                    </span>
                  ) : null}
                </span>
              </button>
            );
          })}
        </div>
      ) : null}
      {error && !reasonFor ? (
        <p role="alert" className="mt-2 text-xs text-red-700 dark:text-red-200">
          {error.message}{' '}
          {error.conflict ? (
            <button
              type="button"
              onClick={() => {
                setError(null);
                void onMoved();
              }}
              className="font-bold text-stitch-accent underline"
            >
              Reload
            </button>
          ) : null}
        </p>
      ) : null}
      <Dialog
        open={reasonFor != null}
        onClose={() => setReasonFor(null)}
        title={reasonFor ? moveLabel(reasonFor.transition, reasonFor.to_state) : ''}
        subtitle={reasonFor ? `Moves the requirement to ${reasonFor.to_state.title}. This move needs a reason.` : undefined}
      >
        <form
          className="space-y-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (reasonFor && reason.trim()) void move(reasonFor, reason.trim());
          }}
        >
          <div>
            <label
              htmlFor={reasonId}
              className="mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted"
            >
              Reason
            </label>
            <textarea
              id={reasonId}
              rows={3}
              autoFocus
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              className="w-full rounded-md border border-stitch-border bg-stitch-elevated px-2 py-2 text-sm text-stitch-fg outline-hidden focus:border-stitch-accent focus:ring-1 focus:ring-stitch-accent/40"
            />
          </div>
          {error ? (
            <p role="alert" className="rounded-md border border-red-500/40 bg-red-500/10 px-3 py-2 text-sm text-red-800 dark:text-red-100">
              {error.message}
            </p>
          ) : null}
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setReasonFor(null)}
              className="rounded-md border border-stitch-border px-3 py-1.5 text-xs font-bold text-stitch-fg hover:bg-stitch-elevated"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy || !reason.trim()}
              className="rounded-md bg-stitch-accent px-3 py-1.5 text-xs font-bold text-stitch-canvas disabled:opacity-40"
            >
              {busy ? 'Moving…' : 'Move'}
            </button>
          </div>
        </form>
      </Dialog>
    </div>
  );
}
