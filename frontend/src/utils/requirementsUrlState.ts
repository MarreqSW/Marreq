import type { RequirementsSortColumn } from '@/api/types';

/**
 * Requirements filter and sort state lives in the URL (issue #465), so it
 * survives Table ↔ List ↔ Graph switches, Back/Forward and shared links.
 */
export type RequirementsUrlFilters = {
  statusFilter: 'all' | number;
  categoryFilter: 'all' | number;
  approvalFilter: 'all' | string;
  sortColumn: RequirementsSortColumn;
  sortDir: 'asc' | 'desc';
};

export const APPROVAL_STATES = ['draft', 'reviewed', 'approved'] as const;

export const SORT_COLUMNS = [
  'key',
  'title',
  'category',
  'status',
  'approval',
  'modified',
  'author',
] as const;

/** Query keys owned by the shared Requirements toolbar. */
export const FILTER_PARAM_KEYS = ['status', 'category', 'approval', 'sort', 'dir'] as const;

/** Keys carried between the Requirements views and Graph. */
export const SHARED_VIEW_PARAM_KEYS = [...FILTER_PARAM_KEYS, 'filters', 'saved_view', 'page_size'] as const;

function readId(raw: string | null): 'all' | number {
  if (!raw || !/^[1-9]\d*$/.test(raw)) return 'all';
  const n = Number(raw);
  return Number.isSafeInteger(n) ? n : 'all';
}

export function hasFilterParams(params: URLSearchParams): boolean {
  return params.get('filters') === 'none' || FILTER_PARAM_KEYS.some((key) => params.has(key));
}

export function readFiltersFromParams(params: URLSearchParams): RequirementsUrlFilters {
  const approval = params.get('approval');
  const sort = params.get('sort');
  const sortColumn = (SORT_COLUMNS as readonly string[]).includes(sort ?? '')
    ? (sort as Exclude<RequirementsSortColumn, null>)
    : null;
  return {
    statusFilter: readId(params.get('status')),
    categoryFilter: readId(params.get('category')),
    approvalFilter:
      approval && (APPROVAL_STATES as readonly string[]).includes(approval) ? approval : 'all',
    sortColumn,
    sortDir: sortColumn && params.get('dir') === 'desc' ? 'desc' : 'asc',
  };
}

/** Writes `patch` into a copy of `params`; default values remove their key. */
export function writeFiltersToParams(
  params: URLSearchParams,
  patch: Partial<RequirementsUrlFilters>,
): URLSearchParams {
  const next = new URLSearchParams(params);
  const merged = { ...readFiltersFromParams(params), ...patch };
  const put = (key: string, value: string | null) => {
    if (value === null) next.delete(key);
    else next.set(key, value);
  };
  put('status', merged.statusFilter === 'all' ? null : String(merged.statusFilter));
  put('category', merged.categoryFilter === 'all' ? null : String(merged.categoryFilter));
  put('approval', merged.approvalFilter === 'all' ? null : merged.approvalFilter);
  put('sort', merged.sortColumn);
  put('dir', merged.sortColumn && merged.sortDir === 'desc' ? 'desc' : null);
  // Keep the all-default state distinct from a link to the saved definition.
  put('filters', next.has('saved_view') && !FILTER_PARAM_KEYS.some((key) => next.has(key)) ? 'none' : null);
  return next;
}

/** The shared toolbar keys of `params`, for links between Requirements and Graph. */
export function pickSharedViewParams(params: URLSearchParams): URLSearchParams {
  const next = new URLSearchParams();
  for (const key of SHARED_VIEW_PARAM_KEYS) {
    const value = params.get(key);
    if (value !== null) next.set(key, value);
  }
  return next;
}
