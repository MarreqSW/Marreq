import { useMemo } from 'react';
import { useOutletContext, useSearchParams } from 'react-router-dom';
import RequirementsTable from '@/components/RequirementsTable';
import RequirementsHeader from '@/components/requirementsToolbar/RequirementsHeader';
import { useDashboard } from '@/context/DashboardContext';
import type { ProjectOutletContext } from '@/types/projectOutlet';

export default function RequirementsPage() {
  const { projectId, globalSearch, setGlobalSearch, basePath } =
    useOutletContext<ProjectOutletContext>();
  const [searchParams] = useSearchParams();
  const { dashboard } = useDashboard();
  const pid = projectId;

  const projectName = useMemo(() => {
    const p = dashboard?.projects?.find((x) => x.id === pid);
    return p?.name ?? 'Project';
  }, [dashboard?.projects, pid]);

  const viewMode = searchParams.get('view') === 'list' ? 'list' : 'table';

  return (
    <div>
      <RequirementsHeader projectName={projectName} section="Requirements" title="System specifications" />

      <RequirementsTable
        key={projectId}
        projectId={projectId}
        basePath={basePath}
        globalSearch={globalSearch}
        setGlobalSearch={setGlobalSearch}
        viewMode={viewMode}
      />
    </div>
  );
}
