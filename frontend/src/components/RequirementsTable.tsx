import { useCallback, useEffect, useEffectEvent, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { useDashboard } from '@/context/DashboardContext';
import { escapeSpreadsheetCsv, downloadCsv } from '@/utils/tableUtils';
import { formatUserLabel } from '@/utils/userLabel';
import { preventEditNavigationIfUnconfirmed } from '@/utils/confirmEditApprovedRequirement';
import { Pagination } from '@/components/table/Pagination';
import { CsvDownloadButton, ExcelDownloadButton } from '@/components/table/CsvDownloadButton';
import SavedViewsToolbar from '@/components/SavedViewsToolbar';
import RequirementReviewCard from '@/components/RequirementReviewCard';
import { ApiError } from '@/api/transport';
import RequirementTableNavigationGuard from './RequirementTableNavigationGuard';
import RequirementTableSaveDialog from './RequirementTableSaveDialog';
import { stageEdit, type EditableField, type EditValues, type PendingEdit } from './requirementTableEdits';
import {
  getMyPermissions,
  getSavedView,
  listCategories,
  listProjectMembers,
  listRequirementStatuses,
  listRequirements,
  listUsersOptional,
  listVerificationMethodsByProject,
  patchRequirementByProject,
  downloadRequirementsXlsx,
} from '@/api/client';
import type {
  Category,
  EffectivePermissions,
  ProjectMember,
  Requirement,
  RequirementsColumnId,
  RequirementsSortColumn,
  RequirementStatus,
  SavedView,
  User,
  VerificationMethod,
} from '@/api/types';
import {
  defaultQueryState,
  parseSavedViewDefinition,
  type RequirementsQueryState,
} from '@/utils/savedViewDefinition';
import { StatusBadge } from './StatusBadge';

function formatModified(iso: string): string {
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, '0');
    const day = String(d.getDate()).padStart(2, '0');
    const h = String(d.getHours()).padStart(2, '0');
    const min = String(d.getMinutes()).padStart(2, '0');
    return `${y}-${m}-${day} ${h}:${min}`;
  } catch {
    return iso;
  }
}

function approvalLabel(state: string): string {
  return state.replace(/_/g, ' ').toUpperCase();
}

/** Comma-separated verification method titles for table display. */
function verificationMethodsText(ids: number[], methods: VerificationMethod[]): string {
  if (!ids.length) return '—';
  return ids
    .map((id) => methods.find((m) => m.id === id)?.title?.trim() || `#${id}`)
    .join(', ');
}

/** Parent ids from list API (`parent_requirement_ids`) or legacy single `parent_id`. */
function parentRequirementIdsForDisplay(req: Requirement): number[] {
  const ids = req.parent_requirement_ids;
  if (ids != null && ids.length > 0) return ids;
  if (req.parent_id != null) return [req.parent_id];
  return [];
}

type ViewMode = 'table' | 'list';

