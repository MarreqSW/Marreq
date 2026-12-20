import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import SavedViewsMenu from '../SavedViewsMenu';
import type { SavedView } from '@/api/types';
import type { RequirementsQueryState } from '@/utils/savedViewDefinition';
import { buildSavedViewDefinition, defaultQueryState } from '@/utils/savedViewDefinition';

vi.mock('@/api/client', () => ({
  listSavedViews: vi.fn(),
  createSavedView: vi.fn(),
  updateSavedView: vi.fn(),
  deleteSavedView: vi.fn(),
}));

const dashboard = vi.hoisted(() => ({
  value: { csrfToken: 'csrf-test', dashboard: { projects: [] as { id: number; archived?: boolean }[] } },
}));
vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => dashboard.value,
}));

import * as api from '@/api/client';

const query: RequirementsQueryState = {
  ...defaultQueryState(),
  statusFilter: 2,
  q: 'alpha',
};

const base = {
  project_id: 10,
  description: null,
  locked: false,
  locked_at: null,
  created_at: '2024-01-01T00:00:00',
  updated_at: '2024-01-01T00:00:00',
} as const;

const mine: SavedView = {
  ...base,
  id: 1,
  owner_id: 5,
  name: 'Mine',
  visibility: 'private',
  definition: buildSavedViewDefinition(query),
};

const shared: SavedView = {
  ...base,
  id: 2,
  owner_id: 9,
  name: 'Team open',
  visibility: 'shared',
  definition: {
    version: 1,
    entity: 'requirements',
    filters: { status_id: 3, q: 'shared-q' },
    sort: { column: null, dir: 'asc' },
    columns: null,
    ui: { view_mode: 'list', page_size: 50 },
  },
};

function renderMenu(props: Partial<React.ComponentProps<typeof SavedViewsMenu>> = {}) {
  const onSelectView = vi.fn();
  const onApplyView = vi.fn();
  render(
    <SavedViewsMenu
      projectId={10}
      currentUserId={5}
      query={query}
      selectedViewId={null}
      onSelectView={onSelectView}
      onApplyView={onApplyView}
      {...props}
    />,
  );
  return { onSelectView, onApplyView };
}

async function openMenu(user: ReturnType<typeof userEvent.setup>) {
  const trigger = screen.getByRole('button', { name: /^Saved views/ });
  await waitFor(() => expect(trigger).not.toHaveAttribute('aria-disabled'));
  await user.click(trigger);
  return screen.getByRole('menu', { name: 'Saved views' });
}

