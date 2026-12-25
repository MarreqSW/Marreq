import { StrictMode, useState } from 'react';
import { createMemoryRouter, Link, MemoryRouter, RouterProvider, Outlet, Route, Routes, useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@/api/transport';
import type { Requirement, SavedView } from '@/api/types';
import RequirementsTable from '../RequirementsTable';
import RequirementsPage from '@/pages/RequirementsPage';

vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({
    csrfToken: 'csrf-test',
    dashboard: { user: { id: 7 } },
  }),
}));

vi.mock('@/api/client', () => ({
  getMyPermissions: vi.fn(),
  getSavedView: vi.fn(),
  listCategories: vi.fn(),
  listProjectMembers: vi.fn(),
  listRequirementStatuses: vi.fn(),
  listRequirements: vi.fn(),
  listSavedViews: vi.fn(),
  listUsersOptional: vi.fn(),
  listVerificationMethodsByProject: vi.fn(),
  patchRequirementByProject: vi.fn(),
  downloadRequirementsXlsx: vi.fn(),
  createSavedView: vi.fn(),
  updateSavedView: vi.fn(),
  deleteSavedView: vi.fn(),
}));

import * as api from '@/api/client';

const alpha: Requirement = {
  id: 1,
  current_version_id: 11,
  title: 'Authentication timeout',
  description: 'The system shall terminate inactive authenticated sessions after 30 minutes.',
  status_id: 2,
  author_id: 7,
  reviewer_id: 8,
  reference_code: 'REQ-SYS-042',
  category_id: 3,
  parent_id: 9,
  parent_requirement_ids: [9],
  creation_date: '2026-01-01T00:00:00Z',
  update_date: '2026-09-20T12:00:00Z',
  deadline_date: null,
  applicability_id: 1,
  justification: null,
  project_id: 5,
  approval_state: 'approved',
  approved_by: 7,
  approved_at: '2026-09-21T12:00:00Z',
  verification_method_ids: [4, 5],
};

const parent: Requirement = {
  ...alpha,
  id: 9,
  current_version_id: 19,
  title: 'Session security',
  description: 'Parent statement',
  reference_code: 'REQ-SYS-010',
  parent_id: null,
  parent_requirement_ids: [],
  approval_state: 'draft',
  verification_method_ids: [],
};

const csvHeaders = [
  'Key', 'Title', 'Category', 'Parent ids', 'Status', 'Approval',
  'Verification method ids', 'Modified', 'Author', 'Description', 'Rationale',
];

function parseCsv(csv: string): string[][] {
  const field = /(?:"((?:[^"]|"")*)"|([^",\r\n]*))(,|\r\n|\r|\n|$)/y;
  const records: string[][] = [];
  let record: string[] = [];

  while (true) {
    const match = field.exec(csv);
    if (!match) throw new Error('Malformed CSV download');
    const [, quoted, unquoted, separator] = match;
    record.push(quoted === undefined ? unquoted : quoted.replaceAll('""', '"'));
    if (separator === ',') continue;
    records.push(record);
    if (!separator) return records;
    record = [];
  }
}

async function downloadRequirementsCsv() {
  const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:requirements');
  const revokeObjectURL = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
  const clicked = vi.fn<(anchor: HTMLAnchorElement) => void>();
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    clicked(this);
  });

  await userEvent.click(screen.getByRole('button', { name: 'More actions' }));
  await userEvent.click(screen.getByRole('menuitem', { name: 'Download CSV' }));

  expect(createObjectURL).toHaveBeenCalledTimes(1);
  expect(clicked).toHaveBeenCalledTimes(1);
  expect(clicked.mock.calls[0][0].download).toBe('requirements-project-5.csv');
  expect(revokeObjectURL).toHaveBeenCalledWith('blob:requirements');
  const [blob] = createObjectURL.mock.calls[0];
  if (!(blob instanceof Blob)) throw new Error('Expected a CSV Blob');
  expect(blob.type).toBe('text/csv;charset=utf-8');
  return parseCsv(await blob.text());
}

type User = ReturnType<typeof userEvent.setup> | typeof userEvent;

/** Adds a filter through the two-step "+ Filter" menu (issue #465). */
async function filterBy(user: User, field: string, value: string) {
  await user.click(screen.getByRole('button', { name: 'Filter' }));
  await user.click(screen.getByRole('menuitem', { name: field }));
  await user.click(screen.getByRole('menuitemradio', { name: value }));
}

async function sortBy(user: User, column: string) {
  await user.click(screen.getByRole('button', { name: /^Sort requirements/ }));
  await user.click(screen.getByRole('menuitemradio', { name: column }));
}

async function toggleColumn(user: User, column: string) {
  await user.click(screen.getByRole('button', { name: 'Columns' }));
  await user.click(screen.getByRole('menuitemcheckbox', { name: column }));
  await user.keyboard('{Escape}');
}

function Harness({ search = '', globalSearch = '' }: { search?: string; globalSearch?: string }) {
  return (
    <MemoryRouter initialEntries={[`/demo/requirements${search}`]}>
      <RequirementsHarness globalSearch={globalSearch} />
    </MemoryRouter>
  );
}