export default function RequirementsTable({
  projectId,
  basePath,
  globalSearch,
  setGlobalSearch,
  viewMode,
}: {
  projectId: number;
  basePath: string;
  globalSearch: string;
  setGlobalSearch: (q: string) => void;
  viewMode: ViewMode;
}) {
  const { csrfToken, dashboard } = useDashboard();
  const [searchParams, setSearchParams] = useSearchParams();
  const currentUserId =
    dashboard?.user &&
    typeof dashboard.user === 'object' &&
    dashboard.user !== null &&
    'id' in dashboard.user &&
    typeof (dashboard.user as { id: unknown }).id === 'number'
      ? (dashboard.user as { id: number }).id
      : null;
  const [requirements, setRequirements] = useState<Requirement[]>([]);
  const [statuses, setStatuses] = useState<RequirementStatus[]>([]);
  const [users, setUsers] = useState<User[] | null>(null);
  const [categories, setCategories] = useState<Category[]>([]);
  const [members, setMembers] = useState<ProjectMember[]>([]);
  const [verificationMethods, setVerificationMethods] = useState<VerificationMethod[]>([]);
  const [perms, setPerms] = useState<EffectivePermissions | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [pending, setPending] = useState<Map<number, PendingEdit>>(() => new Map());
  const [confirming, setConfirming] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveMessage, setSaveMessage] = useState('');
  const [refreshVersion, setRefreshVersion] = useState(0);
  const submitting = useRef(false);
  const saveButton = useRef<HTMLButtonElement>(null);
  const editButton = useRef<HTMLButtonElement>(null);
  const discardButton = useRef<HTMLButtonElement>(null);
  const [exportingXlsx, setExportingXlsx] = useState(false);
  const [exportErr, setExportErr] = useState<string | null>(null);
  const [statusFilter, setStatusFilter] = useState<'all' | number>('all');
  const [categoryFilter, setCategoryFilter] = useState<'all' | number>('all');
  // Deep-link: ?approval=draft|reviewed|approved (e.g. from the start screen, issue #387).
  const [approvalFilter, setApprovalFilter] = useState<'all' | string>(() => {
    const requested = searchParams.get('approval');
    return requested && ['draft', 'reviewed', 'approved'].includes(requested) ? requested : 'all';
  });
  const [sortColumn, setSortColumn] = useState<RequirementsSortColumn>(null);
  const [sortDir, setSortDir] = useState<'asc' | 'desc'>('asc');
  const [visibleColumns, setVisibleColumns] = useState<RequirementsColumnId[]>(
    () => defaultQueryState().columns,
  );
  const [selectedViewId, setSelectedViewId] = useState<number | null>(null);
  const [defaultPageSize, setDefaultPageSize] = useState(() => defaultQueryState().pageSize);
  const pageSizeParam = searchParams.get('page_size');
  const pageSize = pageSizeParam && ['25', '50', '100'].includes(pageSizeParam)
    ? Number(pageSizeParam)
    : defaultPageSize;
  const pageParam = searchParams.get('page');
  const parsedPage = pageParam && /^[1-9]\d*$/.test(pageParam) ? Number(pageParam) : 1;
  const page = Number.isSafeInteger(parsedPage) ? parsedPage : 1;
  const setPage = useCallback((nextPage: number, replace = false) => {
    const nextValue = nextPage === 1 ? null : String(nextPage);
    if (pageParam === nextValue) return;
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev);
      if (nextValue === null) next.delete('page');
      else next.set('page', nextValue);
      return next;
    }, { replace });
  }, [pageParam, setSearchParams]);
  const q = globalSearch.trim().toLowerCase();
  const previousSearch = useRef(q);
  const [initialSavedViewId] = useState(() => Number(searchParams.get('saved_view')));
  const [restoringSavedView, setRestoringSavedView] = useState(
    () => Number.isSafeInteger(initialSavedViewId) && initialSavedViewId > 0,
  );

  const queryState: RequirementsQueryState = useMemo(
    () => ({
      statusFilter,
      categoryFilter,
      approvalFilter,
      q: globalSearch,
      sortColumn,
      sortDir,
      columns: visibleColumns,
      viewMode,
      pageSize,
    }),
    [
      statusFilter,
      categoryFilter,
      approvalFilter,
      globalSearch,
      sortColumn,
      sortDir,
      visibleColumns,
      viewMode,
      pageSize,
    ],
  );

  const applyQueryState = useCallback(
    (state: RequirementsQueryState) => {
      setStatusFilter(state.statusFilter);
      setCategoryFilter(state.categoryFilter);
      setApprovalFilter(state.approvalFilter);
      previousSearch.current = state.q.trim().toLowerCase();
      setGlobalSearch(state.q);
      setSortColumn(state.sortColumn);
      setSortDir(state.sortDir);
      setVisibleColumns(state.columns);
      setDefaultPageSize(state.pageSize);
    },
    [setGlobalSearch],
  );

  const onApplyView = (view: SavedView) => {
    const state = parseSavedViewDefinition(view.definition);
    setSelectedViewId(view.id);
    applyQueryState(state);
    const next = new URLSearchParams(searchParams);
    next.set('saved_view', String(view.id));
    if (state.viewMode === 'list') next.set('view', 'list');
    else next.delete('view');
    next.delete('page');
    next.delete('page_size');
    setSearchParams(next, { replace: true });
  };

  const onSelectView = useCallback(
    (view: SavedView | null) => {
      setSelectedViewId(view?.id ?? null);
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (view) next.set('saved_view', String(view.id));
          else next.delete('saved_view');
          return next;
        },
        { replace: true },
      );
    },
    [setSearchParams],
  );

  const colVisible = useCallback(
    (id: RequirementsColumnId) => visibleColumns.includes(id),
    [visibleColumns],
  );

  const toggleColumn = useCallback((id: RequirementsColumnId) => {
    setVisibleColumns((prev) => {
      if (prev.includes(id)) {
        if (prev.length <= 1) return prev;
        return prev.filter((c) => c !== id);
      }
      return [...prev, id];
    });
  }, []);

  const requirementsQuery = useMemo(() => ({
    projectId,
    options: {
      status_id: statusFilter === 'all' ? undefined : statusFilter,
      category_id: categoryFilter === 'all' ? undefined : categoryFilter,
      approval_state: approvalFilter === 'all' ? undefined : approvalFilter,
      sort_column: sortColumn ?? undefined,
      sort_dir: sortColumn ? sortDir : undefined,
      view_id: selectedViewId ?? undefined,
    },
  }), [projectId, statusFilter, categoryFilter, approvalFilter, sortColumn, sortDir, selectedViewId]);
  const [completedQuery, setCompletedQuery] = useState<typeof requirementsQuery | null>(null);
  const loading = restoringSavedView || completedQuery !== requirementsQuery;

  useEffect(() => {
    if (restoringSavedView) return;
    const { projectId, options } = requirementsQuery;
    let cancelled = false;
    (async () => {
      setErr(null);
      try {
        const [reqs, st, u, cat, mem, methods, permRes] = await Promise.all([
          listRequirements(projectId, options),
          listRequirementStatuses(),
          listUsersOptional(),
          listCategories(),
          listProjectMembers(projectId),
          listVerificationMethodsByProject(projectId),
          getMyPermissions(projectId).catch(() => null),
        ]);
        if (cancelled) return;
        setRequirements(reqs);
        setStatuses(st);
        setUsers(u);
        setCategories(cat.filter((c) => c.project_id === projectId));
        setMembers(mem);
        setVerificationMethods(methods);
        setPerms(permRes);
      } catch (e) {
        if (!cancelled) setErr(e instanceof Error ? e.message : 'Load failed');
      } finally {
        if (!cancelled) setCompletedQuery(requirementsQuery);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [requirementsQuery, restoringSavedView, refreshVersion]);

  // Restore the linked view before its filters and page size can be used to validate the page.
  const restoreSavedView = useEffectEvent((view: SavedView) => {
    const state = parseSavedViewDefinition(view.definition);
    setSelectedViewId(view.id);
    applyQueryState(state);
    const next = new URLSearchParams(searchParams);
    if (state.viewMode === 'list') next.set('view', 'list');
    else next.delete('view');
    if (next.toString() !== searchParams.toString()) setSearchParams(next, { replace: true });
  });

  useEffect(() => {
    if (!restoringSavedView) return;
    let cancelled = false;
    (async () => {
      try {
        const view = await getSavedView(projectId, initialSavedViewId);
        if (!cancelled) restoreSavedView(view);
      } catch {
        /* ignore missing / forbidden view */
      } finally {
        if (!cancelled) setRestoringSavedView(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [initialSavedViewId, projectId, restoringSavedView]);

  const statusById = useMemo(() => {
    const m = new Map<number, RequirementStatus>();
    for (const s of statuses) m.set(s.id, s);
    return m;
  }, [statuses]);

  const userLabel = useCallback(
    (id: number) => formatUserLabel(id, { members, users }),
    [members, users],
  );

  const categoryById = useMemo(() => {
    const m = new Map<number, string>();
    for (const c of categories) m.set(c.id, c.title);
    return m;
  }, [categories]);

  /** Reference code (KEY) per requirement id — used for parent column display. */
  const reqKeyById = useMemo(() => {
    const m = new Map<number, string>();
    for (const r of requirements) {
      const key = (r.reference_code ?? '').trim();
      m.set(r.id, key || `#${r.id}`);
    }
    return m;
  }, [requirements]);

  const reqTitleById = useMemo(() => {
    const m = new Map<number, string>();
    for (const r of requirements) m.set(r.id, r.title);
    return m;
  }, [requirements]);

  const canEdit = Boolean(perms?.edit_requirements && (csrfToken ?? '').length);
  const canEditStatus = Boolean(
    perms?.edit_requirements && perms?.is_project_reviewer && (csrfToken ?? '').length,
  );

  function changeField<K extends EditableField>(req: Requirement, field: K, value: EditValues[K]) {
    const currentVersion = req.current_version_id;
    if (!editing || !canEdit || submitting.current || currentVersion == null) return;
    if (req.approval_state.toLowerCase() !== 'draft') return;
    if (field === 'status_id' && !canEditStatus) return;
    setPending((current) => stageEdit(current, { ...req, current_version_id: currentVersion }, field, value));
    setSaveMessage('');
  }

  function cancelConfirmation() {
    setConfirming(false);
    saveButton.current?.focus();
  }

  function endEditing() {
    if (submitting.current) return;
    const affected = pending.size === 1 ? '1 requirement' : `${pending.size} requirements`;
    if (pending.size && !window.confirm(`Discard changes to ${affected}?`)) return;
    setPending(new Map());
    setEditing(false);
    setSaveMessage('');
    requestAnimationFrame(() => editButton.current?.focus());
  }

  async function savePending() {
    if (submitting.current || !csrfToken || !canEdit || !pending.size) return;
    submitting.current = true;
    setConfirming(false);
    setSaving(true);
    setSaveMessage('');
    const failures = new Map<number, PendingEdit>();
    const successes = new Map<number, Requirement>();
    for (const [id, entry] of pending) {
      try {
        const updated = await patchRequirementByProject(projectId, id, {
          ...entry.changes,
          expected_version_id: entry.original.current_version_id,
          expected_approval_state: 'draft',
        }, csrfToken);
        successes.set(id, updated);
      } catch (error) {
        const message = error instanceof ApiError && error.status === 409
          ? 'Changed since editing began. Open the current requirement to compare, then discard this staged edit before editing the latest version.'
          : error instanceof Error ? error.message : 'Save failed.';
        failures.set(id, { ...entry, error: message });
      }
    }
    setRequirements((rows) => rows.map((row) => {
      const updated = successes.get(row.id);
      if (!updated) return row;
      const changes = pending.get(row.id)?.changes;
      return {
        ...row,
        ...updated,
        parent_id: row.parent_id,
        parent_requirement_ids: row.parent_requirement_ids,
        custom_fields: row.custom_fields,
        verification_method_ids: changes?.verification_method_ids ?? row.verification_method_ids,
      };
    }));
    setPending(failures);
    submitting.current = false;
    setSaving(false);
    if (!failures.size) setEditing(false);
    setSaveMessage(`${successes.size} saved. ${failures.size} still unsaved.`);
    setRefreshVersion((version) => version + 1);
    requestAnimationFrame(() => (failures.size ? saveButton.current : editButton.current)?.focus());
  }

  function discardFailedEdit(id: number) {
    setPending((current) => {
      const next = new Map(current);
      next.delete(id);
      return next;
    });
    setSaveMessage('');
    setRefreshVersion((version) => version + 1);
  }

  const statusOptions = useMemo(() => {
    const forProject = statuses.filter((s) => s.project_id === projectId);
    return forProject.length > 0 ? forProject : statuses;
  }, [statuses, projectId]);

  const filtered = useMemo(() => {
    let rows = requirements.filter((req) => {
      if (statusFilter !== 'all' && req.status_id !== statusFilter) return false;
      if (categoryFilter !== 'all' && req.category_id !== categoryFilter) return false;
      if (
        approvalFilter !== 'all' &&
        req.approval_state.toLowerCase() !== approvalFilter.toLowerCase()
      ) {
        return false;
      }
      if (!q) return true;
      const blob = [req.reference_code, req.title, req.description, String(req.id)]
        .join(' ')
        .toLowerCase();
      return blob.includes(q);
    });

    if (sortColumn) {
      const dir = sortDir === 'desc' ? -1 : 1;
      rows = [...rows].sort((a, b) => {
        const cmp = (left: string | number, right: string | number) => {
          if (left < right) return -1 * dir;
          if (left > right) return 1 * dir;
          return 0;
        };
        switch (sortColumn) {
          case 'key':
            return cmp(a.reference_code || '', b.reference_code || '');
          case 'title':
            return cmp(a.title.toLowerCase(), b.title.toLowerCase());
          case 'category':
            return cmp(
              (categoryById.get(a.category_id) ?? '').toLowerCase(),
              (categoryById.get(b.category_id) ?? '').toLowerCase(),
            );
          case 'status':
            return cmp(
              (statusById.get(a.status_id)?.title ?? '').toLowerCase(),
              (statusById.get(b.status_id)?.title ?? '').toLowerCase(),
            );
          case 'approval':
            return cmp(a.approval_state, b.approval_state);
          case 'modified':
            return cmp(a.update_date, b.update_date);
          case 'author':
            return cmp(userLabel(a.author_id).toLowerCase(), userLabel(b.author_id).toLowerCase());
          default:
            return 0;
        }
      });
    }
    return rows;
  }, [
    requirements,
    statusFilter,
    categoryFilter,
    approvalFilter,
    q,
    sortColumn,
    sortDir,
    categoryById,
    statusById,
    userLabel,
  ]);

  const pageCount = Math.max(1, Math.ceil(filtered.length / pageSize));
  const safePage = Math.min(page, pageCount);

  useEffect(() => {
    // Global Search is owned by the project layout. Only a change after mounting resets the page.
    if (previousSearch.current !== q) {
      previousSearch.current = q;
      setPage(1, true);
    } else if (!loading && !err) {
      setPage(safePage, true);
    }
  }, [q, loading, err, safePage, setPage]);
  const sliceStart = (safePage - 1) * pageSize;
  const pageRows = useMemo(
    () => filtered.slice(sliceStart, sliceStart + pageSize),
    [filtered, sliceStart, pageSize],
  );

  const resetFilters = () => {
    if (statusFilter !== 'all' || categoryFilter !== 'all' || approvalFilter !== 'all' ||
      sortColumn !== null || sortDir !== 'asc') {
      setPage(1, true);
    }
    setStatusFilter('all');
    setCategoryFilter('all');
    setApprovalFilter('all');
    setSortColumn(null);
    setSortDir('asc');
  };

  const exportCsv = useCallback(() => {
    const headers = [
      'Key',
      'Title',
      'Category',
      'Parent ids',
      'Status',
      'Approval',
      'Verification method ids',
      'Modified',
      'Author',
      'Description',
      'Rationale',
    ];
    const rows = filtered.map((req) => {
      const st = statusById.get(req.status_id);
      return [
        req.reference_code || `#${req.id}`,
        req.title,
        categoryById.get(req.category_id) ?? '',
        parentRequirementIdsForDisplay(req).join(';'),
        st?.title ?? '',
        req.approval_state,
        (req.verification_method_ids ?? []).join(';'),
        formatModified(req.update_date),
        userLabel(req.author_id),
        req.description,
        req.justification ?? '',
      ].map(escapeSpreadsheetCsv);
    });
    downloadCsv(`requirements-project-${projectId}.csv`, headers, rows);
  }, [filtered, statusById, categoryById, userLabel, projectId]);

  const exportXlsx = useCallback(async () => {
    setExportErr(null);
    setExportingXlsx(true);
    try {
      await downloadRequirementsXlsx(projectId);
    } catch (e) {
      setExportErr(e instanceof Error ? e.message : 'Excel export failed');
    } finally {
      setExportingXlsx(false);
    }
  }, [projectId]);

  if (loading && !editing) {
    return (
      <div className="p-8 text-center text-stitch-muted font-mono italic border border-stitch-border rounded-xl bg-stitch-surface">
        Loading registry…
      </div>
    );
  }

  if (err && !editing) {
    return (
      <div className="p-4 rounded-xl bg-red-500/10 border border-red-500/25 text-red-200 text-sm">
        {err}
      </div>
    );
  }

  const cellInput =
    'w-full min-w-[90px] text-xs bg-stitch-elevated border border-stitch-accent/50 rounded-md px-2 py-1.5 text-stitch-fg focus-visible:ring-2 focus-visible:ring-stitch-accent disabled:opacity-50';
  const editAction = 'rounded-md border border-stitch-border px-3 py-2 text-sm font-semibold text-stitch-fg hover:bg-stitch-higher focus-visible:ring-2 focus-visible:ring-stitch-accent disabled:opacity-50';
  const pendingLabel = <span className="block text-[10px] font-semibold text-stitch-accent">Unsaved</span>;

  function valueLabel(field: EditableField, value: EditValues[EditableField] | undefined): string {
    if (field === 'verification_method_ids') return verificationMethodsText(Array.isArray(value) ? value : [], verificationMethods);
    if (field === 'category_id') return categoryById.get(Number(value)) ?? `Category #${value}`;
    if (field === 'status_id') return statusById.get(Number(value))?.title ?? `Status #${value}`;
    return String(value || '—');
  }

  return (
    <div className="space-y-6">
      <RequirementTableNavigationGuard pending={pending.size > 0} saving={saving} />
      {confirming && (
        <RequirementTableSaveDialog
          edits={pending}
          valueLabel={valueLabel}
          onCancel={cancelConfirmation}
          onConfirm={() => void savePending()}
        />
      )}
      <div role="status" className={saveMessage ? 'text-sm text-stitch-fg' : 'sr-only'}>{saveMessage}</div>
      {(editing || (canEdit && viewMode === 'table')) && (
        <section aria-label="Requirement editing" className="flex flex-wrap items-center gap-3">
          {editing ? (
            <>
              <div className="mr-auto text-sm text-stitch-muted">
                <p className="font-semibold text-stitch-fg">Editing requirements</p>
                <p role="status">{pending.size} {pending.size === 1 ? 'requirement' : 'requirements'} with unsaved changes</p>
                <p>Use the detail editor for Reviewed or Approved requirements.</p>
              </div>
              <button
                ref={saveButton}
                type="button"
                className={editAction}
                disabled={!pending.size || saving || !canEdit}
                onClick={() => setConfirming(true)}
              >
                {saving ? 'Saving…' : 'Save changes'}
              </button>
              <button ref={discardButton} type="button" className={editAction} disabled={saving} onClick={endEditing}>
                Discard changes
              </button>
            </>
          ) : (
            <button type="button" ref={editButton} className={editAction} onClick={() => {
              setSaveMessage('');
              setEditing(true);
              requestAnimationFrame(() => discardButton.current?.focus());
            }}>
              Edit mode
            </button>
          )}
        </section>
      )}
      {err && <p role="alert" className="text-sm text-red-300">Could not refresh requirements. {err}</p>}
      {[...pending].filter(([, entry]) => entry.error).map(([id, entry]) => (
        <div key={id} role="alert" className="flex flex-wrap items-center gap-3 rounded-lg border border-red-500/30 p-3 text-sm text-stitch-fg">
          <span>{entry.original.reference_code || `REQ-${id}`}: {entry.error}</span>
          <a target="_blank" rel="noreferrer" className="text-stitch-accent underline" href={`${basePath}/requirements/${id}`}>
            Open current requirement (new tab)
          </a>
          <button type="button" className={editAction} disabled={saving} onClick={() => {
            if (window.confirm('Discard this requirement’s staged changes?')) discardFailedEdit(id);
          }}>Discard this edit</button>
        </div>
      ))}

      <SavedViewsToolbar
        projectId={projectId}
        currentUserId={currentUserId}
        query={queryState}
        selectedViewId={selectedViewId}
        onSelectView={onSelectView}
        onApplyView={onApplyView}
      />

      {/* Filters bar — Image 2.html */}
      <div className="bg-stitch-elevated p-4 rounded-xl border border-stitch-border flex flex-wrap items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-2 md:gap-3">
          <div className="flex items-center gap-2 px-3 py-1.5 bg-stitch-surface border border-stitch-border rounded-sm text-xs text-stitch-muted">
            <span className="material-symbols-outlined text-sm">filter_list</span>
            <span>Status:</span>
            <select
              aria-label="Filter by status"
              value={statusFilter === 'all' ? 'all' : String(statusFilter)}
              onChange={(e) => {
                const v = e.target.value;
                setStatusFilter(v === 'all' ? 'all' : Number(v));
                setPage(1, true);
              }}
              className="bg-transparent text-stitch-accent font-bold text-xs border-none outline-hidden cursor-pointer"
            >
              <option value="all">All</option>
              {statusOptions.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.title}
                </option>
              ))}
            </select>
          </div>
          <div className="flex items-center gap-2 px-3 py-1.5 bg-stitch-surface border border-stitch-border rounded-sm text-xs text-stitch-muted">
            <span>Category:</span>
            <select
              aria-label="Filter by category"
              value={categoryFilter === 'all' ? 'all' : String(categoryFilter)}
              onChange={(e) => {
                const v = e.target.value;
                setCategoryFilter(v === 'all' ? 'all' : Number(v));
                setPage(1, true);
              }}
              className="bg-transparent text-stitch-accent font-bold text-xs border-none outline-hidden cursor-pointer"
            >
              <option value="all">All</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.title}
                </option>
              ))}
            </select>
          </div>
          <div className="flex items-center gap-2 px-3 py-1.5 bg-stitch-surface border border-stitch-border rounded-sm text-xs text-stitch-muted">
            <span>Approval:</span>
            <select
              aria-label="Filter by approval"
              value={approvalFilter}
              onChange={(e) => {
                setApprovalFilter(e.target.value);
                setPage(1, true);
              }}
              className="bg-transparent text-stitch-accent font-bold text-xs border-none outline-hidden cursor-pointer"
            >
              <option value="all">All</option>
              <option value="draft">Draft</option>
              <option value="reviewed">Reviewed</option>
              <option value="approved">Approved</option>
            </select>
          </div>
          <div className="flex items-center gap-2 px-3 py-1.5 bg-stitch-surface border border-stitch-border rounded-sm text-xs text-stitch-muted">
            <span>Sort:</span>
            <select
              aria-label="Sort requirements"
              value={sortColumn ?? ''}
              onChange={(e) => {
                const v = e.target.value;
                setSortColumn(v ? (v as Exclude<RequirementsSortColumn, null>) : null);
                setPage(1, true);
              }}
              className="bg-transparent text-stitch-accent font-bold text-xs border-none outline-hidden cursor-pointer"
            >
              <option value="">Default</option>
              <option value="key">Key</option>
              <option value="title">Title</option>
              <option value="category">Category</option>
              <option value="status">Status</option>
              <option value="approval">Approval</option>
              <option value="modified">Modified</option>
              <option value="author">Author</option>
            </select>
            <button
              type="button"
              disabled={!sortColumn}
              onClick={() => {
                setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
                setPage(1, true);
              }}
              className="text-stitch-accent font-bold disabled:opacity-40"
              title="Toggle sort direction"
            >
              {sortDir === 'asc' ? '↑' : '↓'}
            </button>
          </div>
          {viewMode === 'table' ? (
            <details className="relative">
              <summary className="list-none cursor-pointer text-xs text-stitch-accent font-bold flex items-center gap-1">
                <span className="material-symbols-outlined text-sm">view_column</span>
                Columns
              </summary>
              <div className="absolute z-20 mt-2 left-0 min-w-[160px] rounded-lg border border-stitch-border bg-stitch-surface p-2 shadow-stitch space-y-1">
                {(
                  [
                    ['key', 'Key'],
                    ['title', 'Title'],
                    ['category', 'Category'],
                    ['parents', 'Parents'],
                    ['status', 'Status'],
                    ['approval', 'Approval'],
                    ['verification', 'Verification'],
                    ['modified', 'Modified'],
                    ['author', 'Author'],
                    ['actions', 'Actions'],
                  ] as const
                ).map(([id, label]) => (
                  <label
                    key={id}
                    className="flex items-center gap-2 text-xs text-stitch-fg/90 px-1 py-0.5"
                  >
                    <input
                      type="checkbox"
                      checked={colVisible(id)}
                      onChange={() => toggleColumn(id)}
                    />
                    {label}
                  </label>
                ))}
              </div>
            </details>
          ) : null}
          <div className="hidden sm:block h-4 w-px bg-stitch-border mx-1" />
          <button
            type="button"
            onClick={resetFilters}
            className="text-xs text-stitch-accent font-bold flex items-center gap-1 hover:underline"
          >
            <span className="material-symbols-outlined text-sm">restart_alt</span>
            Reset Filters
          </button>
        </div>
        <div className="flex items-center gap-4">
          <p className="text-[10px] text-stitch-muted font-mono">
            {filtered.length.toLocaleString()} Requirements found
          </p>
          <CsvDownloadButton onClick={exportCsv} />
          <ExcelDownloadButton onClick={exportXlsx} busy={exportingXlsx} />
        </div>
      </div>

      {exportErr ? (
        <p className="mb-4 text-xs text-red-300" role="alert">
          {exportErr}
        </p>
      ) : null}

      {viewMode === 'list' ? (
        <ul aria-label="Requirements for review" className="space-y-3">
          {pageRows.map((req) => (
            <li key={req.id}>
              <RequirementReviewCard
                requirement={req}
                basePath={basePath}
                status={statusById.get(req.status_id)}
                category={categoryById.get(req.category_id) ?? `Category #${req.category_id}`}
                author={userLabel(req.author_id)}
                verificationMethods={verificationMethods}
                requirementKeyById={reqKeyById}
                requirementTitleById={reqTitleById}
                canEdit={canEdit}
              />
            </li>
          ))}
          {filtered.length === 0 ? (
            <li className="rounded-xl border border-stitch-border bg-stitch-surface p-8 text-center text-sm text-stitch-muted">
              No requirements match filters.
            </li>
          ) : null}
        </ul>
      ) : (
        <div className="bg-stitch-surface overflow-x-auto rounded-xl border border-stitch-border shadow-stitch">
          <table className="w-full text-left border-collapse min-w-[960px]">
            <thead>
              <tr className="border-b border-stitch-border bg-stitch-elevated">
                {colVisible('key') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider whitespace-nowrap sticky left-0 z-10 bg-stitch-elevated border-r border-stitch-border/60">
                  Key
                </th>
                )}
                {colVisible('title') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[140px]">
                  Title
                </th>
                )}
                {colVisible('category') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[120px]">
                  Category
                </th>
                )}
                {colVisible('parents') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[120px]">
                  Parents
                </th>
                )}
                {colVisible('status') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[110px]">
                  Status
                </th>
                )}
                {colVisible('approval') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider">
                  Approval
                </th>
                )}
                {colVisible('verification') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[140px]">
                  Verification
                </th>
                )}
                {colVisible('modified') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider whitespace-nowrap">
                  Modified
                </th>
                )}
                {colVisible('author') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider min-w-[120px]">
                  Author
                </th>
                )}
                {colVisible('actions') && (
                <th className="px-2 py-3 text-[10px] font-bold text-stitch-muted uppercase tracking-wider sticky right-0 bg-stitch-elevated min-w-[88px]">
                  Actions
                </th>
                )}
              </tr>
            </thead>
            <tbody className="divide-y divide-stitch-border">
              {pageRows.map((req) => {
                const entry = pending.get(req.id);
                const values = { ...req, ...entry?.changes };
                const methodIds = values.verification_method_ids ?? [];
                const parentIds = parentRequirementIdsForDisplay(req);
                const reference = req.reference_code || `REQ-${req.id}`;
                const approval = req.approval_state.toLowerCase();
                const editable = editing && canEdit && approval === 'draft' && req.current_version_id != null;
                const protectedRow = approval === 'reviewed' || approval === 'approved';
                return (
                  <tr key={req.id} className={entry ? 'bg-stitch-accent/5' : 'hover:bg-white/3 transition-colors'}>
                    {colVisible('key') && (
                      <td className="px-2 py-2 align-top sticky left-0 z-1 bg-stitch-surface border-r border-stitch-border/60">
                      <span className="text-xs font-mono text-stitch-accent font-semibold whitespace-nowrap">
                        {reference}
                      </span>
                      {entry && pendingLabel}
                    </td>
                    )}
                    {colVisible('title') && (
                      <td className={`px-2 py-2 align-top max-w-[min(280px,26vw)] ${editable ? 'min-w-40' : ''}`}>
                        {editable ? (
                          <input
                            className={cellInput}
                            aria-label={`Title for ${reference}`}
                            value={values.title}
                            disabled={saving}
                            onChange={(event) => changeField(req, 'title', event.target.value)}
                            onBlur={(event) => {
                              if (entry?.changes.title !== undefined) changeField(req, 'title', event.target.value.trim());
                            }}
                          />
                        ) : (
                          <span className="text-xs text-stitch-fg/90 px-1.5 py-1 block line-clamp-3">{values.title || '—'}</span>
                        )}
                        {entry?.changes.title !== undefined && pendingLabel}
                        {editing && protectedRow && (
                          <span className="block text-[10px] text-stitch-muted px-1.5">{approvalLabel(approval)} · Edit in detail</span>
                        )}
                      </td>
                    )}
                    {colVisible('category') && (
                      <td className="px-2 py-2 align-top">
                        {editable ? (
                          <select
                            className={cellInput}
                            aria-label={`Category for ${reference}`}
                            value={values.category_id}
                            disabled={saving}
                            onChange={(event) => changeField(req, 'category_id', Number(event.target.value))}
                          >
                            {categories.map((category) => <option key={category.id} value={category.id}>{category.title}</option>)}
                            {!categoryById.has(values.category_id) && (
                              <option value={values.category_id}>{valueLabel('category_id', values.category_id)}</option>
                            )}
                          </select>
                        ) : (
                          <span className="text-xs text-stitch-fg/90 px-1.5 py-1 block line-clamp-2">
                            {valueLabel('category_id', values.category_id)}
                          </span>
                        )}
                        {entry?.changes.category_id !== undefined && pendingLabel}
                      </td>
                    )}
                    {colVisible('parents') && (
                      <td className="px-2 py-2 align-top text-xs">
                      {parentIds.length === 0 ? (
                        <span className="text-stitch-muted">—</span>
                      ) : (
                        <ul className="space-y-1 list-none m-0 p-0 max-w-[200px]">
                          {parentIds.map((parentId) => (
                            <li key={parentId}>
                              <Link
                                to={`${basePath}/requirements/${parentId}`}
                                className="text-stitch-accent hover:underline line-clamp-2 block font-mono text-xs"
                                title={reqTitleById.get(parentId) ?? undefined}
                              >
                                {reqKeyById.get(parentId) ?? `REQ #${parentId}`}
                              </Link>
                            </li>
                          ))}
                        </ul>
                      )}
                    </td>
                    )}
                    {colVisible('status') && (
                      <td className="px-2 py-2 align-top">
                        {editable && canEditStatus ? (
                          <select
                            className={cellInput}
                            aria-label={`Status for ${reference}`}
                            value={values.status_id}
                            disabled={saving}
                            onChange={(event) => changeField(req, 'status_id', Number(event.target.value))}
                          >
                            {statusOptions.map((status) => <option key={status.id} value={status.id}>{status.title}</option>)}
                            {!statusOptions.some((status) => status.id === values.status_id) && (
                              <option value={values.status_id}>{valueLabel('status_id', values.status_id)}</option>
                            )}
                          </select>
                        ) : (
                          <StatusBadge
                            title={valueLabel('status_id', values.status_id)}
                            tagColor={statusById.get(values.status_id)?.tag_color}
                          />
                        )}
                        {entry?.changes.status_id !== undefined && pendingLabel}
                      </td>
                    )}
                    {colVisible('approval') && (
                      <td className="px-2 py-2 align-top">
                      <span className="text-[10px] font-bold uppercase text-stitch-muted border border-stitch-border rounded-sm px-1.5 py-1 inline-block max-w-[120px] truncate">
                        {approvalLabel(req.approval_state)}
                      </span>
                    </td>
                    )}
                    {colVisible('verification') && (
                      <td className="px-2 py-2 align-top min-w-[140px] max-w-[min(320px,28vw)]">
                        {editable ? (
                          <details className="rounded-md border border-stitch-accent/50 px-2 py-1.5 text-xs">
                            <summary className="cursor-pointer rounded-sm focus-visible:ring-2 focus-visible:ring-stitch-accent" aria-label={`Verification methods for ${reference}`}>
                              {verificationMethodsText(methodIds, verificationMethods)}
                            </summary>
                            <fieldset className="mt-2 space-y-1" disabled={saving}>
                              <legend className="sr-only">Verification methods for {reference}</legend>
                              {verificationMethods.map((method) => (
                                <label key={method.id} className="flex items-start gap-2">
                                  <input type="checkbox" checked={methodIds.includes(method.id)} onChange={(event) =>
                                    changeField(req, 'verification_method_ids', event.target.checked
                                      ? [...methodIds, method.id]
                                      : methodIds.filter((id) => id !== method.id))
                                  } />
                                  {method.title}
                                </label>
                              ))}
                            </fieldset>
                          </details>
                        ) : (
                          <span className="text-xs text-stitch-fg/90 leading-snug block px-1.5 py-1">
                            {verificationMethodsText(methodIds, verificationMethods)}
                          </span>
                        )}
                        {entry?.changes.verification_method_ids !== undefined && pendingLabel}
                      </td>
                    )}
                    {colVisible('modified') && (
                      <td className="px-2 py-2 align-top text-[11px] text-stitch-muted font-mono whitespace-nowrap">
                      {formatModified(req.update_date)}
                    </td>
                    )}
                    {colVisible('author') && (
                      <td className="px-2 py-2 align-top">
                        <span className="text-xs text-stitch-fg/90 px-1.5 py-1 block line-clamp-2">{userLabel(req.author_id)}</span>
                      </td>
                    )}
                    {colVisible('actions') && (
                      <td className="px-2 py-2 align-top sticky right-0 z-1 bg-stitch-surface border-l border-stitch-border/60">
                      <div className="flex items-center gap-1">
                        <Link
                          to={`${basePath}/requirements/${req.id}`}
                          className="p-1.5 text-stitch-muted hover:text-stitch-accent"
                          title="View"
                          aria-label="View"
                        >
                          <span className="material-symbols-outlined text-lg">visibility</span>
                        </Link>
                        {canEdit && (
                          <Link
                            to={`${basePath}/requirements/${req.id}/edit`}
                            onClick={(event) => {
                              if (approval === 'reviewed' && event.button === 0 &&
                                  !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey &&
                                  !window.confirm('Editing will create a new Draft version. The Reviewed version remains in history. Continue?')) {
                                event.preventDefault();
                                return;
                              }
                              preventEditNavigationIfUnconfirmed(event, req.approval_state, req.id);
                            }}
                            className="p-1.5 text-stitch-muted hover:text-stitch-accent"
                            title={protectedRow ? `Edit in detail · ${approvalLabel(approval)} stays in history` : 'Edit'}
                            aria-label={`Edit ${reference} in detail`}
                          >
                            <span className="material-symbols-outlined text-lg">edit</span>
                          </Link>
                        )}
                        {canEdit ? (
                          <Link
                            to={`${basePath}/requirements/new?from=${req.id}`}
                            className="p-1.5 text-stitch-muted hover:text-stitch-accent"
                            title="Duplicate"
                          >
                            <span className="material-symbols-outlined text-lg">content_copy</span>
                          </Link>
                        ) : null}
                      </div>
                    </td>
                    )}
                  </tr>
                );
              })}
            </tbody>
          </table>
          {filtered.length === 0 && (
            <p className="p-6 text-center text-stitch-muted text-sm">No requirements match filters.</p>
          )}
        </div>
      )}

      {filtered.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-2 text-xs text-stitch-muted">
            <span>Show rows:</span>
            <select
              aria-label="Requirements per page"
              value={pageSize}
              onChange={(e) => {
                const next = new URLSearchParams(searchParams);
                next.set('page_size', e.target.value);
                next.delete('page');
                setSearchParams(next, { replace: true });
              }}
              className="bg-stitch-elevated border border-stitch-border rounded-sm text-xs py-1 px-2 text-stitch-fg focus:ring-1 focus:ring-stitch-accent outline-hidden"
            >
              <option value={25}>25</option>
              <option value={50}>50</option>
              <option value={100}>100</option>
            </select>
          </div>
          <div className="flex flex-wrap items-center gap-4">
            <p className="text-xs text-stitch-muted font-medium">
              Showing{' '}
              <span className="text-stitch-fg font-bold">
                {filtered.length === 0 ? 0 : sliceStart + 1}-{Math.min(sliceStart + pageSize, filtered.length)}
              </span>{' '}
              of <span className="text-stitch-fg font-bold">{filtered.length}</span>
            </p>
            <Pagination
              page={safePage}
              pageCount={pageCount}
              onPageChange={setPage}
            />
          </div>
        </div>
      )}
    </div>
  );
}
