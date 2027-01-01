import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { Link, useOutletContext, useParams, useSearchParams } from 'react-router-dom';
import DiscussionComment from '@/components/DiscussionComment';
import RequirementCommentComposer, {
  commentsLockedForApproval,
} from '@/components/RequirementCommentComposer';
import { useDashboard } from '@/context/DashboardContext';
import { useProjectArchived } from '@/hooks/useProjectArchived';
import UsedInUseCasesCard from '@/components/useCases/UsedInUseCasesCard';
import { useRecentDetail } from '@/hooks/useRecentDetail';
import {
  getMyPermissions,
  getRequirementByProject,
  getRequirementTransitions,
  getRequirementVersionByProject,
  listApplicability,
  listCategories,
  listRequirementActivityByProject,
  listRequirementComments,
  listRequirementStatuses,
  listRequirementUseCases,
  setRequirementVersionApproval,
  listRequirementVersionLinks,
  listRequirementVersionsByProject,
  listRequirements,
  listProjectMembers,
  listUsersOptional,
  listVerificationMethodsByProject,
  listVerificationStatuses,
  listVerifications,
} from '@/api/client';
import AttachmentsPanel from '@/components/AttachmentsPanel';
import RequirementCloseOutPanel from '@/components/RequirementCloseOutPanel';
import RequirementVersionDiffDialog from '@/components/RequirementVersionDiffDialog';
import { StatusBadge } from '@/components/StatusBadge';
import DetailTabs, {
  detailPanelId,
  detailTabId,
  type DetailTab,
} from '@/components/requirementDetail/DetailTabs';
import { formatUserLabel } from '@/utils/userLabel';
import { preventEditNavigationIfUnconfirmed } from '@/utils/confirmEditApprovedRequirement';
import type {
  Applicability,
  Category,
  EffectivePermissions,
  EntityActivityItem,
  Requirement,
  RequirementCommentItem,
  RequirementDetailPayload,
  RequirementStatus,
  RequirementTransitions,
  RequirementVersion,
  RequirementVersionLink,
  ProjectMember,
  User,
  Verification,
  VerificationMethod,
  VerificationStatus,
} from '@/api/types';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import StatementText from '@/components/StatementText';
import RequirementMoveMenu from '@/components/workflow/RequirementMoveMenu';

function approvalLabel(state: string): string {
  return state.replace(/_/g, ' ').toUpperCase();
}

type DetailTabId = 'discussion' | 'traceability' | 'verification' | 'attachments' | 'history';

const APPROVAL_TONES: Record<string, string> = {
  draft: 'border-stitch-border text-stitch-muted',
  reviewed: 'border-amber-500/40 bg-amber-500/10 text-amber-800 dark:text-amber-200',
  approved: 'border-emerald-500/40 bg-emerald-500/10 text-emerald-800 dark:text-emerald-200',
};

const SECONDARY_ACTION =
  'inline-flex items-center gap-1.5 rounded-md border border-stitch-border px-3 py-1.5 text-[11px] font-bold uppercase tracking-wider text-stitch-muted transition-colors hover:border-stitch-accent/40 hover:text-stitch-accent disabled:cursor-not-allowed disabled:opacity-40';

const SECTION_HEADING =
  'mb-2 text-[11px] font-bold uppercase tracking-widest text-stitch-muted font-headline';

const TRACE_ROW = 'flex items-center gap-3 border-b border-stitch-border py-2 text-sm';

const TRACE_KIND = 'shrink-0 text-[10px] font-bold uppercase tracking-wide text-stitch-muted';

function formatTs(iso: string): string {
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' });
  } catch {
    return iso;
  }
}

function formatActivityChangeValue(
  field: string,
  raw: string,
  statusById: Map<number, RequirementStatus>,
  categoryById: Map<number, string>,
  applicabilityById: Map<number, string>,
): string {
  const t = raw.trim();
  if (t === '—' || t === '') return t || '—';
  if (field === 'Status') {
    const id = Number(t);
    if (Number.isFinite(id)) return statusById.get(id)?.title ?? raw;
  }
  if (field === 'Category') {
    const id = Number(t);
    if (Number.isFinite(id)) return categoryById.get(id) ?? raw;
  }
  if (field === 'Applicability') {
    const id = Number(t);
    if (Number.isFinite(id)) return applicabilityById.get(id) ?? raw;
  }
  return raw;
}

