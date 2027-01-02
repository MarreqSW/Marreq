import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { UseCaseDetail, UseCaseDocument, UseCaseDraft } from '@/api/types';
import { ApiError } from '@/api/transport';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import ViewUseCasePage from '../ViewUseCasePage';

const mocks = vi.hoisted(() => ({
  useProjectArchived: vi.fn(),
  getUseCase: vi.fn(),
  listUseCaseVersions: vi.fn(),
  getMyPermissions: vi.fn(),
  getUseCaseDraft: vi.fn(),
  applyUseCaseOperations: vi.fn(),
  publishUseCaseDraft: vi.fn(),
  discardUseCaseDraft: vi.fn(),
  deleteUseCase: vi.fn(),
  setUseCaseVersionApproval: vi.fn(),
  listUseCaseLinks: vi.fn(),
  createUseCaseLink: vi.fn(),
  deleteUseCaseLink: vi.fn(),
  clearUseCaseLinkSuspect: vi.fn(),
  listRequirements: vi.fn(),
  listVerificationsByProject: vi.fn(),
  getRequirementByProject: vi.fn(),
  listUseCaseComments: vi.fn(),
  createUseCaseComment: vi.fn(),
  updateComment: vi.fn(),
  listProjectMembers: vi.fn(),
  getUseCaseDraftDiff: vi.fn(),
  getUseCaseVersionDiff: vi.fn(),
}));
vi.mock('@/api/client', async () => ({
  ...mocks,
  ApiError: (await vi.importActual<typeof import('@/api/transport')>('@/api/transport')).ApiError,
}));
vi.mock('@/api/discussions', () => ({ updateComment: mocks.updateComment }));
vi.mock('@/components/useCases/UseCaseFlowView', () => ({
  default: ({ onSelect, selected }: { onSelect: (id: string | null) => void; selected: string | null }) => (
    <div data-testid="use-case-flow">
      <button type="button" onClick={() => onSelect('s_Pick')}>
        flow node 2
      </button>
      <button type="button" onClick={() => onSelect('b_None')}>
        flow node A2
      </button>
      <output>{selected ?? 'none'}</output>
    </div>
  ),
}));
vi.mock('@/hooks/useProjectArchived', () => ({ useProjectArchived: mocks.useProjectArchived }));
vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({ csrfToken: 'csrf', dashboard: { projects: [{ id: 5, name: 'Space Project' }] } }),
}));
vi.mock('react-router-dom', async () => {
  const actual = await vi.importActual<typeof import('react-router-dom')>('react-router-dom');
  return { ...actual, useOutletContext: vi.fn() };
});
import { useOutletContext } from 'react-router-dom';

const doc: UseCaseDocument = {
  schema: 'marreq.use-case.v1',
  title: 'Export requirements',
  primary_actor: 'Engineer',
  secondary_actors: ['Storage service'],
  summary: null,
  preconditions: [],
  main: [
    { id: 's_Open', text: 'User opens the page.' },
    { id: 's_Pick', text: 'User selects requirements.' },
  ],
  branches: [
    {
      id: 'b_None',
      kind: 'alternative',
      title: 'Nothing selected',
      from_step: 's_Pick',
      steps: [{ id: 's_Ask', text: 'System asks again.' }],
      end: { type: 'rejoin', step: 's_Pick' },
    },
  ],
  postconditions: [],
};
const labels = { s_Open: '1', s_Pick: '2', b_None: 'A2', s_Ask: 'A2.1' };

const version = {
  id: 31,
  version_number: 1,
  approval_state: 'draft',
  title: 'Export requirements',
  primary_actor: 'Engineer',
  change_note: null,
  created_by: 1,
  created_by_name: 'Alice Johnson',
  created_at: '2026-10-15T08:00:00',
  reviewed_by: null,
  reviewed_at: null,
  approved_by: null,
  approved_at: null,
  document: doc,
  labels,
};

const detail: UseCaseDetail = {
  id: 7,
  project_id: 5,
  reference_code: 'UC-001',
  title: 'Export requirements',
  created_by: 1,
  created_at: '2026-10-15T08:00:00',
  updated_at: '2026-10-15T08:00:00',
  current_version: version,
  draft: null,
};

