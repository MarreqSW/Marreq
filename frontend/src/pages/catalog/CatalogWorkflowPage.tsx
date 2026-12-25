import { useCallback, useEffect, useId, useMemo, useState } from 'react';
import { useOutletContext } from 'react-router-dom';
import { ReactFlowProvider } from 'reactflow';
import {
  getMyPermissions,
  getRequirementWorkflow,
  getRequirementWorkflowTemplate,
  saveRequirementWorkflow,
  validateRequirementWorkflow,
} from '@/api/client';
import type { RequirementWorkflowDocument, WorkflowIssue, WorkflowValidation } from '@/api/types';
import Dialog from '@/components/Dialog';
import { useDashboard } from '@/context/DashboardContext';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import WorkflowCanvas, { type WorkflowSelection } from '@/components/workflow/WorkflowCanvas';
import { StateInspector, TransitionInspector } from '@/components/workflow/WorkflowInspector';
import WorkflowListView from '@/components/workflow/WorkflowListView';
import {
  addState,
  addTransition,
  countChanges,
  draftFromDocument,
  removeState,
  removeTransition,
  stateDeleteBlocker,
  tidyLayout,
  toPayload,
  updateState,
  updateTransition,
  type TransitionKind,
  type WorkflowDraft,
} from '@/components/workflow/workflowModel';
import { inp } from './catalogUi';

type NewTransition = { kind: TransitionKind; from: string; to: string; label: string };

const secondaryButton =
  'inline-flex items-center gap-1.5 rounded-md border border-stitch-border bg-stitch-surface px-3 py-1.5 text-xs font-bold text-stitch-fg hover:border-stitch-accent/50 disabled:opacity-40';
const primaryButton =
  'inline-flex items-center gap-1.5 rounded-md bg-stitch-accent px-3 py-1.5 text-xs font-bold text-stitch-canvas disabled:opacity-40';

function issueTone(issue: WorkflowIssue) {
  return issue.severity === 'error' ? 'text-red-700 dark:text-red-300' : 'text-amber-700 dark:text-amber-300';
}

