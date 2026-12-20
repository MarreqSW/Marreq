import RequirementsViewSwitcher from '@/components/RequirementsViewSwitcher';

/**
 * Page header shared by Requirements (Table, List) and Traceability (Graph),
 * so the view switcher and the toolbar below it keep their place when the
 * user switches views (issue #465).
 */
export default function RequirementsHeader({
  projectName,
  section,
  title,
}: {
  projectName: string;
  section: string;
  title: string;
}) {
  return (
    <div className="mb-3 flex flex-col gap-3 lg:flex-row lg:items-end lg:justify-between">
      <div className="min-w-0">
        <nav className="mb-1 flex font-mono text-[10px] uppercase tracking-widest text-stitch-muted">
          <span>{projectName}</span>
          <span className="mx-2">/</span>
          <span className="font-bold text-stitch-accent">{section}</span>
        </nav>
        <h2 className="truncate font-headline text-2xl font-extrabold tracking-tight text-stitch-fg md:text-3xl">
          {title}
        </h2>
      </div>
      <RequirementsViewSwitcher />
    </div>
  );
}