const draftDocument: UseCaseDocument = {
  ...doc,
  title: 'Inspect fictional parcels',
  primary_actor: 'Parcel reviewer',
  secondary_actors: ['Sorting station'],
  summary: 'Confirm each fictional parcel is routed correctly.',
  preconditions: [{ id: 'p_Ready', text: 'The staging bin is ready.' }],
  main: [{ id: 's_Setup', text: 'Reviewer scans a sample label.' }],
  branches: [
    {
      id: 'b_Alt1', kind: 'alternative', title: 'Manual lookup', from_step: 's_Setup',
      steps: [{ id: 's_Find', text: 'Reviewer finds the parcel manually.' }],
      end: { type: 'end', outcome: 'success' },
    },
    {
      id: 'b_Err1', kind: 'exception', title: 'Unreadable label', from_step: 's_Setup',
      steps: [{ id: 's_Fail', text: 'Reviewer flags the parcel.' }],
      end: { type: 'end', outcome: 'failure' },
    },
  ],
  postconditions: [{ id: 'q_Done', text: 'The sample is routed.' }],
};
const draftSummary = {
  revision: 2, base_version_id: null, updated_by: 2,
  updated_by_name: 'Fictional Reviewer', updated_at: '2026-10-15T08:00:00',
};
const workingDraft: UseCaseDraft = {
  ...draftSummary, use_case_id: 7, document: draftDocument,
  labels: { p_Ready: 'P1', s_Setup: '1', b_Alt1: 'A1', s_Find: 'A1.1', b_Err1: 'E1', s_Fail: 'E1.1', q_Done: 'Q1' },
};

function loadUnpublished() {
  mocks.getUseCase.mockResolvedValue({ ...detail, current_version: null, draft: draftSummary });
  mocks.listUseCaseVersions.mockResolvedValue([]);
}

function expectNoWrites() {
  for (const write of [
    mocks.applyUseCaseOperations, mocks.publishUseCaseDraft, mocks.discardUseCaseDraft,
    mocks.setUseCaseVersionApproval, mocks.deleteUseCase, mocks.createUseCaseLink,
    mocks.deleteUseCaseLink, mocks.clearUseCaseLinkSuspect, mocks.createUseCaseComment, mocks.updateComment,
  ]) {
    expect(write).not.toHaveBeenCalled();
  }
}

function renderPage() {
  vi.mocked(useOutletContext).mockReturnValue({
    projectId: 5,
    basePath: '/space-project',
    globalSearch: '',
    setGlobalSearch: vi.fn(),
  } satisfies ProjectOutletContext);
  return render(
    <MemoryRouter initialEntries={['/space-project/use-cases/7']}>
      <Routes>
        <Route path="/space-project/use-cases/:useCaseId" element={<ViewUseCasePage />} />
      </Routes>
    </MemoryRouter>,
  );
}

function changed(document: UseCaseDocument, revision: number, effects: unknown[] = []) {
  return { use_case_id: 7, revision, base_version_id: 31, updated_by: 1, updated_by_name: 'Alice', updated_at: '2026-10-15T08:00:00', document, labels, effects };
}

