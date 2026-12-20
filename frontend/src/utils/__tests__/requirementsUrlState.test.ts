import { describe, expect, it } from 'vitest';
import {
  hasFilterParams,
  pickSharedViewParams,
  readFiltersFromParams,
  writeFiltersToParams,
} from '../requirementsUrlState';

describe('requirementsUrlState', () => {
  it('reads valid filters and ignores malformed values', () => {
    expect(readFiltersFromParams(new URLSearchParams('status=2&category=3&approval=draft&sort=title&dir=desc'))).toEqual({
      statusFilter: 2,
      categoryFilter: 3,
      approvalFilter: 'draft',
      sortColumn: 'title',
      sortDir: 'desc',
    });
    expect(readFiltersFromParams(new URLSearchParams('status=0&category=x&approval=gone&sort=nope&dir=desc'))).toEqual({
      statusFilter: 'all',
      categoryFilter: 'all',
      approvalFilter: 'all',
      sortColumn: null,
      sortDir: 'asc',
    });
  });

  it('writes only non-default values and keeps unrelated keys', () => {
    const next = writeFiltersToParams(new URLSearchParams('page=2&status=4&view=list'), {
      statusFilter: 'all',
      approvalFilter: 'approved',
      sortColumn: 'key',
      sortDir: 'asc',
    });
    expect(next.toString()).toBe('page=2&view=list&approval=approved&sort=key');
    expect(hasFilterParams(next)).toBe(true);
    expect(hasFilterParams(new URLSearchParams('page=2&view=list'))).toBe(false);
  });

  it('carries only the shared toolbar state between Requirements and Graph', () => {
    const shared = pickSharedViewParams(new URLSearchParams('view=dsm&kind=reqs&status=2&saved_view=4&page=3&mx_suspect=1'));
    expect(shared.toString()).toBe('status=2&saved_view=4');
  });

  it('preserves explicit defaults with a saved view and removes the marker when unnecessary', () => {
    const cleared = writeFiltersToParams(new URLSearchParams('approval=approved&saved_view=4'), {
      approvalFilter: 'all',
    });
    expect(hasFilterParams(new URLSearchParams('saved_view=4'))).toBe(false);
    expect(hasFilterParams(pickSharedViewParams(cleared))).toBe(true);
    expect(readFiltersFromParams(cleared).approvalFilter).toBe('all');
    expect(writeFiltersToParams(cleared, { sortColumn: 'title' }).has('filters')).toBe(false);
    cleared.delete('saved_view');
    expect(hasFilterParams(writeFiltersToParams(cleared, {}))).toBe(false);
  });
});
