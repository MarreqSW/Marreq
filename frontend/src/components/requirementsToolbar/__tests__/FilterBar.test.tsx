import { useState } from 'react';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import FilterBar, { chipsThatFit } from '../FilterBar';
import type { FilterField, FilterFieldId } from '../filterFields';

const catalog: FilterField[] = [
  {
    id: 'status',
    label: 'Status',
    options: [
      { value: '1', label: 'Accepted', tagColor: null },
      { value: '2', label: 'Rejected', tagColor: null },
    ],
    value: null,
    statusColors: true,
  },
  {
    id: 'category',
    label: 'Category',
    options: Array.from({ length: 10 }, (_, i) => ({ value: String(i + 1), label: `Category ${i + 1}` })),
    value: null,
  },
  {
    id: 'approval',
    label: 'Approval',
    options: [
      { value: 'draft', label: 'Draft' },
      { value: 'approved', label: 'Approved' },
    ],
    value: null,
  },
];

function Stateful({ initial = {}, disabledReason }: { initial?: Partial<Record<FilterFieldId, string>>; disabledReason?: string }) {
  const [values, setValues] = useState<Partial<Record<FilterFieldId, string | null>>>(initial);
  const fields = catalog.map((f) => ({ ...f, value: values[f.id] ?? null }));
  return (
    <FilterBar
      fields={fields}
      disabledReason={disabledReason}
      onChange={(id, value) => setValues((v) => ({ ...v, [id]: value }))}
      onClearAll={() => setValues({})}
    />
  );
}

describe('FilterBar', () => {
  afterEach(() => vi.restoreAllMocks());

  it('adds a filter in two steps and shows it as one removable chip', async () => {
    const user = userEvent.setup();
    render(<Stateful />);
    expect(screen.queryByRole('button', { name: /Remove/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Filter' }));
    await user.click(screen.getByRole('menuitem', { name: 'Status' }));
    await user.click(screen.getByRole('menuitemradio', { name: 'Accepted' }));

    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Filter' })).toHaveFocus();
    await user.click(screen.getByRole('button', { name: 'Remove Status filter: Accepted' }));
    expect(screen.queryByRole('button', { name: /Remove Status/ })).not.toBeInTheDocument();
  });

  it('is operable from the keyboard, including going back to the field list', async () => {
    const user = userEvent.setup();
    render(<Stateful />);
    screen.getByRole('button', { name: 'Filter' }).focus();
    await user.keyboard('{ArrowDown}');
    expect(screen.getByRole('menuitem', { name: 'Status' })).toHaveFocus();
    await user.keyboard('{ArrowDown}{ArrowDown}{Enter}');
    expect(screen.getByRole('menu', { name: 'Approval filter values' })).toBeVisible();
    await user.keyboard('{ArrowLeft}');
    expect(screen.getByRole('menu', { name: 'Filter fields' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Approval' })).toHaveFocus();
    await user.keyboard('{ArrowRight}');
    expect(screen.getByRole('menuitemradio', { name: 'Draft' })).toHaveFocus();
    await user.keyboard('{ArrowDown}{Enter}');
    expect(screen.getByRole('button', { name: 'Remove Approval filter: Approved' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Filter' }));
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Filter' })).toHaveFocus();
  });

  it('searches long value lists', async () => {
    const user = userEvent.setup();
    render(<Stateful />);
    await user.click(screen.getByRole('button', { name: 'Filter' }));
    await user.click(screen.getByRole('menuitem', { name: 'Category' }));
    const search = screen.getByRole('searchbox', { name: 'Search category values' });
    expect(search).toHaveFocus();
    await user.type(search, '10');
    expect(screen.getAllByRole('menuitemradio')).toHaveLength(1);
    await user.click(screen.getByRole('menuitemradio', { name: 'Category 10' }));
    expect(screen.getByRole('button', { name: 'Remove Category filter: Category 10' })).toBeVisible();
  });

  it('changes a value from its chip and clears all filters at once', async () => {
    const user = userEvent.setup();
    render(<Stateful initial={{ status: '1', approval: 'draft' }} />);
    await user.click(screen.getByRole('button', { name: 'Status filter: Accepted. Change' }));
    const menu = screen.getByRole('menu', { name: 'Status filter values' });
    expect(within(menu).getByRole('menuitemradio', { name: 'Accepted' })).toHaveAttribute('aria-checked', 'true');
    await user.click(within(menu).getByRole('menuitemradio', { name: 'Rejected' }));
    expect(screen.getByRole('button', { name: 'Remove Status filter: Rejected' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Clear all' }));
    expect(screen.queryByRole('button', { name: /Remove/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Clear all' })).not.toBeInTheDocument();
  });

  it('offers Clear all only with two or more filters', () => {
    render(<Stateful initial={{ status: '1' }} />);
    expect(screen.queryByRole('button', { name: 'Clear all' })).not.toBeInTheDocument();
  });

  it('summarises chips that do not fit as "+N more"', async () => {
    const user = userEvent.setup();
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(420);
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(150);
    render(<Stateful initial={{ status: '1', category: '2', approval: 'draft' }} />);

    expect(screen.getByRole('button', { name: 'Remove Status filter: Accepted' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: '2 more filters' }));
    const more = screen.getByRole('group', { name: 'More active filters' });
    await user.click(within(more).getByRole('button', { name: 'Remove Approval filter: Draft' }));
    expect(screen.queryByRole('button', { name: /Approval/ })).not.toBeInTheDocument();
  });

  it('fits every chip with Clear all when there is room, else keeps room for "+N more"', () => {
    expect(chipsThatFit([130, 120, 110], 560)).toBe(3);
    expect(chipsThatFit([130, 120, 110], 450)).toBe(2);
    expect(chipsThatFit([130, 120, 110], 400)).toBe(1);
    expect(chipsThatFit([130, 120, 110], 200)).toBe(0);
    expect(chipsThatFit([], 50)).toBe(0);
  });

  it('shows kept filters read-only where they do not apply', async () => {
    const user = userEvent.setup();
    render(<Stateful initial={{ status: '1', approval: 'draft' }} disabledReason="Kept for Table and List" />);
    expect(screen.getByRole('group', { name: 'Filters' })).toHaveTextContent('Status: Accepted');
    expect(screen.queryByRole('button', { name: /Remove/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Clear all' })).not.toBeInTheDocument();
    const add = screen.getByRole('button', { name: 'Filter' });
    expect(add).toHaveAttribute('aria-disabled', 'true');
    await user.click(add);
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });
});