describe('ViewUseCasePage', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.useProjectArchived.mockReturnValue(false);
    mocks.getUseCase.mockResolvedValue(detail);
    mocks.listUseCaseVersions.mockResolvedValue([version]);
    mocks.getMyPermissions.mockResolvedValue({ edit_requirements: true, is_project_reviewer: true });
    mocks.listUseCaseLinks.mockResolvedValue([]);
    mocks.listUseCaseComments.mockResolvedValue([]);
    mocks.listProjectMembers.mockResolvedValue([
      { user_id: 2, role: 2, role_label: 'Author', username: 'dr_smith', name: 'Dr. Smith' },
    ]);
  });

  it('reads the current version with its branches and review action', async () => {
    const user = userEvent.setup();
    renderPage();
    expect(await screen.findByRole('heading', { name: 'Export requirements' })).toBeInTheDocument();
    expect(screen.getByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.getByText('Nothing selected')).toBeInTheDocument();
    expect(screen.getByText('Continues at step 2')).toBeInTheDocument();
    expect(screen.getByText('Storage service')).toBeInTheDocument();

    mocks.setUseCaseVersionApproval.mockResolvedValue({ ...version, approval_state: 'reviewed' });
    await user.click(screen.getByRole('button', { name: 'Mark as reviewed' }));
    expect(mocks.setUseCaseVersionApproval).toHaveBeenCalledWith(5, 7, 31, 'reviewed', 'csrf');
  });

  it('previews every section of a never-published working draft for an authorized reader', async () => {
    loadUnpublished();
    mocks.getMyPermissions.mockResolvedValue({ edit_requirements: false, is_project_reviewer: false });
    mocks.getUseCaseDraft.mockResolvedValue(workingDraft);
    renderPage();

    expect(await screen.findByRole('heading', { name: draftDocument.title })).toBeInTheDocument();
    expect(screen.getByText('Unpublished working draft')).toBeInTheDocument();
    for (const snippet of [
      'Parcel reviewer', 'Sorting station', 'Confirm each fictional parcel is routed correctly.',
      'The staging bin is ready.', 'Reviewer scans a sample label.', 'Manual lookup', 'Unreadable label',
      'Reviewer finds the parcel manually.', 'Reviewer flags the parcel.', 'The sample is routed.',
    ]) {
      expect(screen.getAllByText(snippet).length).toBeGreaterThan(0);
    }
    expect(screen.queryByText(/^v[0-9]+$/)).not.toBeInTheDocument();
    expect(screen.queryByText('Draft', { exact: true })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /continue editing|publish|mark as reviewed|approve/i })).toBeNull();
    expect(mocks.getUseCaseDraft).toHaveBeenCalledExactlyOnceWith(5, 7);
    expectNoWrites();
  });

  it('shows the published version first and switches explicitly between draft, history and current', async () => {
    const user = userEvent.setup();
    const current = { ...version, id: 32, version_number: 2 };
    const summary = { ...draftSummary, base_version_id: 32 };
    mocks.getUseCase.mockImplementation(async (_project, _id, versionId) => ({
      ...detail,
      current_version: versionId === 31 ? version : current,
      draft: summary,
    }));
    mocks.listUseCaseVersions.mockResolvedValue([current, version]);
    mocks.getUseCaseDraft.mockResolvedValue({ ...workingDraft, ...summary });
    renderPage();

    expect(await screen.findByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.queryByText('Reviewer scans a sample label.')).toBeNull();
    expect(mocks.getUseCaseDraft).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'View draft' }));
    expect(await screen.findByText('Reviewer scans a sample label.')).toBeInTheDocument();
    expect(screen.queryByText('User selects requirements.')).toBeNull();
    expect(screen.queryByRole('button', { name: /^(mark as reviewed|approve|publish version)$/i })).toBeNull();
    expect(screen.getByRole('button', { name: /continue editing/i })).toBeInTheDocument();

    await user.click(screen.getByRole('link', { name: 'v1' }));
    expect(await screen.findByText(/Viewing version 1/)).toBeInTheDocument();
    expect(screen.getByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'View draft' })).toBeNull();
    expect(screen.queryByText('Reviewer scans a sample label.')).toBeNull();

    await user.click(screen.getByRole('link', { name: 'View current' }));
    expect(await screen.findByRole('button', { name: 'View draft' })).toBeInTheDocument();
    expect(screen.getByText('User selects requirements.')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'View draft' }));
    expect(await screen.findByText('Reviewer scans a sample label.')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'View published' }));
    expect(screen.getByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.queryByText('Reviewer scans a sample label.')).toBeNull();
    expectNoWrites();
  });

  it('shows the author and timestamp returned with the previewed revision', async () => {
    const user = userEvent.setup();
    const summary = { ...draftSummary, base_version_id: 31 };
    const newerDraft = {
      ...workingDraft,
      ...summary,
      revision: 3,
      updated_by: 3,
      updated_by_name: 'Second Fictional Reviewer',
      updated_at: '2026-10-16T10:00:00',
    };
    mocks.getUseCase.mockResolvedValue({ ...detail, draft: summary });
    let finish!: (draft: UseCaseDraft) => void;
    mocks.getUseCaseDraft.mockReturnValue(new Promise<UseCaseDraft>((resolve) => { finish = resolve; }));
    renderPage();

    expect(await screen.findByText(/Last change by Fictional Reviewer/)).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'View draft' }));
    expect(await screen.findByText('Loading working draft…')).toBeVisible();
    expect(screen.queryByText(/Last change by Fictional Reviewer/)).toBeNull();
    await act(async () => finish(newerDraft));

    expect(await screen.findByText('Reviewer scans a sample label.')).toBeVisible();
    const attribution = screen.getByText(/Last change by Second Fictional Reviewer/);
    expect(attribution).toBeVisible();
    expect(attribution.querySelector('time')).toHaveAttribute('datetime', newerDraft.updated_at);
    expect(screen.queryByText(/Last change by Fictional Reviewer/)).toBeNull();
    expectNoWrites();
  });

  it('pauses a comment edit during preview and saves the pending text only after returning', async () => {
    const user = userEvent.setup();
    mocks.getUseCase.mockResolvedValue({ ...detail, draft: { ...draftSummary, base_version_id: 31 } });
    mocks.getUseCaseDraft.mockResolvedValue({ ...workingDraft, base_version_id: 31 });
    mocks.listUseCaseComments.mockResolvedValue([
      {
        id: 12, use_case_id: 7, use_case_version_id: 31, revision: 4,
        element_id: 's_Pick', element_label: '2', author_id: 2, author_name: 'Dr. Smith',
        body: 'Saved comment.', created_at: '2026-10-15T08:00:00', can_edit: true, can_delete: true,
      },
      {
        id: 13, use_case_id: 7, use_case_version_id: null, revision: 1,
        element_id: 's_Setup', element_label: '1', author_id: 2, author_name: 'Dr. Smith',
        body: 'Preview step comment.', created_at: '2026-10-15T08:01:00',
      },
    ]);
    mocks.updateComment.mockResolvedValue({ revision: 5, body: 'Pending edit.', updated_at: null });
    renderPage();

    await user.click(await screen.findByRole('button', { name: '1 comment on 2' }));
    await user.click(screen.getByText('Comment actions'));
    await user.click(screen.getByRole('button', { name: 'Edit' }));
    const input = screen.getByRole('combobox', { name: 'Edit comment' });
    await user.clear(input);
    await user.type(input, 'Pending edit.');
    await user.type(screen.getByRole('combobox', { name: 'Add a comment' }), 'Pending new comment.');

    await user.click(screen.getByRole('button', { name: 'View draft' }));
    expect(await screen.findByText('Reviewer scans a sample label.')).toBeVisible();
    expect(screen.getByText('Saved comment.')).toBeVisible();
    expect(screen.queryByRole('combobox', { name: 'Edit comment' })).toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Add a comment' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    await user.click(screen.getByRole('button', { name: '1 comment on 1' }));
    expect(screen.getByText('Preview step comment.')).toBeVisible();
    expectNoWrites();

    await user.click(screen.getByRole('button', { name: 'View published' }));
    expect(screen.getByText('On Step 2')).toBeVisible();
    expect(screen.getByRole('combobox', { name: 'Edit comment' })).toHaveValue('Pending edit.');
    expect(screen.getByRole('combobox', { name: 'Add a comment' })).toHaveValue('Pending new comment.');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(mocks.updateComment).toHaveBeenCalledExactlyOnceWith(
      { projectId: 5, parentId: 7, resource: 'use-cases' }, 12, 4, 'Pending edit.', 'csrf',
    );
    expect(await screen.findByText('Pending edit.')).toBeVisible();
  });

  it('does not replace the published version when an abandoned preview finishes loading', async () => {
    const user = userEvent.setup();
    mocks.getUseCase.mockResolvedValue({ ...detail, draft: { ...draftSummary, base_version_id: 31 } });
    mocks.getMyPermissions.mockResolvedValue({ edit_requirements: false, is_project_reviewer: false });
    let finish!: (draft: UseCaseDraft) => void;
    mocks.getUseCaseDraft.mockReturnValue(new Promise<UseCaseDraft>((resolve) => { finish = resolve; }));
    renderPage();

    await user.click(await screen.findByRole('button', { name: 'View draft' }));
    expect(await screen.findByText('Loading working draft…')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'View published' }));
    await act(async () => { finish(workingDraft); });
    expect(await screen.findByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.queryByText('Reviewer scans a sample label.')).toBeNull();
    expect(screen.queryByRole('button', { name: /continue editing/i })).toBeNull();
    expectNoWrites();
  });

  it('loads an archived draft read-only even if the account can normally edit', async () => {
    mocks.useProjectArchived.mockReturnValue(true);
    loadUnpublished();
    let finish!: (draft: UseCaseDraft) => void;
    mocks.getUseCaseDraft.mockReturnValue(new Promise<UseCaseDraft>((resolve) => { finish = resolve; }));
    renderPage();

    expect(await screen.findByText('Loading working draft…')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /continue editing|delete|publish/i })).toBeNull();
    finish(workingDraft);
    expect(await screen.findByText('Reviewer scans a sample label.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /continue editing|delete|publish/i })).toBeNull();
    expectNoWrites();
  });

  it('distinguishes a saved draft without steps from missing and denied drafts', async () => {
    loadUnpublished();
    mocks.getUseCaseDraft.mockResolvedValue({
      ...workingDraft, document: { ...draftDocument, summary: null, preconditions: [], main: [], branches: [], postconditions: [] },
    });
    const empty = renderPage();
    expect(await screen.findByText('No steps yet.')).toBeInTheDocument();
    expect(screen.getByText('Unpublished working draft')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).toBeNull();
    empty.unmount();

    mocks.getUseCaseDraft.mockResolvedValue(null);
    const missing = renderPage();
    expect(await screen.findByText('The working draft is no longer available.')).toBeInTheDocument();
    missing.unmount();

    mocks.getUseCaseDraft.mockRejectedValue(new ApiError(403, 'Forbidden'));
    renderPage();
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not load the working draft.');
    expect(screen.queryByText('No steps yet.')).toBeNull();
    expectNoWrites();
  });

  it('does not request a draft for a published use case without one', async () => {
    renderPage();
    expect(await screen.findByText('User selects requirements.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'View draft' })).toBeNull();
    expect(mocks.getUseCaseDraft).not.toHaveBeenCalled();
    expectNoWrites();
  });

  it('edits from the current version, opening the draft on the first change', async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole('button', { name: /^(edit )?Edit$/ }));
    expect(await screen.findByText(/based on v1/)).toBeInTheDocument();
    expect(mocks.getUseCaseDraft).not.toHaveBeenCalled();

    const edited = { ...doc, main: [doc.main[0]!, { id: 's_Pick', text: 'User picks requirements.' }] };
    mocks.applyUseCaseOperations.mockResolvedValue(changed(edited, 1));
    const step = screen.getByLabelText('Step 2');
    await user.clear(step);
    await user.type(step, 'User picks requirements.');
    await user.tab();
    await waitFor(() =>
      expect(mocks.applyUseCaseOperations).toHaveBeenCalledWith(
        5,
        7,
        null,
        [{ op: 'update_text', id: 's_Pick', text: 'User picks requirements.' }],
        'csrf',
      ),
    );
    expect(await screen.findByText(/all changes saved/)).toBeInTheDocument();

    // Undo sends the inverse against the new revision.
    mocks.applyUseCaseOperations.mockResolvedValue(changed(doc, 2));
    await user.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() =>
      expect(mocks.applyUseCaseOperations).toHaveBeenLastCalledWith(
        5,
        7,
        1,
        [{ op: 'update_text', id: 's_Pick', text: 'User selects requirements.' }],
        'csrf',
      ),
    );
  });

  it('does not say that all is saved after a failed change, even if the next one is saved', async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole('button', { name: /^(edit )?Edit$/ }));
    await screen.findByText(/based on v1/);
    const typeIn = async (label: string, text: string) => {
      await user.clear(screen.getByLabelText(label));
      await user.type(screen.getByLabelText(label), text);
      await user.tab();
    };
    const [first, second] = [doc.main[0]!, doc.main[1]!];

    mocks.applyUseCaseOperations.mockRejectedValueOnce(new ApiError(502, 'Bad gateway'));
    await typeIn('Step 1', 'Lost text.');
    expect(await screen.findByRole('alert')).toHaveTextContent('A change was not saved: Bad gateway');

    const saved = { ...doc, main: [first, { ...second, text: 'Saved text.' }, ...doc.main.slice(2)] };
    mocks.applyUseCaseOperations.mockResolvedValueOnce(changed(saved, 1));
    await typeIn('Step 2', 'Saved text.');
    await waitFor(() => expect(mocks.applyUseCaseOperations).toHaveBeenCalledTimes(2));
    expect(await screen.findByText(/some changes are not saved/)).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('A change was not saved');
    expect(screen.getByRole('button', { name: /publish version/i })).toBeDisabled();

    const both = { ...saved, main: [{ ...first, text: 'Lost text.' }, ...saved.main.slice(1)] };
    mocks.applyUseCaseOperations.mockResolvedValueOnce(changed(both, 2));
    await user.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText(/all changes saved/)).toBeInTheDocument();
    expect(mocks.applyUseCaseOperations).toHaveBeenLastCalledWith(
      5, 7, 1, [{ op: 'update_text', id: first.id, text: 'Lost text.' }], 'csrf',
    );
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('asks what to do with dependent branches before deleting a step', async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole('button', { name: /^(edit )?Edit$/ }));
    mocks.applyUseCaseOperations.mockRejectedValueOnce(
      new ApiError(422, 'has dependents', {
        code: 'element_has_dependents',
        element_id: 's_Pick',
        element_label: '2',
        branches: [{ id: 'b_None', label: 'A2', title: 'Nothing selected' }],
      }),
    );
    const row = screen.getByLabelText('Step 2').closest('[data-element-id]') as HTMLElement;
    await user.click(within(row).getByRole('button', { name: 'More actions' }));
    await user.click(screen.getByRole('menuitem', { name: /Delete step$/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Delete step 2?' });
    expect(within(dialog).getByText(/Nothing selected/)).toBeInTheDocument();

    mocks.applyUseCaseOperations.mockResolvedValue(changed({ ...doc, main: [doc.main[0]!], branches: [] }, 1));
    await user.click(within(dialog).getByRole('radio', { name: /delete it too/i }));
    await user.click(within(dialog).getByRole('button', { name: /delete step/i }));
    await waitFor(() =>
      expect(mocks.applyUseCaseOperations).toHaveBeenLastCalledWith(
        5,
        7,
        null,
        [{ op: 'remove_element', id: 's_Pick', dependents: 'cascade' }],
        'csrf',
      ),
    );
  });

  it('reports a stale draft and publishes the current one', async () => {
    const user = userEvent.setup();
    mocks.getUseCase.mockResolvedValue({
      ...detail,
      draft: { revision: 4, base_version_id: 31, updated_by: 2, updated_by_name: 'Dr. Smith', updated_at: '2026-10-15T08:00:00' },
    });
    mocks.getUseCaseDraft.mockResolvedValue(changed(doc, 4));
    renderPage();
    expect(await screen.findByText(/A draft of the next version is in progress/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /continue editing/i }));
    expect(await screen.findByText(/all changes saved/)).toBeInTheDocument();

    mocks.applyUseCaseOperations.mockRejectedValueOnce(
      new ApiError(409, 'stale', {
        code: 'stale_revision',
        current: { revision: 5, updated_by_name: 'Dr. Smith', updated_at: '2026-10-15T08:00:00' },
      }),
    );
    await user.type(screen.getByLabelText('Step 1'), '!');
    await user.tab();
    expect(await screen.findByText(/Someone else changed this draft \(Dr. Smith/)).toBeInTheDocument();
    expect(screen.queryByText(/all changes saved/)).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /publish version/i })).toBeDisabled();

    mocks.getUseCaseDraft.mockResolvedValue(changed(doc, 5));
    await user.click(screen.getByRole('button', { name: 'Reload the draft' }));
    expect(await screen.findByText(/all changes saved/)).toBeInTheDocument();
    // The text that was not saved is gone from the field too.
    expect(screen.getByLabelText('Step 1')).toHaveValue(doc.main[0]!.text);

    mocks.publishUseCaseDraft.mockResolvedValue({ version: { ...version, version_number: 2 } });
    await user.click(screen.getByRole('button', { name: /publish version/i }));
    const dialog = await screen.findByRole('dialog', { name: 'Publish version 2' });
    await user.type(within(dialog).getByRole('textbox'), 'Tightened step 1');
    await user.click(within(dialog).getByRole('button', { name: 'Publish' }));
    await waitFor(() =>
      expect(mocks.publishUseCaseDraft).toHaveBeenCalledWith(5, 7, 5, 'Tightened step 1', 'csrf'),
    );
  });

  it('shows links on their steps, opens a requirement beside the page and links new ones', async () => {
    const user = userEvent.setup();
    const link = {
      id: 3,
      element_id: 's_Pick',
      element_label: '2',
      target_type: 'requirement',
      requirement_id: 11,
      verification_id: null,
      target_reference_code: 'REQ-EXP-004',
      target_title: 'Export a selection',
      rationale: null,
      suspect: true,
      suspect_at: '2026-10-15T08:00:00',
      suspect_reason: 'Requirement updated',
      linked_requirement_version_id: 40,
      current_requirement_version_id: 41,
      created_by: 1,
      created_at: '2026-10-15T08:00:00',
    };
    mocks.listUseCaseLinks.mockResolvedValue([link]);
    mocks.getRequirementByProject.mockResolvedValue({
      id: 11,
      reference_code: 'REQ-EXP-004',
      title: 'Export a selection',
      description: 'The system shall export **selected** requirements.',
      approval_state: 'approved',
    });
    renderPage();

    const panel = await screen.findByText('Related artifacts');
    const aside = panel.closest('div.rounded-lg') as HTMLElement;
    expect(within(aside).getByText('step 2')).toBeInTheDocument();
    expect(within(aside).getByText(/Changed since linked · Requirement updated/)).toBeInTheDocument();

    // The chip on step 2 opens the requirement in a side panel.
    const row = screen.getByText('User selects requirements.').closest('[data-element-id]') as HTMLElement;
    await user.click(within(row).getByRole('button', { name: /REQ-EXP-004/ }));
    const peek = await screen.findByRole('complementary', { name: 'Requirement REQ-EXP-004' });
    expect(await within(peek).findByText('selected')).toBeInTheDocument();
    expect(within(peek).getByRole('link', { name: /open requirement/i })).toHaveAttribute(
      'href',
      '/space-project/requirements/11',
    );
    await user.click(within(peek).getByRole('button', { name: 'Close' }));

    // Clear the suspect flag.
    mocks.clearUseCaseLinkSuspect.mockResolvedValue({ status: 'ok', cleared: true });
    await user.click(within(aside).getByRole('button', { name: 'Clear' }));
    expect(mocks.clearUseCaseLinkSuspect).toHaveBeenCalledWith(5, 7, 3, 'csrf');

    // Link a verification to step 1.
    mocks.listRequirements.mockResolvedValue([]);
    mocks.listVerificationsByProject.mockResolvedValue([
      { id: 21, reference_code: 'TEST-EXP-002', name: 'Export round trip' },
    ]);
    mocks.createUseCaseLink.mockResolvedValue({ ...link, id: 4 });
    await user.click(screen.getByRole('button', { name: 'Link a requirement or verification' }));
    const dialog = await screen.findByRole('dialog', { name: 'Link a requirement or verification' });
    await user.selectOptions(within(dialog).getByRole('combobox'), 's_Open');
    await user.click(within(dialog).getByRole('radio', { name: 'Verification' }));
    await user.click(await within(dialog).findByRole('option', { name: /TEST-EXP-002/ }));
    await user.click(within(dialog).getByRole('button', { name: 'Link' }));
    await waitFor(() =>
      expect(mocks.createUseCaseLink).toHaveBeenCalledWith(
        5,
        7,
        { element_id: 's_Open', verification_id: 21, rationale: null },
        'csrf',
      ),
    );
  });

  it('comments on a step with mentions and reviews the changes between versions', async () => {
    const user = userEvent.setup();
    const v2 = { ...version, id: 32, version_number: 2 };
    mocks.getUseCase.mockResolvedValue({ ...detail, current_version: v2 });
    mocks.listUseCaseVersions.mockResolvedValue([v2, version]);
    mocks.listUseCaseComments.mockResolvedValue([
      {
        id: 1,
        use_case_id: 7,
        use_case_version_id: 31,
        element_id: 's_Pick',
        element_label: '2',
        author_id: 2,
        author_name: 'Dr. Smith',
        body: 'Is @dr_smith right here?',
        created_at: '2026-10-15T08:00:00',
      },
    ]);
    renderPage();

    // The step shows its comment count; clicking it filters the discussion to that step.
    await user.click(await screen.findByRole('button', { name: '1 comment on 2' }));
    const discussion = document.getElementById('discussion') as HTMLElement;
    expect(within(discussion).getByText('On Step 2')).toBeInTheDocument();
    expect(within(discussion).getByTitle('Dr. Smith')).toHaveTextContent('@dr_smith');

    mocks.createUseCaseComment.mockResolvedValue({
      id: 2,
      use_case_id: 7,
      use_case_version_id: 32,
      element_id: 's_Pick',
      element_label: '2',
      author_id: 1,
      author_name: 'Alice',
      body: 'Yes.',
      created_at: '2026-10-15T09:00:00',
    });
    await user.type(within(discussion).getByRole('combobox', { name: 'Add a comment' }), 'Yes.');
    await user.click(within(discussion).getByRole('button', { name: 'Add comment' }));
    expect(mocks.createUseCaseComment).toHaveBeenCalledWith(
      5,
      7,
      { body: 'Yes.', use_case_version_id: 32, element_id: 's_Pick' },
      'csrf',
    );
    expect(await within(discussion).findByText('Yes.')).toBeInTheDocument();

    // Review changes: v1 → v2 with badges and the word diff.
    mocks.getUseCaseVersionDiff.mockResolvedValue({
      from: { version_id: 31, version_number: 1, draft_revision: null },
      to: { version_id: 32, version_number: 2, draft_revision: null },
      summary: { added: 0, removed: 0, edited: 1, moved: 1, rebranched: 0 },
      header: {},
      elements: [
        {
          id: 's_Pick',
          kind: 'step',
          changes: ['edited', 'moved'],
          old: { list: 'main', label: '3', text: 'User picks.' },
          new: { list: 'main', label: '2', text: 'User selects.' },
          text_diff: [
            { op: 'equal', text: 'User ' },
            { op: 'delete', text: 'picks' },
            { op: 'insert', text: 'selects' },
            { op: 'equal', text: '.' },
          ],
        },
      ],
    });
    await user.click(screen.getByRole('tab', { name: /review changes/i }));
    expect(await screen.findByText('1 Edited')).toBeInTheDocument();
    expect(mocks.getUseCaseVersionDiff).toHaveBeenCalledWith(5, 7, 31, 32, false);
    expect(screen.getByText('3 → 2')).toBeInTheDocument();
    expect(screen.getByText('picks').tagName).toBe('DEL');
    expect(screen.getByText('selects').tagName).toBe('INS');
  });

  it('switches to the flow view and back to the selected step', async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole('tab', { name: /flow/i }));
    const flow = screen.getByTestId('use-case-flow');
    await user.click(within(flow).getByRole('button', { name: 'flow node 2' }));
    expect(screen.getByText('Selected: 2')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /show in document/i }));
    expect(screen.getByRole('tab', { name: /document/i })).toHaveAttribute('aria-selected', 'true');
    expect(screen.queryByTestId('use-case-flow')).not.toBeInTheDocument();

    // A branch selected in the flow is the document's selected branch too.
    await user.click(screen.getByRole('tab', { name: /flow/i }));
    await user.click(within(screen.getByTestId('use-case-flow')).getByRole('button', { name: 'flow node A2' }));
    expect(screen.getByText('Selected: A2')).toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: /document/i }));
    expect(screen.getByText('Nothing selected').closest('[id^="branch-"]')).toHaveClass('ring-2');
  });
});