describe('SavedViewsMenu', () => {
  beforeEach(() => {
    dashboard.value = { csrfToken: 'csrf-test', dashboard: { projects: [] } };
    vi.mocked(api.listSavedViews).mockResolvedValue([mine, shared]);
  });

  it('groups views and applies a selection', async () => {
    const user = userEvent.setup();
    const { onSelectView, onApplyView } = renderMenu();
    expect(screen.getByRole('button', { name: 'Saved views: All requirements' })).toBeVisible();

    const menu = await openMenu(user);
    expect(within(within(menu).getByRole('group', { name: 'Private' })).getByText('Mine')).toBeVisible();
    expect(within(within(menu).getByRole('group', { name: 'Shared' })).getByText('Team open')).toBeVisible();
    expect(within(menu).getByRole('menuitemradio', { name: 'All requirements' })).toHaveAttribute('aria-checked', 'true');
    await user.click(within(menu).getByRole('menuitemradio', { name: 'Team open' }));

    expect(onSelectView).not.toHaveBeenCalled();
    expect(onApplyView).toHaveBeenCalledWith(expect.objectContaining({ id: 2 }));
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Saved views/ })).toHaveFocus();
  });

  it('moves with the arrow keys and closes on Escape', async () => {
    const user = userEvent.setup();
    renderMenu();
    await openMenu(user);
    expect(screen.getByRole('menuitemradio', { name: 'All requirements' })).toHaveFocus();
    await user.keyboard('{ArrowDown}');
    expect(screen.getByRole('menuitemradio', { name: 'Mine' })).toHaveFocus();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Saved views/ })).toHaveFocus();
  });

  it('saves the current query as a new view', async () => {
    const user = userEvent.setup();
    vi.mocked(api.createSavedView).mockResolvedValue({ ...mine, id: 3, name: 'New view' });
    const { onSelectView } = renderMenu();
    await openMenu(user);
    await user.click(screen.getByRole('menuitem', { name: /Save current as/i }));
    const dialog = screen.getByRole('dialog', { name: 'Save current view' });
    expect(within(dialog).getByLabelText('Name')).toHaveFocus();
    await user.type(within(dialog).getByLabelText('Name'), 'New view');
    await user.selectOptions(within(dialog).getByLabelText('Visibility'), 'shared');
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(onSelectView).toHaveBeenCalledWith(expect.objectContaining({ id: 3 })));
    expect(api.createSavedView).toHaveBeenCalledWith(
      10,
      expect.objectContaining({
        name: 'New view',
        visibility: 'shared',
        definition: expect.objectContaining({
          filters: expect.objectContaining({ status_id: 2, q: 'alpha' }),
        }),
      }),
      'csrf-test',
    );
  });

  it('updates and deletes the selected view the user owns', async () => {
    const user = userEvent.setup();
    vi.mocked(api.updateSavedView).mockResolvedValue(mine);
    vi.mocked(api.deleteSavedView).mockResolvedValue(undefined);
    vi.spyOn(window, 'confirm').mockReturnValue(true);
    const { onSelectView } = renderMenu({ selectedViewId: 1 });

    await openMenu(user);
    await user.click(screen.getByRole('menuitem', { name: 'Update “Mine”' }));
    await waitFor(() => expect(api.updateSavedView).toHaveBeenCalledWith(10, 1, expect.anything(), 'csrf-test'));

    await openMenu(user);
    await user.click(screen.getByRole('menuitem', { name: 'Delete “Mine”…' }));
    await waitFor(() => expect(api.deleteSavedView).toHaveBeenCalledWith(10, 1, 'csrf-test'));
    expect(onSelectView).toHaveBeenLastCalledWith(null);
  });

  it('offers no update or delete for a view owned by someone else or locked in a baseline', async () => {
    const user = userEvent.setup();
    vi.mocked(api.listSavedViews).mockResolvedValue([{ ...mine, locked: true }, shared]);
    renderMenu({ selectedViewId: 1 });
    expect(await screen.findByRole('button', { name: 'Saved views: Mine' })).toBeVisible();
    await openMenu(user);
    expect(screen.getByText('Used in baseline')).toBeVisible();
    expect(screen.queryByRole('menuitem', { name: /Update/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('menuitem', { name: /Delete/ })).not.toBeInTheDocument();
  });

  it('marks the selected view as modified when the query has moved away from it', async () => {
    renderMenu({ selectedViewId: 1, query: { ...query, approvalFilter: 'draft' } });
    expect(await screen.findByRole('button', { name: 'Saved views: Mine (modified)' })).toBeVisible();
  });

  it('offers no saving in an archived project', async () => {
    const user = userEvent.setup();
    dashboard.value = { csrfToken: 'csrf-test', dashboard: { projects: [{ id: 10, archived: true }] } };
    renderMenu();
    await openMenu(user);
    expect(screen.queryByRole('menuitem', { name: /Save current as/ })).not.toBeInTheDocument();
  });

  it('shows the kept view but does not open where saved views do not apply', async () => {
    const user = userEvent.setup();
    renderMenu({ selectedViewId: 2, disabledReason: 'Kept for Table and List' });
    const trigger = await screen.findByRole('button', { name: 'Saved views: Team open' });
    expect(trigger).toHaveAttribute('aria-disabled', 'true');
    expect(trigger).toHaveAttribute('title', 'Kept for Table and List');
    await user.click(trigger);
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });
});
