import { type ReactNode, useId, useState } from 'react';
import FilterBar from './FilterBar';
import type { FilterField, FilterFieldId } from './filterFields';
import { icon, toolbarButton } from './toolbarStyles';

type Props = {
  /** Left zone: the saved-view selector. */
  savedViews: ReactNode;
  filterFields: FilterField[];
  onFilterChange: (id: FilterFieldId, value: string | null) => void;
  onClearFilters: () => void;
  /** Result count; omitted where it has no meaning (Graph). */
  count?: number | null;
  /** View-specific controls (Sort, Columns, Edit mode, Graph tabs). */
  contextual?: ReactNode;
  /** Right-most control, normally the "More actions" menu. */
  overflow?: ReactNode;
  /** Filters and saved views are kept but do not apply to this view. */
  filtersDisabledReason?: string;
};

/**
 * The single toolbar shared by Table, List and Graph (issue #465). Three
 * zones with a fixed 48 px row: saved views, filters, then count and the
 * view's own controls. Only the contextual zone differs between views, and
 * it never wraps, so the content below starts at the same height everywhere.
 * Breakpoints follow the toolbar's own width (container queries), not the
 * viewport, because the sidebar takes part of it. Below `@2xl`, chips move
 * into a panel opened by "Filters (n)".
 */
export default function RequirementsToolbar({
  savedViews,
  filterFields,
  onFilterChange,
  onClearFilters,
  count,
  contextual,
  overflow,
  filtersDisabledReason,
}: Props) {
  const [narrowOpen, setNarrowOpen] = useState(false);
  const panelId = useId();
  const activeCount = filterFields.filter((f) => f.value !== null).length;

  return (
    <section aria-label="Requirements view controls" className="@container border-b border-stitch-border">
      <div className="flex h-12 items-center gap-2">
        <div className="flex min-w-0 shrink">{savedViews}</div>
        <div aria-hidden className="hidden h-5 w-px shrink-0 bg-stitch-border @2xl:block" />

        <div className="hidden min-w-0 flex-1 @2xl:block">
          <FilterBar
            fields={filterFields}
            onChange={onFilterChange}
            onClearAll={onClearFilters}
            disabledReason={filtersDisabledReason}
          />
        </div>

        <div className="flex min-w-0 flex-1 @2xl:hidden">
          <button
            type="button"
            aria-expanded={narrowOpen}
            aria-controls={panelId}
            onClick={() => setNarrowOpen((o) => !o)}
            className={toolbarButton}
          >
            <span aria-hidden className={icon}>filter_list</span>
            <span className="sr-only @sm:not-sr-only">Filters</span>
            {activeCount ? <span>({activeCount})</span> : null}
          </button>
        </div>

        <div className="flex shrink-0 items-center gap-0.5">
          {count != null ? (
            <p
              aria-live="polite"
              className="sr-only mr-1 whitespace-nowrap font-mono text-[11px] text-stitch-muted tabular-nums @lg:not-sr-only"
            >
              {count.toLocaleString()} {count === 1 ? 'requirement' : 'requirements'}
            </p>
          ) : null}
          {contextual}
          {overflow}
        </div>
      </div>

      {narrowOpen ? (
        <div id={panelId} className="border-t border-stitch-border py-2 @2xl:hidden">
          <FilterBar
            layout="wrap"
            fields={filterFields}
            onChange={onFilterChange}
            onClearAll={onClearFilters}
            disabledReason={filtersDisabledReason}
          />
        </div>
      ) : null}
    </section>
  );
}