/** Project settings › Catalog › Workflow: the requirement workflow editor. */
export default function CatalogWorkflowPage() {
  const { projectId: pid } = useOutletContext<ProjectOutletContext>();
  const { csrfToken } = useDashboard();
  const token = csrfToken ?? '';
  const ids = useId();

  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [canEdit, setCanEdit] = useState(false);
  const [savedDoc, setSavedDoc] = useState<RequirementWorkflowDocument | null>(null);
  const [saved, setSaved] = useState<WorkflowDraft | null>(null);
  const [draft, setDraft] = useState<WorkflowDraft | null>(null);
  const [selection, setSelection] = useState<WorkflowSelection>(null);
  const [view, setView] = useState<'canvas' | 'list'>('canvas');
  const [validation, setValidation] = useState<WorkflowValidation | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [newTransition, setNewTransition] = useState<NewTransition | null>(null);

  const applyDocument = useCallback((doc: RequirementWorkflowDocument) => {
    const next = draftFromDocument(doc);
    setSavedDoc(doc);
    setSaved(next);
    setDraft(next);
    setValidation(null);
    setSelection((current) => {
      if (current?.type === 'state' && next.states.some((s) => s.key === current.key)) return current;
      const first = next.states.find((s) => s.is_initial) ?? next.states[0];
      return first ? { type: 'state', key: first.key } : null;
    });
  }, []);

  const load = useCallback(async () => {
    if (!Number.isFinite(pid)) return;
    setLoading(true);
    setLoadError(null);
    try {
      const [doc, perms] = await Promise.all([
        getRequirementWorkflow(pid),
        getMyPermissions(pid).catch(() => null),
      ]);
      setCanEdit(Boolean(perms?.manage_project_configuration && token.length));
      applyDocument(doc);
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : 'Failed to load the workflow');
    } finally {
      setLoading(false);
    }
  }, [pid, token, applyDocument]);

  useEffect(() => {
    void load();
  }, [load]);

  // Check the draft on the server as it changes (debounced).
  useEffect(() => {
    if (!draft || !saved || !canEdit || draft === saved) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const result = await validateRequirementWorkflow(pid, toPayload(draft), token);
        if (!cancelled && result) setValidation(result);
      } catch {
        // Keep the last result; publishing reports the server's answer anyway.
      }
    }, 400);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [draft, saved, canEdit, pid, token]);

  const changes = useMemo(() => (saved && draft ? countChanges(saved, draft) : 0), [saved, draft]);
  const issues = useMemo(() => validation?.issues ?? savedDoc?.issues ?? [], [validation, savedDoc]);
  const errors = issues.filter((i) => i.severity === 'error');
  const blockedReason = !draft
    ? null
    : draft.enabled && (errors.length > 0 || validation?.can_enable === false)
      ? 'Fix the errors before publishing an active workflow.'
      : validation?.can_save === false
        ? 'The workflow has errors that prevent saving it.'
        : null;

  const edit = useCallback((update: (d: WorkflowDraft) => WorkflowDraft) => {
    setNotice(null);
    setDraft((d) => (d ? update(d) : d));
  }, []);

  const onMoveState = useCallback(
    (key: string, x: number, y: number) => edit((d) => updateState(d, key, { canvas_x: x, canvas_y: y })),
    [edit],
  );

  function onAddState() {
    if (!draft) return;
    const result = addState(draft);
    edit(() => result.draft);
    setSelection({ type: 'state', key: result.key });
  }

  function openNewTransition(kind: TransitionKind, from?: string) {
    if (!draft || draft.states.length === 0) return;
    const fromKey =
      from ?? (selection?.type === 'state' ? selection.key : draft.states[0]!.key);
    const to = draft.states.find((s) => s.key !== fromKey)?.key ?? fromKey;
    setNewTransition({ kind, from: fromKey, to, label: '' });
  }

  function confirmNewTransition() {
    if (!draft || !newTransition) return;
    const result = addTransition(draft, newTransition.from, newTransition.to, newTransition.kind, newTransition.label.trim());
    edit(() => result.draft);
    setSelection({ type: 'transition', uid: result.uid });
    setNewTransition(null);
  }

  function onDeleteState(key: string) {
    const state = draft?.states.find((s) => s.key === key);
    if (!state || stateDeleteBlocker(state)) return;
    if (!window.confirm(`Delete the state "${state.title}" and its transitions? Publishing deletes its status.`)) return;
    edit((d) => removeState(d, key));
    setSelection(null);
  }

  async function publish(body: WorkflowDraft) {
    if (!canEdit) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const doc = await saveRequirementWorkflow(pid, toPayload(body), token);
      applyDocument(doc);
      setNotice(doc.enabled ? 'Workflow published. It now governs requirement states.' : 'Workflow saved (switched off).');
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Publishing failed');
    } finally {
      setBusy(false);
    }
  }

  function onPublish() {
    if (!draft || !saved || blockedReason) return;
    const removed = saved.states.filter((s) => !draft.states.some((d) => d.key === s.key));
    if (
      removed.length &&
      !window.confirm(`Publishing deletes ${removed.length === 1 ? 'the status' : 'the statuses'} ${removed.map((s) => `"${s.title}"`).join(', ')}. Continue?`)
    ) {
      return;
    }
    void publish(draft);
  }

  async function loadTemplate(enabled: boolean): Promise<WorkflowDraft | null> {
    setBusy(true);
    setError(null);
    try {
      const template = await getRequirementWorkflowTemplate(pid);
      return draftFromDocument({ ...template, enabled });
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Could not load the default workflow');
      return null;
    } finally {
      setBusy(false);
    }
  }

  async function onReset() {
    if (!draft) return;
    if (!window.confirm('Replace the editor contents with the Marreq default workflow? Nothing is saved until you publish.')) return;
    const next = await loadTemplate(draft.enabled);
    if (!next) return;
    setNotice(null);
    setDraft(next);
    setSelection(next.states[0] ? { type: 'state', key: next.states[0].key } : null);
  }

  async function onAdopt() {
    if (
      !window.confirm(
        'Adopt the Marreq default workflow? Matching statuses are reused and renamed, and the workflow starts governing requirement states.',
      )
    ) {
      return;
    }
    const next = await loadTemplate(true);
    if (!next) return;
    setDraft(next);
    await publish(next);
  }

  if (loading) return <p className="text-sm text-stitch-muted">Loading…</p>;
  if (loadError || !draft || !saved) {
    return (
      <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-2 text-sm text-red-800 dark:text-red-100">
        {loadError ?? 'The workflow could not be loaded.'}
      </div>
    );
  }

  const selectedState = selection?.type === 'state' ? draft.states.find((s) => s.key === selection.key) : undefined;
  const selectedTransition =
    selection?.type === 'transition' ? draft.transitions.find((t) => t.uid === selection.uid) : undefined;
  const warnings = issues.length - errors.length;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-lg font-bold text-stitch-fg">Requirement workflow</h2>
          <span
            className={`rounded-full border px-2 py-0.5 text-[11px] font-bold ${
              saved.enabled
                ? 'border-emerald-500/50 text-emerald-700 dark:text-emerald-300'
                : 'border-stitch-border text-stitch-muted'
            }`}
          >
            {saved.enabled ? 'Active' : 'Off · legacy rules'}
          </span>
          {changes > 0 ? (
            <span className="rounded-full border border-amber-500/60 px-2 py-0.5 text-[11px] font-bold text-amber-700 dark:text-amber-300">
              {changes} unsaved change{changes === 1 ? '' : 's'}
            </span>
          ) : null}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div role="group" aria-label="View" className="inline-flex rounded-md border border-stitch-border p-0.5">
            {(['canvas', 'list'] as const).map((v) => (
              <button
                key={v}
                type="button"
                aria-pressed={view === v}
                onClick={() => setView(v)}
                className={`rounded px-2.5 py-1 text-xs font-bold ${
                  view === v ? 'bg-stitch-elevated text-stitch-accent' : 'text-stitch-muted hover:text-stitch-fg'
                }`}
              >
                {v === 'canvas' ? 'Canvas' : 'List'}
              </button>
            ))}
          </div>
          <label className={`inline-flex items-center gap-2 text-xs font-semibold text-stitch-fg ${canEdit ? '' : 'opacity-60'}`}>
            <input
              type="checkbox"
              className="h-4 w-4 accent-stitch-accent"
              checked={draft.enabled}
              disabled={!canEdit || busy}
              onChange={(e) => edit((d) => ({ ...d, enabled: e.target.checked }))}
            />
            Workflow on
          </label>
          {changes > 0 ? (
            <button type="button" className={secondaryButton} disabled={busy} onClick={() => { setDraft(saved); setValidation(null); setError(null); }}>
              Discard changes
            </button>
          ) : null}
          <button type="button" className={secondaryButton} disabled={!canEdit || busy} onClick={() => void onReset()}>
            <span className="material-symbols-outlined text-base leading-none" aria-hidden>
              restart_alt
            </span>
            Reset to default
          </button>
          <button
            type="button"
            className={primaryButton}
            disabled={!canEdit || busy || changes === 0 || blockedReason != null}
            title={blockedReason ?? undefined}
            onClick={onPublish}
          >
            <span className="material-symbols-outlined text-base leading-none" aria-hidden>
              publish
            </span>
            {busy ? 'Publishing…' : 'Publish workflow'}
          </button>
        </div>
      </div>

      {!canEdit ? (
        <p className="text-xs text-stitch-muted">
          Read only. Changing the workflow needs{' '}
          <strong className="text-stitch-accent">manage project configuration</strong> permission (project admin).
        </p>
      ) : null}

      {!saved.enabled ? (
        <div
          role="region"
          aria-label="Workflow is off"
          className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-sky-500/40 bg-sky-500/10 px-4 py-3 text-sm text-stitch-fg"
        >
          <p className="max-w-3xl">
            <strong>The requirement workflow is off.</strong> The legacy rules apply: reviewers set any status and use
            Review / Approve on each requirement. Turn the workflow on to decide which moves exist, who may take them,
            and where an edit lands.
          </p>
          {canEdit ? (
            <button type="button" className={primaryButton} disabled={busy} onClick={() => void onAdopt()}>
              <span className="material-symbols-outlined text-base leading-none" aria-hidden>
                auto_fix_high
              </span>
              Adopt the default workflow
            </button>
          ) : null}
        </div>
      ) : null}

      {error ? (
        <div role="alert" className="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-2 text-sm text-red-800 dark:text-red-100">
          {error}
        </div>
      ) : null}
      {notice ? (
        <div role="status" className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-4 py-2 text-sm text-emerald-900 dark:text-emerald-100">
          {notice}
        </div>
      ) : null}

      {issues.length > 0 ? (
        <details open={errors.length > 0} className="rounded-lg border border-stitch-border bg-stitch-surface px-4 py-2">
          <summary className="cursor-pointer text-xs font-bold text-stitch-fg">
            {errors.length} error{errors.length === 1 ? '' : 's'} · {warnings} warning{warnings === 1 ? '' : 's'}
            {blockedReason && changes > 0 ? <span className="ml-2 font-normal text-stitch-muted">{blockedReason}</span> : null}
          </summary>
          <ul className="mt-2 space-y-1 pb-1">
            {issues.map((issue, i) => (
              <li key={`${issue.code}-${i}`} className={`flex items-start gap-1.5 text-xs ${issueTone(issue)}`}>
                <span className="material-symbols-outlined text-sm leading-4" aria-hidden>
                  {issue.severity === 'error' ? 'error' : 'warning'}
                </span>
                {issue.state_key && draft.states.some((s) => s.key === issue.state_key) ? (
                  <button
                    type="button"
                    className="text-left hover:underline"
                    onClick={() => setSelection({ type: 'state', key: issue.state_key! })}
                  >
                    {issue.message}
                  </button>
                ) : (
                  issue.message
                )}
              </li>
            ))}
          </ul>
        </details>
      ) : null}

      {view === 'canvas' ? (
        <ReactFlowProvider>
          <WorkflowCanvas
            draft={draft}
            selection={selection}
            editable={canEdit && !busy}
            onSelect={setSelection}
            onMoveState={onMoveState}
            onAddState={onAddState}
            onAddTransition={(kind) => openNewTransition(kind)}
            onTidy={() => edit(tidyLayout)}
          />
        </ReactFlowProvider>
      ) : (
        <div className="space-y-2">
          <div className="flex flex-wrap gap-2">
            <button type="button" className={secondaryButton} disabled={!canEdit || busy} onClick={onAddState}>
              + State
            </button>
            <button type="button" className={secondaryButton} disabled={!canEdit || busy} onClick={() => openNewTransition('move')}>
              + Transition
            </button>
            <button type="button" className={secondaryButton} disabled={!canEdit || busy} onClick={() => openNewTransition('edit')}>
              + Edit rule
            </button>
          </div>
          <WorkflowListView draft={draft} selection={selection} onSelect={setSelection} />
        </div>
      )}

      {selectedState ? (
        <StateInspector
          draft={draft}
          state={selectedState}
          issues={issues.filter((i) => i.state_key === selectedState.key)}
          editable={canEdit && !busy}
          onChange={(patch) => edit((d) => updateState(d, selectedState.key, patch))}
          onDelete={() => onDeleteState(selectedState.key)}
          onAddTransition={(from, kind) => {
            if (kind === 'edit') {
              const result = addTransition(draft, from, from, 'edit');
              edit(() => result.draft);
            } else {
              openNewTransition(kind, from);
            }
          }}
          onUpdateTransition={(uid, patch) => edit((d) => updateTransition(d, uid, patch))}
          onRemoveTransition={(uid) => edit((d) => removeTransition(d, uid))}
        />
      ) : selectedTransition ? (
        <TransitionInspector
          draft={draft}
          transition={selectedTransition}
          editable={canEdit && !busy}
          onUpdate={(patch) => edit((d) => updateTransition(d, selectedTransition.uid, patch))}
          onRemove={() => {
            edit((d) => removeTransition(d, selectedTransition.uid));
            setSelection(null);
          }}
          onSelectState={(key) => setSelection({ type: 'state', key })}
        />
      ) : (
        <p className="rounded-xl border border-dashed border-stitch-border p-6 text-center text-sm text-stitch-muted">
          Select a state or a transition to edit it.
        </p>
      )}

      <Dialog
        open={newTransition != null}
        onClose={() => setNewTransition(null)}
        title={newTransition?.kind === 'edit' ? 'New edit rule' : 'New transition'}
        subtitle={
          newTransition?.kind === 'edit'
            ? 'Where a requirement lands when its text is edited in the "from" state.'
            : 'A move changes the state without changing the text.'
        }
      >
        {newTransition ? (
          <form
            className="space-y-3"
            onSubmit={(e) => {
              e.preventDefault();
              confirmNewTransition();
            }}
          >
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label htmlFor={`${ids}-from`} className="mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted">
                  From
                </label>
                <select
                  id={`${ids}-from`}
                  className={inp}
                  value={newTransition.from}
                  onChange={(e) => setNewTransition({ ...newTransition, from: e.target.value })}
                >
                  {draft.states.map((s) => (
                    <option key={s.key} value={s.key}>
                      {s.title}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor={`${ids}-to`} className="mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted">
                  {newTransition.kind === 'edit' ? 'Lands in' : 'To'}
                </label>
                <select
                  id={`${ids}-to`}
                  className={inp}
                  value={newTransition.to}
                  onChange={(e) => setNewTransition({ ...newTransition, to: e.target.value })}
                >
                  {draft.states.map((s) => (
                    <option key={s.key} value={s.key}>
                      {s.title}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <div>
              <label htmlFor={`${ids}-label`} className="mb-1 block text-[10px] font-bold uppercase tracking-wider text-stitch-muted">
                {newTransition.kind === 'edit' ? 'Change kind' : 'Label'}
              </label>
              <input
                id={`${ids}-label`}
                className={inp}
                value={newTransition.label}
                maxLength={80}
                placeholder={newTransition.kind === 'edit' ? 'e.g. Editorial (empty: any edit)' : 'e.g. Submit'}
                onChange={(e) => setNewTransition({ ...newTransition, label: e.target.value })}
              />
            </div>
            <div className="flex justify-end gap-2">
              <button type="button" className={secondaryButton} onClick={() => setNewTransition(null)}>
                Cancel
              </button>
              <button
                type="submit"
                className={primaryButton}
                disabled={newTransition.kind === 'move' && newTransition.from === newTransition.to}
              >
                Add
              </button>
            </div>
          </form>
        ) : null}
      </Dialog>
    </div>
  );
}
