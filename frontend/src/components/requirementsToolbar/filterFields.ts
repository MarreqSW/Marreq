import type { Category, RequirementStatus } from '@/api/types';
import type { RequirementsUrlFilters } from '@/utils/requirementsUrlState';
import { APPROVAL_STATES } from '@/utils/requirementsUrlState';

export type FilterOption = {
  value: string;
  label: string;
  /** Status catalog colour, so chips match `StatusBadge`. */
  tagColor?: string | null;
};

/**
 * One filterable field of the Requirements toolbar (issue #465). A new
 * field (e.g. Assignee or Reviewer, #463) is one more entry here: it then
 * appears in "+ Filter" without a new permanently visible control.
 */
export type FilterField = {
  id: 'status' | 'category' | 'approval';
  label: string;
  options: FilterOption[];
  /** Selected option value, or null when the field is not filtered. */
  value: string | null;
  /** Colour chips like status badges. */
  statusColors?: boolean;
};

export type FilterFieldId = FilterField['id'];

const approvalLabels: Record<(typeof APPROVAL_STATES)[number], string> = {
  draft: 'Draft',
  reviewed: 'Reviewed',
  approved: 'Approved',
};

export function buildRequirementFilterFields(
  filters: Pick<RequirementsUrlFilters, 'statusFilter' | 'categoryFilter' | 'approvalFilter'>,
  statuses: RequirementStatus[],
  categories: Category[],
): FilterField[] {
  return [
    {
      id: 'status',
      label: 'Status',
      options: statuses.map((s) => ({ value: String(s.id), label: s.title, tagColor: s.tag_color })),
      value: filters.statusFilter === 'all' ? null : String(filters.statusFilter),
      statusColors: true,
    },
    {
      id: 'category',
      label: 'Category',
      options: categories.map((c) => ({ value: String(c.id), label: c.title })),
      value: filters.categoryFilter === 'all' ? null : String(filters.categoryFilter),
    },
    {
      id: 'approval',
      label: 'Approval',
      options: APPROVAL_STATES.map((a) => ({ value: a, label: approvalLabels[a] })),
      value: filters.approvalFilter === 'all' ? null : filters.approvalFilter,
    },
  ];
}

/** Converts a toolbar change for `id` back into URL filter state. */
export function filterPatch(
  id: FilterFieldId,
  value: string | null,
): Partial<RequirementsUrlFilters> {
  switch (id) {
    case 'status':
      return { statusFilter: value === null ? 'all' : Number(value) };
    case 'category':
      return { categoryFilter: value === null ? 'all' : Number(value) };
    case 'approval':
      return { approvalFilter: value ?? 'all' };
  }
}

/** Label of the selected option; the raw id until catalogs have loaded. */
export function selectedLabel(field: FilterField): string {
  const option = field.options.find((o) => o.value === field.value);
  return option?.label ?? `#${field.value}`;
}
