import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation, useOutletContext } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import TraceabilityPage from '../TraceabilityPage';
import { MatrixRedirect } from '../LegacyRedirects';

vi.mock('@/components/TraceabilityGraph', () => ({ default: () => <p>coverage graph</p> }));
vi.mock('@/components/HierarchyGraph', () => ({ default: () => <p>hierarchy graph</p> }));
vi.mock('@/components/dsm/DsmView', () => ({ default: () => <p>dsm view</p> }));
vi.mock('@/components/matrix/MatrixView', () => ({ default: () => <p>matrix view</p> }));
vi.mock('@/components/RequirementsViewSwitcher', () => ({ default: () => null }));
vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({ dashboard: { projects: [{ id: 5, name: 'Space Project' }] } }),
}));
vi.mock('@/api/client', () => ({
  listRequirementStatuses: vi.fn(async () => [
    { id: 2, title: 'Accepted', description: '', tag: 'acc', project_id: 5, is_system: false, tag_color: null },
  ]),
  listCategories: vi.fn(async () => []),
  listSavedViews: vi.fn(async () => [
    {
      id: 4, project_id: 5, owner_id: 1, name: 'Open items', description: null, visibility: 'shared',
      definition: {}, locked: false, locked_at: null, created_at: '', updated_at: '',
    },
  ]),
}));
vi.mock('react-router-dom', async () => {
  const actual = await vi.importActual<typeof import('react-router-dom')>('react-router-dom');
  return { ...actual, useOutletContext: vi.fn() };
});

function LocationProbe() {
  return <output data-testid="location">{useLocation().search}</output>;
}

function renderPage(search = '') {
  return render(
    <MemoryRouter initialEntries={[`/space/traceability${search}`]}>
      <Routes>
        <Route
          path="/:projectSlug/traceability"
          element={
            <>
              <TraceabilityPage />
              <LocationProbe />
            </>
          }
        />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  vi.mocked(useOutletContext).mockReturnValue({
    projectId: 5,
    basePath: '/space',
    globalSearch: '',
    setGlobalSearch: vi.fn(),
  });
});

describe('TraceabilityPage views', () => {
  // Issue #377: the heading names the active tab instead of always "Traceability matrix".
  it.each([
    ['', 'Coverage graph'],
    ['?view=hierarchy', 'Hierarchy'],
    ['?view=dsm', 'Dependency structure matrix'],
    ['?view=matrix', 'Traceability matrix'],
  ])('titles %s as %s', (search, title) => {
    renderPage(search);
    expect(screen.getByRole('heading', { level: 2 })).toHaveTextContent(title);
  });

  it('opens the DSM from ?view=dsm', () => {
    renderPage('?view=dsm');
    expect(screen.getByText('dsm view')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /DSM/ })).toHaveAttribute('aria-pressed', 'true');
  });

  it('switches to the DSM tab and back to coverage (default, no param)', async () => {
    const user = userEvent.setup();
    renderPage();
    expect(screen.getByText('coverage graph')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /DSM/ }));
    expect(screen.getByText('dsm view')).toBeInTheDocument();
    expect(screen.getByTestId('location')).toHaveTextContent('?view=dsm');
    await user.click(screen.getByRole('button', { name: /Coverage/ }));
    expect(screen.getByText('coverage graph')).toBeInTheDocument();
    expect(screen.getByTestId('location')).toBeEmptyDOMElement();
  });

  it('shows the matrix as a tab and keeps its filters when switching', async () => {
    const user = userEvent.setup();
    renderPage('?view=matrix&mx_suspect=1');
    expect(screen.getByText('matrix view')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Matrix/ })).toHaveAttribute('aria-pressed', 'true');
    await user.click(screen.getByRole('button', { name: /DSM/ }));
    expect(screen.getByTestId('location')).toHaveTextContent('?view=dsm&mx_suspect=1');
    await user.click(screen.getByRole('button', { name: /Matrix/ }));
    expect(screen.getByText('matrix view')).toBeInTheDocument();
  });
});

describe('TraceabilityPage shared toolbar (issue #465)', () => {
  it('places the Graph views in the shared toolbar and keeps Requirements filters read-only', async () => {
    const user = userEvent.setup();
    renderPage('?view=dsm&status=2&approval=draft&saved_view=4');

    const toolbar = screen.getByRole('region', { name: 'Requirements view controls' });
    expect(within(toolbar).getByRole('group', { name: 'Graph view' })).toBeVisible();
    expect(within(toolbar).getByRole('button', { name: 'DSM' })).toHaveAttribute('aria-pressed', 'true');
    expect(await within(toolbar).findByRole('button', { name: 'Saved views: Open items' }))
      .toHaveAttribute('aria-disabled', 'true');
    const filters = within(toolbar).getByRole('group', { name: 'Filters' });
    await waitFor(() => expect(filters).toHaveTextContent('Status: Accepted'));
    expect(filters).toHaveTextContent('Approval: Draft');
    expect(within(toolbar).queryByRole('button', { name: /Remove/ })).not.toBeInTheDocument();
    expect(within(toolbar).getByRole('button', { name: 'Filter' })).toHaveAttribute('aria-disabled', 'true');

    await user.click(within(toolbar).getByRole('button', { name: 'Matrix' }));
    expect(screen.getByTestId('location')).toHaveTextContent('?view=matrix&status=2&approval=draft&saved_view=4');
  });
});

describe('MatrixRedirect', () => {
  it('sends the old /matrix URL to the Traceability matrix tab with its filters', () => {
    render(
      <MemoryRouter initialEntries={['/space/matrix?mx_sort=V-1&mx_dir=desc']}>
        <Routes>
          <Route path="/:projectSlug/matrix" element={<MatrixRedirect />} />
          <Route path="/:projectSlug/traceability" element={<LocationProbe />} />
        </Routes>
      </MemoryRouter>,
    );
    expect(screen.getByTestId('location')).toHaveTextContent('?mx_sort=V-1&mx_dir=desc&view=matrix');
  });
});
