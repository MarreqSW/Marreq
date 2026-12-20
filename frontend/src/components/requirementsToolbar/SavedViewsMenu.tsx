import { FormEvent, useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import {
  createSavedView,
  deleteSavedView,
  listSavedViews,
  updateSavedView,
} from '@/api/client';
import type { SavedView, SavedViewVisibility } from '@/api/types';
import { useDashboard } from '@/context/DashboardContext';
import { useProjectArchived } from '@/hooks/useProjectArchived';
import {
  focusFirstMenuItem,
  useDismissOnOutsidePointer,
  useMenuKeyboard,
} from '@/hooks/useMenuKeyboard';
import {
  buildSavedViewDefinition,
  parseSavedViewDefinition,
  type RequirementsQueryState,
} from '@/utils/savedViewDefinition';
import {
  icon,
  menuItem,
  menuSectionLabel,
  menuSeparator,
  popoverPanel,
  toolbarButton,
} from './toolbarStyles';

type Props = {
  projectId: number;
  currentUserId: number | null;
  query: RequirementsQueryState;
  selectedViewId: number | null;
  onSelectView: (view: SavedView | null) => void;
  onApplyView: (view: SavedView) => void;
  /** Saved views do not apply here (Graph); the selection is kept and shown. */
  disabledReason?: string;
};

/** Whether the working query has moved away from the saved view's definition. */
function differsFromView(view: SavedView, query: RequirementsQueryState): boolean {
  const saved = parseSavedViewDefinition(view.definition);
  return (
    saved.statusFilter !== query.statusFilter ||
    saved.categoryFilter !== query.categoryFilter ||
    saved.approvalFilter !== query.approvalFilter ||
    saved.q.trim() !== query.q.trim() ||
    saved.sortColumn !== query.sortColumn ||
    (saved.sortColumn !== null && saved.sortDir !== query.sortDir) ||
    saved.columns.join(',') !== query.columns.join(',')
  );
}

/**
 * Compact saved-view selector for the Requirements toolbar (issue #465). It
 * replaces the full-width Saved views panel and keeps its behaviour: apply,
 * save the current query, update or delete your own unlocked view.
 */
export default function SavedViewsMenu({
  projectId,
  currentUserId,
  query,
  selectedViewId,
  onSelectView,
  onApplyView,
  disabledReason,
}: Props) {
  const { csrfToken } = useDashboard();
  const archived = useProjectArchived(projectId);
  const [views, setViews] = useState<SavedView[]>([]);
  const [loading, setLoading] = useState(true);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveName, setSaveName] = useState('');
  const [saveVisibility, setSaveVisibility] = useState<SavedViewVisibility>('private');
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const panelId = useId();
  const nameId = useId();
  const visibilityId = useId();

  const load = useCallback(async () => {
    setLoading(true);
    setErr(null);
    try {
      setViews(await listSavedViews(projectId));
    } catch (e) {
      setErr(e instanceof Error ? e.message : 'Failed to load saved views');
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    // On Graph only the selected view's name is needed.
    if (disabledReason && selectedViewId == null) {
      setLoading(false);
      return;
    }
    void load();
  }, [load, disabledReason, selectedViewId]);

  const close = useCallback((returnFocus: boolean) => {
    setOpen(false);
    setSaving(false);
    if (returnFocus) buttonRef.current?.focus();
  }, []);
  const dismiss = useCallback(() => close(false), [close]);
  useDismissOnOutsidePointer(open, rootRef, dismiss);
  const onMenuKeyDown = useMenuKeyboard(panelRef, close);

  useEffect(() => {
    if (!open) return;
    if (saving) nameRef.current?.focus();
    else focusFirstMenuItem(panelRef.current);
  }, [open, saving]);

  const privateViews = useMemo(() => views.filter((v) => v.visibility === 'private'), [views]);
  const sharedViews = useMemo(() => views.filter((v) => v.visibility === 'shared'), [views]);

  const selected = views.find((v) => v.id === selectedViewId) ?? null;
  const canMutateSelected = Boolean(
    selected && !selected.locked && currentUserId != null && selected.owner_id === currentUserId,
  );
  const canSave = !archived && Boolean((csrfToken ?? '').length);
  const modified = selected != null && !disabledReason && differsFromView(selected, query);
  const triggerName = selected?.name ?? 'All requirements';

  function pick(view: SavedView | null) {
    close(true);
    if (view) onApplyView(view);
    else onSelectView(null);
  }

  async function onSaveNew(e: FormEvent) {
    e.preventDefault();
    const token = csrfToken ?? '';
    if (!token || !saveName.trim()) return;
    setBusy(true);
    setErr(null);
    try {
      const created = await createSavedView(
        projectId,
        {
          name: saveName.trim(),
          description: null,
          visibility: saveVisibility,
          definition: buildSavedViewDefinition(query),
        },
        token,
      );
      setSaveName('');
      close(true);
      await load();
      onSelectView(created);
    } catch (e2) {
      setErr(e2 instanceof Error ? e2.message : 'Save failed');
    } finally {
      setBusy(false);
    }
  }

  async function onUpdateSelected() {
    if (!selected || !canMutateSelected) return;
    const token = csrfToken ?? '';
    if (!token) return;
    setBusy(true);
    setErr(null);
    try {
      const updated = await updateSavedView(
        projectId,
        selected.id,
        {
          name: selected.name,
          description: selected.description,
          visibility: selected.visibility,
          definition: buildSavedViewDefinition(query),
        },
        token,
      );
      close(true);
      await load();
      onSelectView(updated);
    } catch (e2) {
      setErr(e2 instanceof Error ? e2.message : 'Update failed');
    } finally {
      setBusy(false);
    }
  }

  async function onDeleteSelected() {
    if (!selected || !canMutateSelected) return;
    if (!window.confirm(`Delete saved view “${selected.name}”?`)) return;
    const token = csrfToken ?? '';
    if (!token) return;
    setBusy(true);
    setErr(null);
    try {
      await deleteSavedView(projectId, selected.id, token);
      close(true);
      onSelectView(null);
      await load();
    } catch (e2) {
      setErr(e2 instanceof Error ? e2.message : 'Delete failed');
    } finally {
      setBusy(false);
    }
  }

  const viewItem = (v: SavedView) => (
    <button
      key={v.id}
      type="button"
      role="menuitemradio"
      aria-checked={v.id === selectedViewId}
      disabled={busy}
      onClick={() => pick(v)}
      className={menuItem}
    >
      <span aria-hidden className={`${icon} ${v.id === selectedViewId ? 'text-stitch-accent' : 'text-transparent'}`}>
        check
      </span>
      <span className="flex-1 truncate">{v.name}</span>
      {v.locked ? (
        <span title="Used in baseline" className="text-[10px] text-stitch-muted">(locked)</span>
      ) : null}
    </button>
  );

  return (
    <div ref={rootRef} className="relative min-w-0 shrink">
      <button
        ref={buttonRef}
        type="button"
        aria-haspopup={saving ? 'dialog' : 'menu'}
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        aria-label={`Saved views: ${triggerName}${modified ? ' (modified)' : ''}`}
        aria-disabled={disabledReason || loading ? true : undefined}
        title={disabledReason ?? (modified ? 'Changed since this view was applied' : 'Saved views')}
        onClick={() => {
          if (!disabledReason && !loading) setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown' && !open && !disabledReason && !loading) {
            e.preventDefault();
            setOpen(true);
          }
        }}
        className={`${toolbarButton} w-full max-w-[9rem] shrink border @md:max-w-[14rem] border-stitch-border bg-stitch-surface`}
      >
        <span aria-hidden className={`${icon} ${selected ? 'text-stitch-accent' : ''}`}>
          {selected ? 'bookmark' : 'bookmark_border'}
        </span>
        <span className="truncate">{triggerName}</span>
        {selected?.locked ? <span aria-hidden className={`${icon} text-[14px]`}>lock</span> : null}
        {modified ? (
          <span aria-hidden className="h-1.5 w-1.5 shrink-0 rounded-full bg-stitch-accent" />
        ) : null}
        {err && !open ? <span aria-hidden title={err} className={`${icon} text-[14px] text-stitch-danger`}>error</span> : null}
        <span aria-hidden className={`${icon} text-[16px] text-stitch-muted`}>expand_more</span>
      </button>

      {open && saving ? (
        <form
          id={panelId}
          role="dialog"
          aria-label="Save current view"
          onSubmit={(e) => void onSaveNew(e)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault();
              close(true);
            }
          }}
          className={`${popoverPanel} left-0 w-72 space-y-3 p-3`}
        >
          <div>
            <label htmlFor={nameId} className="mb-1 block text-[10px] font-bold uppercase text-stitch-muted">
              Name
            </label>
            <input
              ref={nameRef}
              id={nameId}
              required
              value={saveName}
              onChange={(e) => setSaveName(e.target.value)}
              placeholder="e.g. Open items"
              className="h-8 w-full rounded-md border border-stitch-border bg-stitch-canvas px-2 text-xs text-stitch-fg outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent"
            />
          </div>
          <div>
            <label htmlFor={visibilityId} className="mb-1 block text-[10px] font-bold uppercase text-stitch-muted">
              Visibility
            </label>
            <select
              id={visibilityId}
              value={saveVisibility}
              onChange={(e) => setSaveVisibility(e.target.value as SavedViewVisibility)}
              className="h-8 w-full rounded-md border border-stitch-border bg-stitch-canvas px-2 text-xs text-stitch-fg"
            >
              <option value="private">Private</option>
              <option value="shared">Shared</option>
            </select>
          </div>
          {err ? <p role="alert" className="text-xs text-stitch-danger">{err}</p> : null}
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setSaving(false)}
              className="h-8 rounded-md px-3 text-xs text-stitch-muted hover:bg-stitch-higher"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy || !saveName.trim()}
              className="h-8 rounded-md bg-stitch-accent px-3 text-xs font-bold text-stitch-on-accent disabled:opacity-40"
            >
              Save
            </button>
          </div>
        </form>
      ) : null}

      {open && !saving ? (
        <div
          ref={panelRef}
          id={panelId}
          role="menu"
          aria-label="Saved views"
          onKeyDown={onMenuKeyDown}
          className={`${popoverPanel} left-0 w-72 max-h-96 overflow-y-auto`}
        >
          <button
            type="button"
            role="menuitemradio"
            aria-checked={selectedViewId == null}
            disabled={busy}
            onClick={() => pick(null)}
            className={menuItem}
          >
            <span aria-hidden className={`${icon} ${selectedViewId == null ? 'text-stitch-accent' : 'text-transparent'}`}>
              check
            </span>
            All requirements
          </button>
          {privateViews.length > 0 ? (
            <div role="group" aria-label="Private">
              <p aria-hidden className={menuSectionLabel}>Private</p>
              {privateViews.map(viewItem)}
            </div>
          ) : null}
          {sharedViews.length > 0 ? (
            <div role="group" aria-label="Shared">
              <p aria-hidden className={menuSectionLabel}>Shared</p>
              {sharedViews.map(viewItem)}
            </div>
          ) : null}
          {selected?.locked ? (
            <p className="mx-3 my-1 rounded-sm border border-amber-500/30 px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-amber-800 dark:text-amber-200">
              Used in baseline
            </p>
          ) : null}
          {canSave || canMutateSelected ? <div className={menuSeparator} /> : null}
          {canSave ? (
            <button type="button" role="menuitem" disabled={busy} onClick={() => setSaving(true)} className={menuItem}>
              <span aria-hidden className={icon}>bookmark_add</span>
              Save current as…
            </button>
          ) : null}
          {canMutateSelected && selected ? (
            <>
              <button
                type="button"
                role="menuitem"
                disabled={busy}
                onClick={() => void onUpdateSelected()}
                className={`${menuItem} ${modified ? 'font-semibold text-stitch-accent' : ''}`}
              >
                <span aria-hidden className={icon}>save</span>
                Update “{selected.name}”
              </button>
              <button
                type="button"
                role="menuitem"
                disabled={busy}
                onClick={() => void onDeleteSelected()}
                className={`${menuItem} text-stitch-danger`}
              >
                <span aria-hidden className={icon}>delete</span>
                Delete “{selected.name}”…
              </button>
            </>
          ) : null}
          {err ? <p role="alert" className="px-3 py-1.5 text-xs text-stitch-danger">{err}</p> : null}
        </div>
      ) : null}
    </div>
  );
}