const paginatedRequirements = Array.from({ length: 60 }, (_, index) => ({
  ...alpha,
  id: index + 1,
  title: `Requirement ${String(index + 1).padStart(3, '0')}`,
  parent_id: null,
  parent_requirement_ids: [],
}));

function PaginationControls() {
  const { pathname, search } = useLocation();
  const navigate = useNavigate();
  return (
    <>
      <output aria-label="Requirements URL">{pathname}{search}</output>
      <button type="button" onClick={() => navigate(-1)}>Go back</button>
      <button type="button" onClick={() => navigate(1)}>Go forward</button>
    </>
  );
}

function PaginationHarness({ search = '' }: { search?: string }) {
  return (
    <MemoryRouter initialEntries={['/demo/requirements' + search]}>
      <PaginationControls />
      <RequirementsHarness globalSearch="" />
    </MemoryRouter>
  );
}

function pendingResult<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((complete) => { resolve = complete; });
  return { promise, resolve };
}

const requirementsUrl = () => screen.getByLabelText('Requirements URL').textContent!;

function RequirementsHarness({ globalSearch: initialSearch }: { globalSearch: string }) {
  const [searchParams] = useSearchParams();
  const [globalSearch, setGlobalSearch] = useState(initialSearch);
  return (
    <>
      <input aria-label="Global Search" value={globalSearch} onChange={(e) => setGlobalSearch(e.target.value)} />
      <RequirementsTable
        projectId={5}
        basePath="/demo"
        globalSearch={globalSearch}
        setGlobalSearch={setGlobalSearch}
        viewMode={searchParams.get('view') === 'list' ? 'list' : 'table'}
      />
    </>
  );
}

const savedView: SavedView = {
  id: 12,
  project_id: 5,
  owner_id: 7,
  name: 'Review queue',
  description: null,
  visibility: 'private',
  definition: {
    version: 1,
    entity: 'requirements',
    filters: { q: 'Requirement' },
    sort: { column: 'title', dir: 'asc' },
    columns: ['key', 'title'],
    ui: { view_mode: 'list', page_size: 50 },
  },
  locked: false,
  locked_at: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
};

function ProjectHarness() {
  const { projectSlug } = useParams();
  const [globalSearch, setGlobalSearch] = useState('');
  return (
    <>
      <Link to="/other/requirements">Other project</Link>
      <PaginationControls />
      <Outlet context={{
        projectId: projectSlug === 'demo' ? 5 : 6,
        basePath: '/' + projectSlug,
        globalSearch,
        setGlobalSearch,
      }} />
    </>
  );
}

function StatefulModeHarness() {
  const [searchParams, setSearchParams] = useSearchParams();
  const [globalSearch, setGlobalSearch] = useState('');
  const viewMode = searchParams.get('view') === 'list' ? 'list' : 'table';
  return (
    <>
      <button type="button" onClick={() => setSearchParams({ view: 'list' })}>
        Show List
      </button>
      <button type="button" onClick={() => setSearchParams({})}>
        Show Table
      </button>
      <RequirementsTable
        projectId={5}
        basePath="/demo"
        globalSearch={globalSearch}
        setGlobalSearch={setGlobalSearch}
        viewMode={viewMode}
      />
    </>
  );
}