function formatRelativeTime(iso: string): string {
  try {
    const d = new Date(iso);
    const ms = Date.now() - d.getTime();
    if (Number.isNaN(d.getTime()) || ms < 0) return '';
    const minutes = Math.floor(ms / 60000);
    if (minutes < 1) return 'just now';
    if (minutes < 60) return `${minutes}m ago`;
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours}h ago`;
    const days = Math.floor(hours / 24);
    if (days < 7) return `${days}d ago`;
    return d.toLocaleDateString(undefined, { dateStyle: 'short' });
  } catch {
    return '';
  }
}

/** The workflow moves of a requirement; null when they cannot be read. */
async function loadTransitions(pid: number, rid: number): Promise<RequirementTransitions | null> {
  try {
    return (await getRequirementTransitions(pid, rid)) ?? null;
  } catch {
    return null;
  }
}

/** One page per requirement: comments and approvals must act on the requirement shown. */
export default function ViewRequirementPage() {
  const { requirementId } = useParams();
  return <RequirementDetail key={requirementId} />;
}

function RequirementDetail() {
  const { basePath, projectId: pid } = useOutletContext<ProjectOutletContext>();
  const { csrfToken } = useDashboard();
  const archived = useProjectArchived(pid);
  const { requirementId: requirementIdParam, versionId: versionIdParam } = useParams();
  const rid = Number(requirementIdParam);
  const loadUseCaseRefs = useCallback(() => listRequirementUseCases(pid, rid), [pid, rid]);
  const requestedVersionId = versionIdParam != null ? Number(versionIdParam) : NaN;
  const viewingVersionParam = Number.isFinite(requestedVersionId);
  const [searchParams, setSearchParams] = useSearchParams();
  const requestedTab = searchParams.get('tab');
  const selectTab = useCallback(
    (tab: DetailTabId) =>
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (tab === 'discussion') next.delete('tab');
          else next.set('tab', tab);
          return next;
        },
        { replace: true },
      ),
    [setSearchParams],
  );

  const [detail, setDetail] = useState<RequirementDetailPayload | null>(null);
  useRecentDetail(pid, detail ? detail.reference_code || `#${detail.id}` : null);
  const [snapshot, setSnapshot] = useState<RequirementVersion | null>(null);
  const [snapshotParents, setSnapshotParents] = useState<RequirementVersionLink[]>([]);
  const [methods, setMethods] = useState<VerificationMethod[]>([]);
  const [versions, setVersions] = useState<RequirementVersion[]>([]);
  const [comments, setComments] = useState<RequirementCommentItem[]>([]);
  const [statuses, setStatuses] = useState<RequirementStatus[]>([]);
  const [verifStatuses, setVerifStatuses] = useState<VerificationStatus[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [applicability, setApplicability] = useState<Applicability[]>([]);
  const [projectReqs, setProjectReqs] = useState<Requirement[]>([]);
  const [verifications, setVerifications] = useState<Verification[]>([]);
  const [users, setUsers] = useState<User[] | null>(null);
  const [members, setMembers] = useState<ProjectMember[]>([]);
  const [perms, setPerms] = useState<EffectivePermissions | null>(null);
  const [activityLog, setActivityLog] = useState<EntityActivityItem[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [approvalError, setApprovalError] = useState<string | null>(null);
  const [approvalBusy, setApprovalBusy] = useState(false);
  const [workflowMoves, setWorkflowMoves] = useState<RequirementTransitions | null>(null);
  const [diffOpen, setDiffOpen] = useState(false);
  const [diffInitialPair, setDiffInitialPair] = useState<{
    oldVersionId?: number;
    newVersionId?: number;
  } | null>(null);

  const load = useCallback(async () => {
    if (!Number.isFinite(pid) || !Number.isFinite(rid)) return;
    setLoadError(null);
    setApprovalError(null);
    try {
      const [
        d,
        v,
        st,
        vst,
        cat,
        app,
        reqs,
        ver,
        u,
        mem,
        p,
        act,
        methodList,
        snap,
        snapParents,
        cmts,
      ] = await Promise.all([
        getRequirementByProject(pid, rid),
        listRequirementVersionsByProject(pid, rid),
        listRequirementStatuses(),
        listVerificationStatuses(),
        listCategories(),
        listApplicability(),
        listRequirements(pid),
        listVerifications(),
        listUsersOptional(),
        listProjectMembers(pid),
        getMyPermissions(pid).catch(() => null),
        listRequirementActivityByProject(pid, rid).catch(() => [] as EntityActivityItem[]),
        listVerificationMethodsByProject(pid).catch(() => [] as VerificationMethod[]),
        viewingVersionParam
          ? getRequirementVersionByProject(pid, rid, requestedVersionId)
          : Promise.resolve(null),
        viewingVersionParam
          ? listRequirementVersionLinks(pid, { source_version_id: requestedVersionId })
          : Promise.resolve([] as RequirementVersionLink[]),
        listRequirementComments(rid, viewingVersionParam ? requestedVersionId : undefined),
      ]);
      const moves = await loadTransitions(pid, rid);
      if (d.project_id !== pid) {
        setLoadError('This requirement belongs to another project.');
        return;
      }
      setDetail(d);
      setSnapshot(snap);
      setSnapshotParents(snapParents);
      setVersions(v);
      setStatuses(st);
      setVerifStatuses(vst);
      setCategories(cat.filter((c) => c.project_id === pid));
      setApplicability(app.filter((a) => a.project_id === pid));
      setProjectReqs(reqs);
      setVerifications(ver.filter((x) => x.project_id === pid));
      setUsers(u);
      setMembers(mem);
      setComments(cmts);
      setPerms(p);
      setActivityLog(act);
      setMethods(methodList);
      setWorkflowMoves(moves);
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : 'Failed to load requirement');
    }
  }, [pid, rid, requestedVersionId, viewingVersionParam]);

  useEffect(() => {
    void load();
  }, [load]);

  const userLabel = useCallback(
    (id: number) => formatUserLabel(id, { users, members }),
    [users, members],
  );

  const statusById = useMemo(() => {
    const m = new Map<number, RequirementStatus>();
    for (const s of statuses) m.set(s.id, s);
    return m;
  }, [statuses]);

  const categoryById = useMemo(() => {
    const m = new Map<number, string>();
    for (const c of categories) m.set(c.id, c.title);
    return m;
  }, [categories]);

  const applicabilityById = useMemo(() => {
    const m = new Map<number, string>();
    for (const a of applicability) m.set(a.id, a.title);
    return m;
  }, [applicability]);

  const verById = useMemo(() => {
    const m = new Map<number, Verification>();
    for (const v of verifications) m.set(v.id, v);
    return m;
  }, [verifications]);

  const verifStatusById = useMemo(() => {
    const m = new Map<number, VerificationStatus>();
    for (const s of verifStatuses) m.set(s.id, s);
    return m;
  }, [verifStatuses]);

  const reqTitleById = useMemo(() => {
    const m = new Map<number, string>();
    for (const r of projectReqs) m.set(r.id, r.title);
    return m;
  }, [projectReqs]);

  const reqById = useMemo(() => {
    const m = new Map<number, Requirement>();
    for (const r of projectReqs) m.set(r.id, r);
    return m;
  }, [projectReqs]);

  const versionIdToReqId = useMemo(() => {
    const m = new Map<number, number>();
    for (const r of projectReqs) {
      if (r.current_version_id != null) {
        m.set(r.current_version_id, r.id);
      }
    }
    return m;
  }, [projectReqs]);

  const resolveParentReq = useCallback(
    (link: RequirementVersionLink) => {
      const prid = versionIdToReqId.get(link.target_version_id);
      if (prid == null) return null;
      return reqById.get(prid) ?? null;
    },
    [versionIdToReqId, reqById],
  );

  const versionsNewestFirst = useMemo(
    () =>
      [...versions].sort(
        (a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime(),
      ),
    [versions],
  );
  const latestVersionLabel = versions.length > 0 ? `v${versions.length}` : '—';
  const lastApprovedVersion = useMemo(
    () =>
      versionsNewestFirst.find(
        (version) =>
          version.approval_state.toLowerCase() === 'approved' &&
          version.id !== detail?.current_version_id,
      ) ?? null,
    [detail?.current_version_id, versionsNewestFirst],
  );

  const versionLabelById = useMemo(() => {
    const m = new Map<number, string>();
    versionsNewestFirst.forEach((ver, i) => m.set(ver.id, `v${versionsNewestFirst.length - i}`));
    return m;
  }, [versionsNewestFirst]);

  const changelogEntries = useMemo(() => {
    return versionsNewestFirst.map((ver, i) => {
      const older = versionsNewestFirst[i + 1];
      const revNum = versionsNewestFirst.length - i;
      const changes: string[] = [];
      if (older) {
        if (older.title !== ver.title) changes.push('Title');
        if (older.description !== ver.description) changes.push('Statement');
        if (older.status_id !== ver.status_id) changes.push('Status');
        if (older.approval_state !== ver.approval_state) changes.push('Approval');
        if (older.author_id !== ver.author_id) changes.push('Author');
        if (older.reviewer_id !== ver.reviewer_id) changes.push('Reviewer');
        if (older.category_id !== ver.category_id) changes.push('Category');
        if (older.applicability_id !== ver.applicability_id) changes.push('Applicability');
        if ((older.justification ?? '') !== (ver.justification ?? '')) changes.push('Rationale');
        if ((older.deadline_date ?? '') !== (ver.deadline_date ?? '')) changes.push('Deadline');
      }
      return { ver, revNum, older, changes, isLatest: i === 0 };
    });
  }, [versionsNewestFirst]);

  const isHistorical =
    viewingVersionParam &&
    snapshot != null &&
    detail != null &&
    snapshot.id !== detail.current_version_id;

  const snapshotRevNum = useMemo(() => {
    if (!snapshot) return null;
    const i = versionsNewestFirst.findIndex((v) => v.id === snapshot.id);
    if (i < 0) return null;
    return versionsNewestFirst.length - i;
  }, [snapshot, versionsNewestFirst]);

  const methodById = useMemo(() => {
    const m = new Map<number, string>();
    for (const x of methods) m.set(x.id, x.title);
    return m;
  }, [methods]);

  const view = useMemo(() => {
    if (!detail) return null;
    if (isHistorical && snapshot) {
      return {
        title: snapshot.title,
        description: snapshot.description,
        justification: snapshot.justification,
        status_id: snapshot.status_id,
        author_id: snapshot.author_id,
        reviewer_id: snapshot.reviewer_id,
        category_id: snapshot.category_id,
        applicability_id: snapshot.applicability_id,
        approval_state: snapshot.approval_state,
        approved_by: snapshot.approved_by,
        approved_at: snapshot.approved_at,
        custom_fields: snapshot.custom_fields,
        verification_method_ids: snapshot.verification_method_ids ?? [],
        update_date: snapshot.created_at,
        parent_links: snapshotParents,
        versionLabel: snapshotRevNum != null ? `v${snapshotRevNum}` : `version #${snapshot.id}`,
      };
    }
    return {
      title: detail.title,
      description: detail.description,
      justification: detail.justification,
      status_id: detail.status_id,
      author_id: detail.author_id,
      reviewer_id: detail.reviewer_id,
      category_id: detail.category_id,
      applicability_id: detail.applicability_id,
      approval_state: detail.approval_state,
      approved_by: detail.approved_by,
      approved_at: detail.approved_at,
      custom_fields: detail.custom_fields,
      verification_method_ids: detail.verification_method_ids ?? [],
      update_date: detail.update_date,
      parent_links: detail.trace_summary.parent_links,
      versionLabel: latestVersionLabel,
    };
  }, [
    detail,
    isHistorical,
    snapshot,
    snapshotParents,
    snapshotRevNum,
    latestVersionLabel,
  ]);

  const canMutate = Boolean(perms?.edit_requirements) && !isHistorical;
  const currentApproval = (view?.approval_state ?? '').toLowerCase();
  /** The project's workflow replaces the legacy Review / Approve buttons with its moves. */
  const workflowEnabled = Boolean(workflowMoves?.workflow_enabled) && !isHistorical;
  const canChangeApproval =
    !isHistorical && Boolean(perms?.is_project_reviewer) && detail?.current_version_id != null;

  async function setApproval(state: 'reviewed' | 'approved') {
    const versionId = detail?.current_version_id;
    const token = csrfToken ?? '';
    if (versionId == null || !token) {
      setApprovalError('Missing CSRF token; refresh the page.');
      return;
    }
    const ok = window.confirm(
      state === 'reviewed'
        ? 'Mark this requirement version as reviewed?'
        : 'Approve this requirement version? Comments on approved versions may be locked.',
    );
    if (!ok) return;
    setApprovalBusy(true);
    setApprovalError(null);
    try {
      await setRequirementVersionApproval(pid, rid, versionId, state, token);
      await load();
    } catch (e) {
      setApprovalError(e instanceof Error ? e.message : 'Failed to update approval');
    } finally {
      setApprovalBusy(false);
    }
  }

  const openVersionDiff = (pair?: { oldVersionId: number; newVersionId: number }) => {
    setDiffInitialPair(pair ?? null);
    setDiffOpen(true);
  };

  if (loadError) {
    return (
      <div className="rounded-xl border border-red-500/40 bg-red-500/10 p-4 text-sm text-red-800 dark:text-red-100">
        {loadError}
        <div className="mt-3">
          <Link to={`${basePath}/requirements`} className="font-semibold text-stitch-accent underline">
            Back to requirements
          </Link>
        </div>
      </div>
    );
  }

  if (!detail || !view) {
    return (
      <div className="text-stitch-muted text-sm py-12 text-center bg-stitch-canvas rounded-lg">
        Loading requirement…
      </div>
    );
  }

  const st = statusById.get(view.status_id);
  const ts = detail.trace_summary;
  const parentLinks = view.parent_links;
  const referenceCode = detail.reference_code || `REQ-${detail.id}`;
  const approvalTone = APPROVAL_TONES[currentApproval] ?? APPROVAL_TONES.draft;

  const tabs: DetailTab<DetailTabId>[] = [
    { id: 'discussion', label: 'Discussion', icon: 'forum', count: comments.length },
    {
      id: 'traceability',
      label: 'Traceability',
      icon: 'account_tree',
      count: parentLinks.length + (isHistorical ? 0 : ts.child_ids.length),
    },
    ...(isHistorical
      ? []
      : ([
          { id: 'verification', label: 'Verification', icon: 'verified', count: ts.linked_test_ids.length },
          { id: 'attachments', label: 'Attachments', icon: 'attach_file' },
        ] as const)),
    { id: 'history', label: 'History', icon: 'history', count: versions.length },
  ];
  const activeTab: DetailTabId = tabs.some((tab) => tab.id === requestedTab)
    ? (requestedTab as DetailTabId)
    : 'discussion';

  return (
    <div className="max-w-7xl mx-auto pb-12">
      <header className="border-b border-stitch-border pb-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0 flex-1">
            <Link
              to={`${basePath}/requirements`}
              className="inline-flex items-center gap-1 text-[11px] font-semibold uppercase tracking-widest text-stitch-muted transition-colors hover:text-stitch-accent"
            >
              <span className="material-symbols-outlined text-sm" aria-hidden>
                chevron_left
              </span>
              Requirements
            </Link>
            <h1 className="mt-1.5 text-2xl font-bold font-headline text-stitch-fg md:text-[1.7rem] md:leading-tight">
              {view.title.trim() || '—'}
            </h1>
            <div className="mt-3 flex flex-wrap items-center gap-2 text-xs">
              <span className="font-mono font-bold text-stitch-muted">{referenceCode}</span>
              <span
                className="rounded-md border border-stitch-border px-1.5 py-0.5 font-mono text-stitch-fg"
                title={isHistorical ? 'Historical snapshot' : 'Current version'}
              >
                {view.versionLabel}
              </span>
              {st ? <StatusBadge title={st.title} tagColor={st.tag_color} /> : null}
              <span
                className={`rounded-full border px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide ${approvalTone}`}
              >
                {approvalLabel(view.approval_state)}
              </span>
              {view.approved_at ? (
                <span className="text-stitch-muted">
                  Approved {formatTs(view.approved_at)}
                  {view.approved_by != null ? ` · ${userLabel(view.approved_by)}` : ''}
                </span>
              ) : null}
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={versions.length < 2}
              onClick={() => openVersionDiff()}
              className={SECONDARY_ACTION}
            >
              <span className="material-symbols-outlined text-sm">difference</span>
              Compare versions
            </button>
            {canMutate ? (
              <>
                <Link to={`${basePath}/requirements/new?from=${rid}`} className={SECONDARY_ACTION}>
                  <span className="material-symbols-outlined text-sm">content_copy</span>
                  Duplicate
                </Link>
                <Link
                  to={`${basePath}/requirements/${rid}/edit`}
                  onClick={(event) =>
                    preventEditNavigationIfUnconfirmed(event, detail.approval_state, rid)
                  }
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md bg-linear-to-br from-primary to-primary-container text-white text-[11px] font-bold uppercase tracking-wider shadow-lg hover:opacity-95 transition-opacity"
                >
                  <span className="material-symbols-outlined text-sm">edit</span>
                  Edit
                </Link>
              </>
            ) : null}
          </div>
        </div>

        {(workflowEnabled
          ? canMutate && workflowMoves
          : canChangeApproval && (currentApproval === 'draft' || currentApproval === 'reviewed')) ||
        (!isHistorical && lastApprovedVersion && detail.current_version_id != null) ? (
          <div className="mt-3 flex flex-wrap items-center gap-2">
            {workflowEnabled && canMutate && workflowMoves ? (
              <RequirementMoveMenu
                projectId={pid}
                requirementId={rid}
                transitions={workflowMoves}
                csrfToken={csrfToken ?? ''}
                onMoved={load}
              />
            ) : null}
            {!workflowEnabled && canChangeApproval && currentApproval === 'draft' ? (
              <button
                type="button"
                disabled={approvalBusy || !(csrfToken ?? '').length}
                onClick={() => void setApproval('reviewed')}
                className={SECONDARY_ACTION}
              >
                <span className="material-symbols-outlined text-sm">rate_review</span>
                {approvalBusy ? 'Updating…' : 'Mark as Reviewed'}
              </button>
            ) : null}
            {!workflowEnabled && canChangeApproval && currentApproval === 'reviewed' ? (
              <button
                type="button"
                disabled={approvalBusy || !(csrfToken ?? '').length}
                onClick={() => void setApproval('approved')}
                className={SECONDARY_ACTION}
              >
                <span className="material-symbols-outlined text-sm">task_alt</span>
                {approvalBusy ? 'Updating…' : 'Approve Requirement'}
              </button>
            ) : null}
            {!isHistorical && lastApprovedVersion && detail.current_version_id != null ? (
              <button
                type="button"
                onClick={() =>
                  openVersionDiff({
                    oldVersionId: lastApprovedVersion.id,
                    newVersionId: detail.current_version_id!,
                  })
                }
                className="text-[11px] font-bold uppercase tracking-wider text-stitch-accent hover:underline"
              >
                Compare with last approved
              </button>
            ) : null}
          </div>
        ) : null}
        {approvalError ? (
          <p role="alert" className="mt-3 text-sm text-stitch-danger">
            {approvalError}
          </p>
        ) : null}
      </header>

      {isHistorical ? (
        <div
          role="status"
          className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-sm text-stitch-fg"
        >
          <p>
            Viewing historical snapshot <span className="font-mono font-bold">{view.versionLabel}</span>
            {' · '}not the current version.
          </p>
          <Link
            to={`${basePath}/requirements/${rid}`}
            className="text-[10px] font-bold uppercase tracking-wider text-stitch-accent hover:underline"
          >
            View current
          </Link>
        </div>
      ) : null}

      <div className="mt-6 grid grid-cols-1 gap-x-10 gap-y-8 lg:grid-cols-[minmax(0,1fr)_18rem] lg:grid-rows-[auto_1fr]">
        <div className="min-w-0 space-y-6 lg:col-start-1 lg:row-start-1">
          <section aria-labelledby="requirement-statement-heading">
            <h2 id="requirement-statement-heading" className={SECTION_HEADING}>
              Statement
            </h2>
            <StatementText
              source={view.description}
              className="text-[15px] leading-relaxed text-stitch-fg"
            />
          </section>
          <section aria-labelledby="requirement-rationale-heading">
            <h2 id="requirement-rationale-heading" className={SECTION_HEADING}>
              Rationale
            </h2>
            <div className="text-[15px] leading-relaxed text-stitch-fg-secondary whitespace-pre-wrap">
              {view.justification?.trim() ? view.justification : '—'}
            </div>
          </section>
        </div>

        <aside
          aria-label="Requirement details"
          className="divide-y divide-stitch-border border-y border-stitch-border text-sm lg:col-start-2 lg:row-span-2 lg:row-start-1 lg:self-start lg:border-y-0 lg:border-l lg:pl-6"
        >
          <MetaGroup>
            <MetaRow label="Author">{userLabel(view.author_id)}</MetaRow>
            <MetaRow label="Reviewer">{userLabel(view.reviewer_id)}</MetaRow>
          </MetaGroup>
          <MetaGroup>
            <MetaRow label="Category">
              {categoryById.get(view.category_id) ?? `Category #${view.category_id}`}
            </MetaRow>
            <MetaRow label="Applicability">
              {applicabilityById.get(view.applicability_id) ?? `Applicability #${view.applicability_id}`}
            </MetaRow>
            <MetaRow label="Verification">
              {view.verification_method_ids.length === 0
                ? '—'
                : view.verification_method_ids
                    .map((id) => methodById.get(id) ?? `Method #${id}`)
                    .join(', ')}
            </MetaRow>
          </MetaGroup>
          {view.custom_fields && view.custom_fields.length > 0 ? (
            <MetaGroup title="Custom fields">
              {view.custom_fields.map((f) => (
                <MetaRow key={f.field_id} label={f.label}>
                  {f.value?.trim() || '—'}
                </MetaRow>
              ))}
            </MetaGroup>
          ) : null}
          <MetaGroup>
            <MetaRow label="Created" mono>
              {formatTs(detail.creation_date)}
            </MetaRow>
            <MetaRow label={isHistorical ? 'Saved' : 'Modified'} mono>
              {formatTs(view.update_date)}
            </MetaRow>
          </MetaGroup>
        </aside>

        <div className="min-w-0 lg:col-start-1 lg:row-start-2">
          <DetailTabs
            tabs={tabs}
            active={activeTab}
            onChange={selectTab}
            label="Requirement context"
            idPrefix="requirement-detail"
          />
          <div
            role="tabpanel"
            id={detailPanelId('requirement-detail', activeTab)}
            aria-labelledby={detailTabId('requirement-detail', activeTab)}
            className="pt-4"
          >
            {activeTab === 'discussion' ? (
              <>
                {comments.length === 0 ? (
                  <p className="py-2 text-xs text-stitch-muted">No comments yet.</p>
                ) : (
                  <ul className="divide-y divide-stitch-border">
                    {[...comments]
                      .sort((a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime())
                      .map((c) => (
                        <li key={c.id} className="flex gap-3 py-3 first:pt-0">
                          <div className="h-8 w-8 rounded-full bg-stitch-accent flex items-center justify-center text-[11px] text-stitch-on-accent font-bold shrink-0">
                            {c.author_name
                              ? c.author_name
                                  .split(/\s+/)
                                  .map((p) => p[0])
                                  .join('')
                                  .slice(0, 2)
                                  .toUpperCase()
                              : '?'}
                          </div>
                          <div className="min-w-0 flex-1">
                            <div className="flex flex-wrap items-center gap-2 mb-0.5">
                              <span className="text-sm font-bold text-stitch-fg">{c.author_name}</span>
                              <span className="text-[11px] text-stitch-muted">
                                {formatRelativeTime(c.created_at) || formatTs(c.created_at)}
                              </span>
                              {c.requirement_version_id != null ? (
                                <span className="text-[11px] font-mono text-stitch-muted">
                                  · on {versionLabelById.get(c.requirement_version_id) ?? `version #${c.requirement_version_id}`}
                                </span>
                              ) : null}
                            </div>
                            <DiscussionComment
                              comment={c} members={members} csrfToken={csrfToken ?? null}
                              discussion={{ projectId: pid, parentId: rid, resource: 'requirements' }}
                              formatTimestamp={formatTs} bodyClassName="text-sm text-stitch-fg/90 leading-relaxed whitespace-pre-wrap"
                              onChanged={(id, update) => setComments((all) => update
                                ? all.map((comment) => comment.id === id ? { ...comment, ...update } : comment)
                                : all.filter((comment) => comment.id !== id))}
                            />
                          </div>
                        </li>
                      ))}
                  </ul>
                )}
                {isHistorical || archived ? null : (
                  <div className="mt-4 rounded-lg border border-stitch-border bg-stitch-surface px-4 py-3">
                    <RequirementCommentComposer
                      requirementId={rid}
                      versionId={detail.current_version_id}
                      csrfToken={csrfToken}
                      locked={commentsLockedForApproval(view.approval_state)}
                      members={members}
                      onPosted={(comment) => setComments((prev) => [comment, ...prev])}
                    />
                  </div>
                )}
              </>
            ) : null}

            {activeTab === 'traceability' ? (
              <div className="space-y-6">
                <TraceGroup title="Upstream (parents)">
                  {parentLinks.length === 0 ? (
                    <EmptyRow />
                  ) : (
                    parentLinks.map((l) => {
                      const parentReq = resolveParentReq(l);
                      return (
                        <li key={l.id} className={TRACE_ROW}>
                          {parentReq ? (
                            <>
                              <Link
                                to={`${basePath}/requirements/${parentReq.id}`}
                                className="font-mono text-xs font-bold text-stitch-accent hover:underline shrink-0"
                              >
                                {(parentReq.reference_code ?? '').trim() || `#${parentReq.id}`}
                              </Link>
                              <span className="min-w-0 flex-1 truncate text-stitch-fg-secondary">
                                {parentReq.title?.trim() || '—'}
                              </span>
                            </>
                          ) : (
                            <span className="min-w-0 flex-1 font-mono text-xs text-stitch-muted">
                              Version #{l.target_version_id}
                            </span>
                          )}
                          <span className={TRACE_KIND}>{l.link_type}</span>
                        </li>
                      );
                    })
                  )}
                </TraceGroup>

                {isHistorical ? (
                  <p className="text-xs text-stitch-muted">
                    Child requirements, use cases and linked tests are not frozen on this snapshot. Open the current
                    version to see live traceability.
                  </p>
                ) : (
                  <>
                    {ts.child_ids.length > 0 ? (
                      <TraceGroup title="Child requirements">
                        {ts.child_ids.map((cid) => {
                          const child = reqById.get(cid);
                          return (
                            <li key={cid} className={TRACE_ROW}>
                              <Link
                                to={`${basePath}/requirements/${cid}`}
                                className="font-mono text-xs font-bold text-stitch-accent hover:underline shrink-0"
                              >
                                {(child?.reference_code ?? '').trim() || `#${cid}`}
                              </Link>
                              <span className="min-w-0 flex-1 truncate text-stitch-fg-secondary">
                                {reqTitleById.get(cid) ?? '—'}
                              </span>
                            </li>
                          );
                        })}
                      </TraceGroup>
                    ) : null}
                    <UsedInUseCasesCard basePath={basePath} load={loadUseCaseRefs} variant="section" />
                  </>
                )}
              </div>
            ) : null}

            {activeTab === 'verification' ? (
              <div className="space-y-6">
                <TraceGroup title="Linked verifications">
                  {ts.linked_test_ids.length === 0 ? (
                    <EmptyRow />
                  ) : (
                    ts.linked_test_ids.map((vid) => {
                      const v = verById.get(vid);
                      const vst = v ? verifStatusById.get(v.status_id) : undefined;
                      return (
                        <li key={vid} className={TRACE_ROW}>
                          <Link
                            to={`${basePath}/verifications/${vid}`}
                            className="font-mono text-xs font-bold text-stitch-accent hover:underline shrink-0"
                          >
                            {v?.reference_code ?? `VER-${vid}`}
                          </Link>
                          <span className="min-w-0 flex-1 truncate text-stitch-fg-secondary">{v?.name ?? '—'}</span>
                          {vst?.title ? <StatusBadge title={vst.title} tagColor={vst.tag_color} /> : null}
                        </li>
                      );
                    })
                  )}
                </TraceGroup>
                {/* Close-out reflects live verification status, so historical snapshots don't show it. */}
                <RequirementCloseOutPanel
                  projectId={pid}
                  requirementId={detail.id}
                  canAssess={Boolean(perms?.is_project_reviewer)}
                  csrfToken={csrfToken ?? ''}
                  variant="plain"
                  className="border-t border-stitch-border pt-5"
                />
              </div>
            ) : null}

            {/* Attachments are not versioned, so historical snapshots don't show them. */}
            {activeTab === 'attachments' ? (
              <AttachmentsPanel
                projectId={pid}
                entityType="requirement"
                entityId={detail.id}
                canEdit={canMutate}
                csrfToken={csrfToken ?? ''}
                variant="plain"
              />
            ) : null}

            {activeTab === 'history' ? (
              <div className="space-y-8">
                <section aria-labelledby="requirement-versions-heading">
                  <h3 id="requirement-versions-heading" className={SECTION_HEADING}>
                    Version snapshots
                  </h3>
                  {versions.length === 0 ? (
                    <p className="text-xs text-stitch-muted">No version snapshots yet.</p>
                  ) : (
                    <ul className="space-y-0 divide-y divide-stitch-border">
                      {changelogEntries.map(({ ver, revNum, changes, isLatest, older }) => {
                        const vstRow = statusById.get(ver.status_id);
                        const isOpenSnapshot = viewingVersionParam && ver.id === requestedVersionId;
                        const snapshotHref = `${basePath}/requirements/${rid}/versions/${ver.id}`;
                        return (
                          <li
                            key={ver.id}
                            className={`py-4 first:pt-0 ${isOpenSnapshot ? 'bg-stitch-elevated/60 -mx-2 px-2 rounded-lg' : ''}`}
                          >
                            <div className="flex flex-wrap items-start justify-between gap-3 mb-2">
                              <div className="flex flex-wrap items-center gap-2">
                                <Link
                                  to={snapshotHref}
                                  className="font-mono text-xs font-bold text-stitch-accent bg-stitch-elevated px-2 py-0.5 rounded-sm border border-stitch-border hover:border-stitch-accent/50"
                                >
                                  v{revNum}
                                </Link>
                                {isLatest ? (
                                  <span className="text-[10px] font-bold uppercase tracking-wider text-emerald-700 dark:text-emerald-400 bg-emerald-500/15 px-2 py-0.5 rounded-sm">
                                    Latest
                                  </span>
                                ) : null}
                                <span className="text-[10px] text-stitch-muted font-mono">{formatTs(ver.created_at)}</span>
                              </div>
                              <div className="flex flex-wrap items-center gap-2">
                                {vstRow ? <StatusBadge title={vstRow.title} tagColor={vstRow.tag_color} /> : null}
                                <span className="text-[10px] font-semibold text-stitch-muted uppercase tracking-wide">
                                  {approvalLabel(ver.approval_state)}
                                </span>
                              </div>
                            </div>
                            <p className="text-sm font-semibold text-stitch-fg mb-1 line-clamp-2">{ver.title.trim() || '—'}</p>
                            <p className="text-[10px] text-stitch-muted mb-2">
                              Author {userLabel(ver.author_id)}
                              {ver.approved_at ? (
                                <>
                                  {' · '}
                                  Approved {formatTs(ver.approved_at)}
                                  {ver.approved_by != null ? ` · ${userLabel(ver.approved_by)}` : ''}
                                </>
                              ) : null}
                            </p>
                            {changes.length > 0 ? (
                              <div className="flex flex-wrap gap-1.5 mt-2">
                                <span className="text-[10px] text-stitch-muted font-bold uppercase tracking-wider mr-1">
                                  Changed vs previous:
                                </span>
                                {changes.map((c) => (
                                  <span
                                    key={c}
                                    className="text-[10px] font-semibold px-2 py-0.5 rounded-md bg-stitch-elevated border border-stitch-border text-stitch-fg"
                                  >
                                    {c}
                                  </span>
                                ))}
                              </div>
                            ) : older == null && versions.length === 1 ? (
                              <p className="text-[10px] text-stitch-muted mt-1">Initial snapshot.</p>
                            ) : older == null ? (
                              <p className="text-[10px] text-stitch-muted mt-1">Earliest snapshot in history.</p>
                            ) : (
                              <p className="text-[10px] text-stitch-muted mt-1">No field changes vs the next newer snapshot.</p>
                            )}
                            {older ? (
                              <button
                                type="button"
                                onClick={() =>
                                  openVersionDiff({
                                    oldVersionId: older.id,
                                    newVersionId: ver.id,
                                  })
                                }
                                className="mt-3 inline-flex items-center gap-1 text-[10px] font-bold uppercase tracking-wider text-stitch-accent hover:underline"
                              >
                                <span className="material-symbols-outlined text-sm">difference</span>
                                Compare with previous
                              </button>
                            ) : null}
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </section>

                <section aria-labelledby="requirement-audit-heading" className="border-t border-stitch-border pt-6">
                  <h3 id="requirement-audit-heading" className={SECTION_HEADING}>
                    Activity (audit)
                  </h3>
                  <p className="text-[11px] text-stitch-muted mb-4">
                    Field-level changes recorded when this requirement is created or updated through the API.
                  </p>
                  {activityLog.length === 0 ? (
                    <p className="text-xs text-stitch-muted">No audit entries yet.</p>
                  ) : (
                    <ul className="space-y-0 divide-y divide-stitch-border">
                      {activityLog.map((entry) => (
                        <li key={entry.log_id} className="py-4 first:pt-0">
                          <div className="flex flex-wrap items-baseline justify-between gap-2 mb-1">
                            <span className="text-sm font-semibold text-stitch-fg">{entry.summary}</span>
                            <span className="text-[10px] font-mono text-stitch-muted">
                              {formatTs(entry.created_at)}
                              {formatRelativeTime(entry.created_at) ? ` · ${formatRelativeTime(entry.created_at)}` : ''}
                            </span>
                          </div>
                          <p className="text-[10px] text-stitch-muted mb-2">
                            <span className="font-semibold text-stitch-fg/90">{entry.username}</span>
                            <span className="mx-1">·</span>
                            <span className="uppercase tracking-wide">{entry.action_type}</span>
                          </p>
                          {entry.description ? (
                            <p className="text-xs text-stitch-fg/80 mb-2 whitespace-pre-wrap">{entry.description}</p>
                          ) : null}
                          {entry.changes.length > 0 ? (
                            <ul className="mt-2 space-y-1.5 text-[11px]">
                              {entry.changes.map((ch, idx) => (
                                <li
                                  key={`${entry.log_id}-${idx}-${ch.field}`}
                                  className="grid grid-cols-1 sm:grid-cols-3 gap-1 sm:gap-2 text-stitch-fg/90"
                                >
                                  <span className="font-bold text-stitch-muted">{ch.field}</span>
                                  <span className="text-stitch-muted line-clamp-3 sm:col-span-2">
                                    <span className="text-red-300/90 line-through decoration-stitch-border">
                                      {formatActivityChangeValue(
                                        ch.field,
                                        ch.old_value,
                                        statusById,
                                        categoryById,
                                        applicabilityById,
                                      )}
                                    </span>
                                    <span className="mx-1 text-stitch-border">→</span>
                                    <span className="text-emerald-200/90">
                                      {formatActivityChangeValue(
                                        ch.field,
                                        ch.new_value,
                                        statusById,
                                        categoryById,
                                        applicabilityById,
                                      )}
                                    </span>
                                  </span>
                                </li>
                              ))}
                            </ul>
                          ) : null}
                        </li>
                      ))}
                    </ul>
                  )}
                </section>
              </div>
            ) : null}
          </div>
        </div>
      </div>

      <RequirementVersionDiffDialog
        open={diffOpen}
        onClose={() => setDiffOpen(false)}
        projectId={pid}
        requirementId={rid}
        versions={versions}
        initialPair={diffInitialPair}
      />
    </div>
  );
}

function MetaGroup({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <div className="py-4 first:pt-4 lg:first:pt-0">
      {title ? <p className={`${SECTION_HEADING} mb-2.5`}>{title}</p> : null}
      <dl className="grid grid-cols-[minmax(0,7rem)_minmax(0,1fr)] gap-x-3 gap-y-2">{children}</dl>
    </div>
  );
}

function MetaRow({ label, mono = false, children }: { label: string; mono?: boolean; children: ReactNode }) {
  return (
    <>
      <dt className="truncate text-stitch-muted" title={label}>
        {label}
      </dt>
      <dd className={`m-0 min-w-0 break-words text-stitch-fg ${mono ? 'font-mono text-xs leading-5' : ''}`}>
        {children}
      </dd>
    </>
  );
}

function TraceGroup({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div>
      <p className={SECTION_HEADING}>{title}</p>
      <ul className="m-0 list-none border-t border-stitch-border p-0">{children}</ul>
    </div>
  );
}

function EmptyRow() {
  return <li className="py-2 text-xs text-stitch-muted">None</li>;
}
