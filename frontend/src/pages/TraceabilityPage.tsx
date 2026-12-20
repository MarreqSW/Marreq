import { useEffect, useMemo, useState } from 'react';
import { useOutletContext, useSearchParams } from 'react-router-dom';
import TraceabilityGraph from '@/components/TraceabilityGraph';
import HierarchyGraph from '@/components/HierarchyGraph';
import DsmView from '@/components/dsm/DsmView';
import MatrixView from '@/components/matrix/MatrixView';
import RequirementsHeader from '@/components/requirementsToolbar/RequirementsHeader';
import RequirementsToolbar from '@/components/requirementsToolbar/RequirementsToolbar';
import SavedViewsMenu from '@/components/requirementsToolbar/SavedViewsMenu';
import { buildRequirementFilterFields } from '@/components/requirementsToolbar/filterFields';
import { icon, toolbarButton } from '@/components/requirementsToolbar/toolbarStyles';
import { listCategories, listRequirementStatuses } from '@/api/client';
import type { Category, RequirementStatus } from '@/api/types';
import { useDashboard } from '@/context/DashboardContext';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import { readFiltersFromParams } from '@/utils/requirementsUrlState';
import { defaultQueryState } from '@/utils/savedViewDefinition';

type Ctx = ProjectOutletContext;

type GraphView = 'coverage' | 'hierarchy' | 'dsm' | 'matrix';

const VIEW_PARAM = 'view';

const FILTERS_KEPT = "Filters and saved views apply to Table and List; they're kept while you're here.";

function readView(value: string | null): GraphView {
  return value === 'hierarchy' || value === 'dsm' || value === 'matrix' ? value : 'coverage';
}

export default function TraceabilityPage() {
  const { projectId, basePath } = useOutletContext<Ctx>();
  const { dashboard } = useDashboard();
  const pid = projectId;
  const [searchParams, setSearchParams] = useSearchParams();
  const view = readView(searchParams.get(VIEW_PARAM));

  const projectName = useMemo(() => {
    const p = dashboard?.projects?.find((x) => x.id === pid);
    return p?.name ?? 'Project';
  }, [dashboard?.projects, pid]);

  // Requirements filters do not apply to Graph, but they are shown (dimmed) so
  // the user can see they are kept for the way back (issue #465).
  const keptFilters = useMemo(() => readFiltersFromParams(searchParams), [searchParams]);
  const savedViewParam = Number(searchParams.get('saved_view'));
  const savedViewId = Number.isSafeInteger(savedViewParam) && savedViewParam > 0 ? savedViewParam : null;
  const keptQuery = useMemo(() => ({ ...defaultQueryState(), ...keptFilters }), [keptFilters]);
  const needsCatalogs = keptFilters.statusFilter !== 'all' || keptFilters.categoryFilter !== 'all';
  const [statuses, setStatuses] = useState<RequirementStatus[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  useEffect(() => {
    if (!needsCatalogs) return;
    let cancelled = false;
    Promise.all([listRequirementStatuses(), listCategories()])
      .then(([st, cat]) => {
        if (cancelled) return;
        setStatuses(st);
        setCategories(cat.filter((c) => c.project_id === pid));
      })
      .catch(() => {
        /* chips fall back to ids */
      });
    return () => {
      cancelled = true;
    };
  }, [needsCatalogs, pid]);
  const filterFields = useMemo(
    () => buildRequirementFilterFields(keptFilters, statuses, categories),
    [keptFilters, statuses, categories],
  );

  const setView = (next: GraphView) => {
    const params = new URLSearchParams(searchParams);
    if (next === 'coverage') {
      params.delete(VIEW_PARAM);
    } else {
      params.set(VIEW_PARAM, next);
    }
    setSearchParams(params, { replace: true });
  };

  // The heading names the active tab (issue #377).
  const title =
    view === 'hierarchy'
      ? 'Hierarchy'
      : view === 'dsm'
        ? 'Dependency structure matrix'
        : view === 'matrix'
          ? 'Traceability matrix'
          : 'Coverage graph';

  const subtitle =
    view === 'hierarchy'
      ? 'Parent ↔ child links between requirements and between verifications.'
      : view === 'dsm'
        ? 'Dependency structure matrix: requirement × requirement links, loops and upstream changes.'
        : view === 'matrix'
          ? 'Requirements in rows (grouped by category), verifications in columns. Symbols show the verification status of each link; click a verification code to sort rows by that column.'
          : 'Requirement ↔ verification links. Suspect links animate in coral.';

  return (
    <div>
      <RequirementsHeader projectName={projectName} section="Traceability" title={title} />

      <RequirementsToolbar
        filtersDisabledReason={FILTERS_KEPT}
        savedViews={
          <SavedViewsMenu
            projectId={projectId}
            currentUserId={null}
            query={keptQuery}
            selectedViewId={savedViewId}
            onSelectView={() => undefined}
            onApplyView={() => undefined}
            disabledReason={FILTERS_KEPT}
          />
        }
        filterFields={filterFields}
        onFilterChange={() => undefined}
        onClearFilters={() => undefined}
        contextual={
          <div role="group" aria-label="Graph view" className="flex items-center gap-0.5">
            <SubtabButton active={view === 'coverage'} label="Coverage" icon="hub" onClick={() => setView('coverage')} />
            <SubtabButton active={view === 'hierarchy'} label="Hierarchy" icon="account_tree" onClick={() => setView('hierarchy')} />
            <SubtabButton active={view === 'dsm'} label="DSM" icon="grid_on" onClick={() => setView('dsm')} />
            <SubtabButton active={view === 'matrix'} label="Matrix" icon="table_chart" onClick={() => setView('matrix')} />
          </div>
        }
      />
      <p className="mt-2 mb-4 max-w-3xl text-xs text-stitch-muted">{subtitle}</p>

      {view === 'coverage' ? (
        <TraceabilityGraph projectId={projectId} basePath={basePath} />
      ) : view === 'dsm' ? (
        <DsmView projectId={projectId} basePath={basePath} />
      ) : view === 'matrix' ? (
        <MatrixView />
      ) : (
        <HierarchyGraph projectId={projectId} basePath={basePath} />
      )}
    </div>
  );
}

function SubtabButton({
  active,
  label,
  icon: iconName,
  onClick,
}: {
  active: boolean;
  label: string;
  icon: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      aria-label={label}
      title={label}
      className={`${toolbarButton} ${active ? 'bg-stitch-elevated text-stitch-accent shadow-stitch-inset' : ''}`}
    >
      <span aria-hidden className={icon}>{iconName}</span>
      <span className="hidden @4xl:inline">{label}</span>
    </button>
  );
}