describe('RequirementsTable views', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(api.listRequirements).mockResolvedValue([alpha, parent]);
    vi.mocked(api.listRequirementStatuses).mockResolvedValue([
      {
        id: 2,
        title: 'Ready for review',
        description: '',
        tag: 'review',
        project_id: 5,
        is_system: false,
        tag_color: '#22c55e',
      },
    ]);
    vi.mocked(api.listUsersOptional).mockResolvedValue(null);
    vi.mocked(api.listCategories).mockResolvedValue([
      { id: 3, title: 'Security', description: '', tag: 'SEC', project_id: 5 },
    ]);
    vi.mocked(api.listProjectMembers).mockResolvedValue([
      { user_id: 7, role: 1, role_label: 'Editor', username: 'alice', name: 'Alice' },
    ]);
    vi.mocked(api.listVerificationMethodsByProject).mockResolvedValue([
      { id: 4, title: 'Test', description: '', tag: 'TEST', project_id: 5 },
      { id: 5, title: 'Analysis', description: '', tag: 'ANALYSIS', project_id: 5 },
    ]);
    vi.mocked(api.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: true,
      approve_versions: true,
      manage_custom_fields: false,
      manage_project_members: false,
      is_project_reviewer: true,
    });
    vi.mocked(api.listSavedViews).mockResolvedValue([]);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('downloads complete version text after the existing columns, regardless of column visibility', async () => {
    const description = '# Límits 🔧\nUse "primary", then fallback.\r\n' + 'Engineering detail. '.repeat(2_000);
    const rationale = 'Retain the **original** text.\rReason two.';
    const update_date = new Date(2026, 8, 20, 12).toISOString();
    vi.mocked(api.listRequirements).mockResolvedValue([
      { ...alpha, current_version_id: 12, description, justification: rationale, update_date },
      { ...parent, description: '', justification: null, update_date },
    ]);

    render(<Harness />);
    await screen.findByText(alpha.title);
    await toggleColumn(userEvent, 'Author');
    expect(screen.queryByRole('columnheader', { name: 'Author' })).not.toBeInTheDocument();

    expect(await downloadRequirementsCsv()).toEqual([
      csvHeaders,
      ['REQ-SYS-042', alpha.title, 'Security', '9', 'Ready for review', 'approved',
        '4;5', '2026-09-20 12:00', 'Alice (alice)', description, rationale],
      ['REQ-SYS-010', parent.title, 'Security', '', 'Ready for review', 'draft',
        '', '2026-09-20 12:00', 'Alice (alice)', '', ''],
    ]);
    expect(api.listRequirements).toHaveBeenCalledTimes(1);
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();
  });

  it('exports both fields from the new API version after returning to Requirements', async () => {
    vi.mocked(api.listRequirements).mockResolvedValueOnce([
      { ...alpha, justification: 'Original rationale' },
    ]).mockResolvedValueOnce([
      { ...alpha, current_version_id: 12, title: 'Revised requirement',
        description: 'Revised description', justification: 'Revised rationale' },
    ]);
    const original = render(<Harness />);
    await screen.findByText(alpha.title);
    original.unmount();

    render(<Harness />);
    await screen.findByText('Revised requirement');
    const [headers, ...rows] = await downloadRequirementsCsv();
    expect(headers).toEqual(csvHeaders);
    expect(rows).toHaveLength(1);
    expect(rows[0].slice(9)).toEqual(['Revised description', 'Revised rationale']);
    expect(api.listRequirements).toHaveBeenCalledTimes(2);
  });

  it('exports all filtered rows in sort order across page boundaries', async () => {
    const matching = paginatedRequirements.slice(0, 26).map((req) => ({
      ...req,
      description: `Statement ${req.id}`,
      justification: `Reason ${req.id}`,
    }));
    vi.mocked(api.listRequirements).mockResolvedValue([
      ...matching,
      { ...parent, id: 100, approval_state: 'approved' },
      { ...parent, id: 101, title: 'Requirement excluded by approval' },
    ]);
    render(<Harness search="?approval=approved" globalSearch="Requirement" />);
    await screen.findByText('Requirement 001');
    await sortBy(userEvent, 'Title');
    await sortBy(userEvent, 'Descending');
    await screen.findByText('Requirement 026');
    expect(screen.queryByText('Requirement 001')).not.toBeInTheDocument();

    const [headers, ...rows] = await downloadRequirementsCsv();
    expect(headers).toEqual(csvHeaders);
    expect(rows.map((row) => [row[1], ...row.slice(9)])).toEqual(
      [...matching].reverse().map((req) => [req.title, req.description, req.justification]),
    );
  });

  it('downloads a header-only CSV when search excludes every requirement', async () => {
    render(<Harness globalSearch="unmatched phrase" />);
    await screen.findByText('No requirements match filters.');
    expect(await downloadRequirementsCsv()).toEqual([csvHeaders]);
  });

  it('disables CSV during the initial load and after a load error', async () => {
    const user = userEvent.setup();
    const requirements = pendingResult<Requirement[]>();
    vi.mocked(api.listRequirements).mockReturnValueOnce(requirements.promise);
    const createObjectURL = vi.spyOn(URL, 'createObjectURL');
    const registry = render(<Harness />);

    await user.click(screen.getByRole('button', { name: 'More actions' }));
    const csv = screen.getByRole('menuitem', { name: 'Download CSV' });
    expect(csv).toBeDisabled();
    expect(screen.getByRole('menuitem', { name: /Download Excel/ })).toHaveFocus();
    await user.click(csv);
    expect(createObjectURL).not.toHaveBeenCalled();

    await act(async () => requirements.resolve([alpha]));
    expect(csv).toBeEnabled();
    registry.unmount();

    vi.mocked(api.listRequirements).mockRejectedValueOnce(new Error('Registry unavailable'));
    render(<Harness />);
    await screen.findByText('Registry unavailable');
    await user.click(screen.getByRole('button', { name: 'More actions' }));
    expect(screen.getByRole('menuitem', { name: 'Download CSV' })).toBeDisabled();
  });

  it('waits for the new query before exporting after a filter is removed', async () => {
    const user = userEvent.setup();
    const requirements = pendingResult<Requirement[]>();
    vi.mocked(api.listRequirements)
      .mockResolvedValueOnce([alpha])
      .mockReturnValueOnce(requirements.promise);
    render(<Harness search="?approval=approved" />);
    await screen.findByText(alpha.title);

    await user.click(screen.getByRole('button', { name: 'Remove Approval filter: Approved' }));
    const actions = screen.getByRole('button', { name: 'More actions' });
    await user.click(actions);
    expect(screen.getByRole('menuitem', { name: 'Download CSV' })).toBeDisabled();
    await user.keyboard('{Escape}');

    await act(async () => requirements.resolve([alpha, parent]));
    expect((await downloadRequirementsCsv()).slice(1).map(([key]) => key)).toEqual([
      alpha.reference_code, parent.reference_code,
    ]);
  });

  it('neutralizes formula-like values throughout the downloaded row without splitting cells', async () => {
    const title = '  +1,"literal"\r\n=2';
    vi.mocked(api.listRequirements).mockResolvedValue([
      { ...alpha, reference_code: '=1+1', title, description: '\tplain', justification: '\n@value' },
    ]);
    vi.mocked(api.listCategories).mockResolvedValue([
      { id: 3, title: '-123', description: '', tag: 'SEC', project_id: 5 },
    ]);
    vi.mocked(api.listRequirementStatuses).mockResolvedValue([
      {
        id: 2, title: '\uFEFF@value', description: '', tag: 'review', project_id: 5,
        is_system: false, tag_color: '#22c55e',
      },
    ]);
    vi.mocked(api.listProjectMembers).mockResolvedValue([
      { user_id: 7, role: 1, role_label: 'Editor', username: 'alice', name: '@Alice' },
    ]);
    render(<Harness />);
    await screen.findByRole('table');

    const [headers, ...rows] = await downloadRequirementsCsv();
    expect(headers).toEqual(csvHeaders);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveLength(csvHeaders.length);
    expect(rows[0].slice(0, 7)).toEqual([
      "'=1+1", `'${title}`, "'-123", '9', "'\uFEFF@value", 'approved', '4;5',
    ]);
    expect(rows[0].slice(8)).toEqual(["'@Alice (alice)", "'\tplain", "'\n@value"]);
  });

  it('restores a directly opened page and displays its rows', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    render(<PaginationHarness search="?page=3" />);

    expect(await screen.findByText('Requirement 051')).toBeVisible();
    expect(screen.queryByText('Requirement 001')).not.toBeInTheDocument();
  });

  it('restores the selected page on remount using the navigated URL', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    const user = userEvent.setup();
    const registry = render(<PaginationHarness search="?approval=approved&from=dashboard" />);

    await screen.findByText('Requirement 001');
    await user.click(screen.getByRole('button', { name: '3' }));
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    const url = new URL(requirementsUrl(), 'https://test.invalid');
    expect(Object.fromEntries(url.searchParams)).toEqual({
      approval: 'approved', from: 'dashboard', page: '3',
    });

    registry.unmount();
    render(<PaginationHarness search={url.search} />);
    expect(await screen.findByText('Requirement 051')).toBeVisible();
  });

  it('pushes page navigation and restores rows with Back and Forward without refetching', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    const user = userEvent.setup();
    render(<PaginationHarness />);

    await screen.findByText('Requirement 001');
    await user.click(screen.getByRole('button', { name: '3' }));
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Go back' }));
    expect(await screen.findByText('Requirement 001')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Go forward' }));
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    expect(api.listRequirements).toHaveBeenCalledTimes(1);
  });

  it.each(['0', '-1', 'nope', '2.5', '', '9007199254740993000'])(
    'normalizes the malformed page value %j to page 1',
    async (value) => {
      vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
      render(<PaginationHarness search={`?approval=approved&page=${value}`} />);

      expect(await screen.findByText('Requirement 001')).toBeVisible();
      await waitFor(() => expect(requirementsUrl()).toBe('/demo/requirements?approval=approved'));
    },
  );

  it('keeps the bookmarked page while requirements are loading', async () => {
    const requirements = pendingResult<Requirement[]>();
    vi.mocked(api.listRequirements).mockReturnValue(requirements.promise);
    render(<PaginationHarness search="?page=3" />);

    expect(screen.getByText('Loading registry…')).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?page=3');
    await act(async () => requirements.resolve(paginatedRequirements));
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?page=3');
  });

  it('clamps a bookmarked page after requirements are deleted between visits', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    const registry = render(<PaginationHarness search="?page=3" />);
    await screen.findByText('Requirement 051');
    registry.unmount();

    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements.slice(0, 40));
    render(<PaginationHarness search="?page=3" />);
    expect(await screen.findByText('Requirement 026')).toBeVisible();
    await waitFor(() => expect(requirementsUrl()).toBe('/demo/requirements?page=2'));
  });

  it('replaces an out-of-range history entry and preserves the empty state', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue([]);
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={['/demo/requirements?from=previous', '/demo/requirements?page=500']}>
        <PaginationControls />
        <RequirementsHarness globalSearch="" />
      </MemoryRouter>,
    );

    expect(await screen.findByText('No requirements match filters.')).toBeVisible();
    await waitFor(() => expect(requirementsUrl()).toBe('/demo/requirements'));
    await user.click(screen.getByRole('button', { name: 'Go back' }));
    expect(requirementsUrl()).toBe('/demo/requirements?from=previous');
  });

  it('preserves the requested page on data load failure', async () => {
    vi.mocked(api.listRequirements).mockRejectedValue(new Error('Registry unavailable'));
    render(<PaginationHarness search="?page=3" />);

    expect(await screen.findByText('Registry unavailable')).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?page=3');
  });

  it.each([
    ['the status filter', '/demo/requirements?status=2'],
    ['the sort order', '/demo/requirements?sort=title'],
    ['Global Search', '/demo/requirements'],
  ])(
    'resets the page when the user changes %s',
    async (label, url) => {
      vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
      const user = userEvent.setup();
      render(<PaginationHarness search="?page=3" />);
      await screen.findByText('Requirement 051');

      if (label === 'Global Search') await user.type(screen.getByLabelText(label), 'Requirement');
      else if (label === 'the sort order') await sortBy(user, 'Title');
      else await filterBy(user, 'Status', 'Ready for review');
      expect(await screen.findByText('Requirement 001')).toBeVisible();
      expect(requirementsUrl()).toBe(url);
    },
  );

  it('resets on a page-size change and restores the new page boundaries on reload', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    const user = userEvent.setup();
    const registry = render(<PaginationHarness search="?page=3" />);
    await screen.findByText('Requirement 051');

    await user.selectOptions(screen.getByLabelText('Requirements per page'), '50');
    expect(await screen.findByText('Requirement 001')).toBeVisible();
    await user.click(screen.getByRole('button', { name: '2' }));
    const search = new URL(requirementsUrl(), 'https://test.invalid').search;
    registry.unmount();

    render(<PaginationHarness search={search} />);
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    expect(screen.getByLabelText('Requirements per page')).toHaveValue('50');
  });

  it('resets to page one when the user applies a saved view and preserves its link', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    vi.mocked(api.listSavedViews).mockResolvedValue([savedView]);
    const user = userEvent.setup();
    render(<PaginationHarness search="?page=3&from=dashboard" />);
    await screen.findByText('Requirement 051');
    const savedViews = screen.getByRole('button', { name: /^Saved views/ });
    await waitFor(() => expect(savedViews).not.toHaveAttribute('aria-disabled'));
    await user.click(savedViews);
    await user.click(screen.getByRole('menuitemradio', { name: 'Review queue' }));

    expect(await screen.findByRole('heading', { name: 'Requirement 001' })).toBeVisible();
    expect(screen.getByLabelText('Requirements per page')).toHaveValue('50');
    expect(requirementsUrl()).toBe('/demo/requirements?from=dashboard&saved_view=12&view=list&sort=title');
    expect(screen.getByRole('button', { name: 'Saved views: Review queue' })).toBeVisible();
  });

  it('waits for a linked saved view before fetching and preserves its page in Strict Mode', async () => {
    const view = pendingResult<SavedView>();
    vi.mocked(api.getSavedView).mockReturnValue(view.promise);
    vi.mocked(api.listRequirements).mockResolvedValue(paginatedRequirements);
    render(
      <StrictMode>
        <PaginationHarness search="?saved_view=12&page=2" />
      </StrictMode>,
    );

    expect(screen.getByText('Loading registry…')).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?saved_view=12&page=2');
    expect(api.listRequirements).not.toHaveBeenCalled();
    await act(async () => view.resolve(savedView));
    expect(await screen.findByRole('heading', { name: 'Requirement 051' })).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?saved_view=12&page=2&sort=title&view=list');
    expect(api.listRequirements).toHaveBeenCalledExactlyOnceWith(5, expect.objectContaining({
      sort_column: 'title',
    }));
  });

  it('keeps the last saved-view filter cleared in the results and on reload', async () => {
    const view = {
      ...savedView,
      definition: {
        ...savedView.definition,
        filters: { approval_state: 'approved' },
        sort: { column: null, dir: 'asc' },
      },
    } satisfies SavedView;
    vi.mocked(api.getSavedView).mockResolvedValue(view);
    vi.mocked(api.listSavedViews).mockResolvedValue([view]);
    vi.mocked(api.listRequirements).mockImplementation(async (_projectId, query) => (
      query?.approval_state === 'approved' || query?.view_id === view.id ? [alpha] : [alpha, parent]
    ));
    const registry = render(<PaginationHarness search="?saved_view=12" />);
    await screen.findByRole('heading', { name: alpha.title });
    expect(screen.queryByText(parent.title)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Remove Approval filter: Approved' }));
    expect(await screen.findByRole('heading', { name: parent.title })).toBeVisible();
    const search = new URL(requirementsUrl(), 'https://test.invalid').search;
    expect(new URLSearchParams(search).get('saved_view')).toBe('12');
    registry.unmount();

    render(<PaginationHarness search={search} />);
    expect(await screen.findByRole('heading', { name: parent.title })).toBeVisible();
    expect(await screen.findByRole('button', { name: 'Saved views: Review queue (modified)' })).toBeVisible();
  });

  it('uses the destination project URL and result set when switching projects', async () => {
    vi.mocked(api.listRequirements).mockImplementation(async (id) => (
      id === 5 ? paginatedRequirements : [{ ...alpha, project_id: 6, title: 'Other project requirement' }]
    ));
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={['/demo/requirements?page=3']}>
        <Routes>
          <Route path="/:projectSlug" element={<ProjectHarness />}>
            <Route path="requirements" element={<RequirementsPage />} />
          </Route>
        </Routes>
      </MemoryRouter>,
    );

    await screen.findByText('Requirement 051');
    await user.click(screen.getByRole('link', { name: 'Other project' }));
    expect(await screen.findByText('Other project requirement')).toBeVisible();
    expect(requirementsUrl()).toBe('/other/requirements');
    await user.click(screen.getByRole('button', { name: 'Go back' }));
    expect(await screen.findByText('Requirement 051')).toBeVisible();
    expect(requirementsUrl()).toBe('/demo/requirements?page=3');
  });

  it('browses read-only and stages and reverts a draft title without saving', async () => {
    const user = userEvent.setup();
    render(<Harness />);

    expect(await screen.findByRole('table')).toBeInTheDocument();
    await user.click(screen.getByText(alpha.title));
    expect(screen.queryByRole('textbox', { name: /Title for/ })).not.toBeInTheDocument();
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Edit mode' }));
    const title = screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' });
    await user.type(title, ' revised');
    await user.tab();
    expect(screen.getByRole('button', { name: 'Save changes' })).toBeEnabled();
    expect(within(title.closest('td')!).getByText('Unsaved')).toBeVisible();
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();
    await user.clear(title);
    await user.type(title, parent.title);
    expect(screen.getByRole('button', { name: 'Save changes' })).toBeDisabled();
  });

  it('stages multiple rows, reviews each change and retains only failures for retry', async () => {
    const second = { ...parent, id: 10, current_version_id: 20, reference_code: 'REQ-SYS-011', title: 'Second draft' };
    vi.mocked(api.listRequirements).mockResolvedValue([parent, second]);
    vi.mocked(api.patchRequirementByProject)
      .mockResolvedValueOnce({ ...parent, current_version_id: 31, title: 'Session security revised' })
      .mockRejectedValueOnce(new ApiError(503, 'Service unavailable'))
      .mockResolvedValueOnce({ ...second, current_version_id: 32, title: 'Second draft revised' });
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(await screen.findByRole('button', { name: 'Edit mode' }));
    for (const reference of ['REQ-SYS-010', 'REQ-SYS-011']) {
      await user.type(screen.getByRole('textbox', { name: `Title for ${reference}` }), ' revised');
    }
    await user.click(screen.getByRole('button', { name: 'Save changes' }));
    let dialog = screen.getByRole('dialog', { name: 'Review requirement changes' });
    expect(within(dialog).getByText('Original: Session security')).toBeVisible();
    expect(within(dialog).getByText('Proposed: Second draft revised')).toBeVisible();
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole('button', { name: 'Continue editing' }));
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Save changes' }));
    await user.click(screen.getByRole('button', { name: 'Confirm save' }));
    expect(await screen.findByText('1 saved. 1 still unsaved.')).toBeVisible();
    expect(screen.getByRole('alert')).toHaveTextContent('REQ-SYS-011: Service unavailable');
    expect(api.patchRequirementByProject).toHaveBeenNthCalledWith(1, 5, 9, {
      title: 'Session security revised', expected_version_id: 19, expected_approval_state: 'draft',
    }, 'csrf-test');
    expect(screen.getByRole('textbox', { name: 'Title for REQ-SYS-011' })).toHaveValue('Second draft revised');
    await user.click(screen.getByRole('button', { name: 'Save changes' }));
    dialog = screen.getByRole('dialog');
    expect(within(dialog).queryByText(/REQ-SYS-010/)).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Confirm save' }));
    expect(await screen.findByRole('button', { name: 'Edit mode' })).toBeEnabled();
    expect(api.patchRequirementByProject).toHaveBeenCalledTimes(3);
  });

  it('retains a stale edit and lets the user discard without overwriting the current version', async () => {
    vi.mocked(api.patchRequirementByProject).mockRejectedValueOnce(new ApiError(409, 'Conflict'));
    vi.spyOn(window, 'confirm').mockReturnValue(true);
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(await screen.findByRole('button', { name: 'Edit mode' }));
    await user.type(screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' }), ' revised');
    await user.click(screen.getByRole('button', { name: 'Save changes' }));
    await user.click(screen.getByRole('button', { name: 'Confirm save' }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Changed since editing began');
    expect(within(alert).getByRole('link')).toHaveAttribute('href', '/demo/requirements/9');
    await user.click(screen.getByRole('button', { name: 'Discard changes' }));
    expect(await screen.findByText(parent.title)).toBeVisible();
    expect(api.patchRequirementByProject).toHaveBeenCalledTimes(1);
  });

  it('uses the detail workflow for reviewed and approved rows and stages selection changes locally', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue([
      alpha, parent, { ...alpha, id: 15, reference_code: 'REQ-SYS-015', approval_state: 'reviewed' },
    ]);
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(await screen.findByRole('button', { name: 'Edit mode' }));
    expect(screen.queryByRole('textbox', { name: 'Title for REQ-SYS-042' })).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: 'Title for REQ-SYS-015' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('link', { name: 'Edit REQ-SYS-015 in detail' }));
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining('new Draft version'));
    await user.click(screen.getByRole('link', { name: 'Edit REQ-SYS-042 in detail' }));
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining('approved version remains'));
    await user.click(screen.getByLabelText('Verification methods for REQ-SYS-010', { selector: 'summary' }));
    const method = screen.getByRole('checkbox', { name: 'Test' });
    await user.click(method);
    expect(screen.getByRole('button', { name: 'Save changes' })).toBeEnabled();
    await user.click(method);
    expect(screen.getByRole('button', { name: 'Save changes' })).toBeDisabled();
    await user.type(screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' }), ' staged');
    confirm.mockReturnValue(true);
    await user.click(screen.getByRole('button', { name: 'Discard changes' }));
    expect(screen.getByText(parent.title)).toBeVisible();
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();
  });

  it('offers no editing action to viewers', async () => {
    const permissions = await api.getMyPermissions(5);
    vi.mocked(api.getMyPermissions).mockResolvedValue({ ...permissions, edit_requirements: false });
    render(<Harness />);
    expect(await screen.findByRole('table')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Edit mode' })).not.toBeInTheDocument();
    expect(screen.queryByRole('link', { name: /in detail/ })).not.toBeInTheDocument();
  });

  it('retains edits across table queries and warns before leaving the route or reloading', async () => {
    const confirmed = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const router = createMemoryRouter([
      { path: '/demo/requirements', element: <RequirementsHarness globalSearch="" /> },
      { path: '/demo/requirements/9', element: <h1>Requirement detail</h1> },
    ], { initialEntries: ['/demo/requirements'] });
    const user = userEvent.setup();
    render(<RouterProvider router={router} />);
    await user.click(await screen.findByRole('button', { name: 'Edit mode' }));
    await user.type(screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' }), ' staged');
    await filterBy(user, 'Approval', 'Approved');
    expect(screen.queryByRole('textbox', { name: 'Title for REQ-SYS-010' })).not.toBeInTheDocument();
    expect(screen.getByText('1 requirement with unsaved changes')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Remove Approval filter: Approved' }));
    expect(screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' })).toHaveValue('Session security staged');
    const unload = new Event('beforeunload', { cancelable: true });
    expect(window.dispatchEvent(unload)).toBe(false);
    const row = screen.getByRole('textbox', { name: 'Title for REQ-SYS-010' }).closest('tr')!;
    await user.click(within(row).getByRole('link', { name: 'View' }));
    expect(confirmed).toHaveBeenCalledWith(expect.stringContaining('discard unsaved'));
    expect(router.state.location.pathname).toBe('/demo/requirements');
    confirmed.mockReturnValue(true);
    await user.click(within(row).getByRole('link', { name: 'View' }));
    expect(await screen.findByRole('heading', { name: 'Requirement detail' })).toBeVisible();
    expect(api.patchRequirementByProject).not.toHaveBeenCalled();
  });

  it('opens filtered by approval from a ?approval= link', async () => {
    render(<Harness search="?approval=draft" />);
    expect(await screen.findByRole('table')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Remove Approval filter: Draft' })).toBeVisible();
    expect(screen.getByText(parent.title)).toBeInTheDocument();
    expect(screen.queryByText(alpha.title)).not.toBeInTheDocument();
  });

  it('renders List as a contextual review surface with the statement and core metadata', async () => {
    render(<Harness search="?view=list" />);

    expect(await screen.findByRole('list', { name: 'Requirements for review' })).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Columns' })).not.toBeInTheDocument();
    const article = screen.getByRole('heading', { name: alpha.title }).closest('article');
    expect(article).not.toBeNull();
    expect(article!.querySelector('header')).toHaveClass('flex-col', 'sm:flex-row');
    expect(article!.querySelector('dl')).toHaveClass('grid-cols-1', 'sm:grid-cols-2');
    const card = within(article!);
    expect(card.getByText(alpha.description)).toBeInTheDocument();
    expect(card.getByText('REQ-SYS-042')).toBeInTheDocument();
    expect(card.getByText('Ready for review')).toBeInTheDocument();
    expect(card.getByText('APPROVED')).toBeInTheDocument();
    expect(card.getByText('Security')).toBeInTheDocument();
    expect(card.getByText('Test, Analysis')).toBeInTheDocument();
    expect(card.getByText('Alice (alice)')).toBeInTheDocument();
    expect(card.getByRole('link', { name: 'REQ-SYS-010' })).toBeInTheDocument();
    expect(card.getByRole('link', { name: /Duplicate REQ-SYS-042/i })).toBeInTheDocument();
  });

  it('keeps permission-dependent List actions hidden from viewers', async () => {
    vi.mocked(api.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: false,
      approve_versions: false,
      manage_custom_fields: false,
      manage_project_members: false,
      is_project_reviewer: false,
    });
    render(<Harness search="?view=list" />);

    await screen.findByText(alpha.description);
    expect(screen.queryByRole('link', { name: /Duplicate/i })).not.toBeInTheDocument();
    expect(screen.getAllByRole('link', { name: 'View' })).toHaveLength(2);
    expect(screen.getAllByRole('link', { name: 'Edit' })).toHaveLength(2);
  });

  it('applies search and preserves the List empty-result behavior', async () => {
    render(<Harness search="?view=list" globalSearch="does-not-exist" />);

    expect(await screen.findByText('No requirements match filters.')).toBeInTheDocument();
    expect(screen.queryByText(alpha.description)).not.toBeInTheDocument();
  });

  it('filters List results with the shared category filter', async () => {
    const user = userEvent.setup();
    vi.mocked(api.listCategories).mockResolvedValue([
      { id: 3, title: 'Security', description: '', tag: 'SEC', project_id: 5 },
      { id: 8, title: 'Platform', description: '', tag: 'PLAT', project_id: 5 },
    ]);
    vi.mocked(api.listRequirements).mockResolvedValue([
      alpha,
      { ...parent, category_id: 8 },
    ]);
    render(<Harness search="?view=list" />);

    await screen.findByText(alpha.description);
    await filterBy(user, 'Category', 'Security');
    expect(screen.getByText(alpha.description)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(parent.description)).not.toBeInTheDocument());
  });

  it('marks only unapproved requirements by default and explains the markers', async () => {
    vi.mocked(api.listRequirements).mockResolvedValue([
      alpha, parent, { ...alpha, id: 15, reference_code: 'REQ-SYS-015', approval_state: 'reviewed' },
    ]);
    render(<Harness />);
    await screen.findByRole('table');
    const key = (reference: string) =>
      within(screen.getAllByText(reference).find((el) => el.tagName === 'SPAN')!.closest('td')!);

    expect(screen.queryByRole('columnheader', { name: 'Approval' })).not.toBeInTheDocument();
    expect(screen.getByRole('columnheader', { name: 'Status' })).toBeInTheDocument();
    expect(key('REQ-SYS-010').getByRole('img', { name: 'Approval: Draft' })).toBeInTheDocument();
    expect(key('REQ-SYS-015').getByRole('img', { name: 'Approval: Reviewed' })).toBeInTheDocument();
    expect(key('REQ-SYS-042').queryByRole('img')).not.toBeInTheDocument();
    expect(screen.getByText('No icon = Approved')).toBeInTheDocument();
  });

  it('replaces the markers with the Approval column when it is shown', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await screen.findByRole('table');
    await toggleColumn(user, 'Approval');

    expect(screen.getByRole('columnheader', { name: 'Approval' })).toBeInTheDocument();
    expect(screen.getByText('APPROVED')).toBeInTheDocument();
    expect(screen.queryByRole('img', { name: /^Approval:/ })).not.toBeInTheDocument();
    expect(screen.queryByText('No icon = Approved')).not.toBeInTheDocument();
  });

  it('moves the markers to the title when the Key column is hidden', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await screen.findByRole('table');
    await toggleColumn(user, 'Key');

    const cell = screen.getByText(parent.title).closest('td')!;
    expect(within(cell).getByRole('img', { name: 'Approval: Draft' })).toBeInTheDocument();
  });

  it('preserves Table column preferences across List round trips', async () => {
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={['/demo/requirements']}>
        <StatefulModeHarness />
      </MemoryRouter>,
    );

    await screen.findByRole('table');
    await toggleColumn(user, 'Modified');
    expect(screen.queryByRole('columnheader', { name: 'Modified' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Show List' }));
    expect(await screen.findByRole('list', { name: 'Requirements for review' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Show Table' }));
    expect(await screen.findByRole('table')).toBeInTheDocument();
    expect(screen.queryByRole('columnheader', { name: 'Modified' })).not.toBeInTheDocument();
  });

  it('paginates the same result set in List', async () => {
    const user = userEvent.setup();
    const requirements = Array.from({ length: 26 }, (_, index) => ({
      ...alpha,
      id: index + 1,
      current_version_id: index + 101,
      reference_code: `REQ-${String(index + 1).padStart(3, '0')}`,
      title: `Requirement ${index + 1}`,
      description: `Statement ${index + 1}`,
      parent_id: null,
      parent_requirement_ids: [],
    }));
    vi.mocked(api.listRequirements).mockResolvedValue(requirements);
    render(<Harness search="?view=list" />);

    await screen.findByText('Statement 1');
    expect(screen.queryByText('Statement 26')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '2' }));
    expect(await screen.findByText('Statement 26')).toBeInTheDocument();
    expect(screen.queryByText('Statement 1')).not.toBeInTheDocument();
  });

  it('restores List mode from a saved view without losing its table columns', async () => {
    vi.mocked(api.getSavedView).mockResolvedValue({
      ...savedView,
      definition: { ...savedView.definition, filters: {} },
    });
    render(<Harness search="?saved_view=12" />);

    expect(await screen.findByText(alpha.description)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Columns' })).not.toBeInTheDocument();
    expect(api.getSavedView).toHaveBeenCalledWith(5, 12);
  });
});
