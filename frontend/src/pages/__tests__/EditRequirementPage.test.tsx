import { cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useOutletContext } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import { EDIT_APPROVED_CONFIRM_MESSAGE, resetApprovedEditPromptsForTests, setEditApprovedAck } from '@/utils/confirmEditApprovedRequirement';
import EditRequirementPage from '../EditRequirementPage';
import { transition } from '@/test/workflowFixtures';

vi.mock('@/api/client');

vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({
    csrfToken: 'csrf-test',
    dashboard: {
      user: { id: 7, username: 'author' },
      projects: [{ id: 5, name: 'Space Project' }],
    },
    refresh: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock('react-router-dom', async () => {
  const actual = await vi.importActual<typeof import('react-router-dom')>('react-router-dom');
  return {
    ...actual,
    useOutletContext: vi.fn(),
  };
});

/**
 * The page loads about ten resources before it renders, which can take more
 * than Testing Library's default 1 s on a busy CI runner (issue #345).
 */
const LOADED = { timeout: 5000 };

describe('EditRequirementPage rationale', { timeout: 15_000 }, () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(apiClient.listAttachments).mockResolvedValue([]);
    vi.mocked(apiClient.getProjectStorage).mockRejectedValue(new Error('not needed'));
    vi.mocked(useOutletContext).mockReturnValue({
      projectId: 5,
      basePath: '/space-project',
      globalSearch: '',
      setGlobalSearch: vi.fn(),
    } satisfies ProjectOutletContext);
    vi.mocked(apiClient.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: true,
      approve_versions: true,
      is_project_reviewer: true,
      manage_custom_fields: true,
      manage_project_members: true,
    });
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      id: 4,
      current_version_id: 30,
      title: 'Power mode',
      description: 'The system shall provide 500W.',
      status_id: 13,
      author_id: 7,
      reviewer_id: 9,
      reference_code: 'REQ-PWR-001',
      category_id: 11,
      parent_id: null,
      creation_date: '2026-01-01T00:00:00Z',
      update_date: '2026-01-03T00:00:00Z',
      deadline_date: null,
      applicability_id: 12,
      justification: 'Customer power budget',
      project_id: 5,
      approval_state: 'draft',
      approved_by: null,
      approved_at: null,
      verification_method_ids: [14],
      custom_fields: [],
      trace_summary: {
        child_ids: [],
        linked_test_ids: [],
        parent_links: [],
      },
    });
    vi.mocked(apiClient.listRequirementVersionsByProject).mockResolvedValue([]);
    vi.mocked(apiClient.listRequirementStatuses).mockResolvedValue([
      {
        id: 13,
        title: 'Draft',
        description: '',
        tag: 'DRAFT',
        project_id: 5,
        is_system: true,
        tag_color: null,
      },
    ]);
    vi.mocked(apiClient.listVerificationStatuses).mockResolvedValue([]);
    vi.mocked(apiClient.listCategories).mockResolvedValue([
      { id: 11, title: 'General', description: '', tag: 'GEN', project_id: 5 },
    ]);
    vi.mocked(apiClient.listApplicability).mockResolvedValue([
      { id: 12, title: 'All', description: '', tag: 'ALL', project_id: 5 },
    ]);
    vi.mocked(apiClient.listProjectMembers).mockResolvedValue([
      { user_id: 7, role: 3, role_label: 'Author', username: 'author', name: 'Author' },
      { user_id: 9, role: 2, role_label: 'Reviewer', username: 'reviewer', name: 'Reviewer' },
    ]);
    vi.mocked(apiClient.listRequirements).mockResolvedValue([]);
    vi.mocked(apiClient.listVerifications).mockResolvedValue([]);
    vi.mocked(apiClient.listUsersOptional).mockResolvedValue(null);
    vi.mocked(apiClient.listRequirementComments).mockResolvedValue([]);
    vi.mocked(apiClient.listRequirementVersionLinkTypes).mockResolvedValue(['derives-from']);
    vi.mocked(apiClient.getProjectReviewers).mockResolvedValue({ user_ids: [9] });
    vi.mocked(apiClient.patchRequirementByProject).mockImplementation(() => apiClient.getRequirementByProject(5, 4));
    sessionStorage.clear();
    resetApprovedEditPromptsForTests();
    window.confirm = vi.fn(() => true);
  });

  afterEach(() => {
    // Unmount first: Testing Library's own cleanup runs after this hook, and a
    // still-mounted page could mark the requirement as prompted after the reset.
    cleanup();
    sessionStorage.clear();
    resetApprovedEditPromptsForTests();
  });

  // Issue #373: the button deletes permanently, so it must not say "Archive".
  it('labels the permanent delete as Delete requirement', async () => {
    render(
      <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
        <Routes>
          <Route
            path="/:projectSlug/requirements/:requirementId/edit"
            element={<EditRequirementPage />}
          />
        </Routes>
      </MemoryRouter>,
    );
    expect(
      await screen.findByRole('button', { name: /delete requirement/i }, LOADED),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /archive/i })).not.toBeInTheDocument();
  });

  it('patches justification when rationale is edited', async () => {
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
        <Routes>
          <Route
            path="/:projectSlug/requirements/:requirementId/edit"
            element={<EditRequirementPage />}
          />
        </Routes>
      </MemoryRouter>,
    );

    const rationale = await screen.findByLabelText('Rationale (optional)', {}, LOADED);
    expect(rationale).toHaveValue('Customer power budget');

    await user.clear(rationale);
    await user.type(rationale, 'From analysis');
    await user.click(screen.getByRole('button', { name: /save requirement/i }));

    await waitFor(() =>
      expect(apiClient.patchRequirementByProject).toHaveBeenCalledWith(
        5,
        4,
        { justification: 'From analysis', expected_version_id: 30, expected_approval_state: 'draft' },
        'csrf-test',
      ),
      LOADED,
    );
  });

  it('hides the comment composer when the latest version is approved', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      id: 4,
      current_version_id: 30,
      title: 'Power mode',
      description: 'The system shall provide 500W.',
      status_id: 13,
      author_id: 7,
      reviewer_id: 9,
      reference_code: 'REQ-PWR-001',
      category_id: 11,
      parent_id: null,
      creation_date: '2026-01-01T00:00:00Z',
      update_date: '2026-01-03T00:00:00Z',
      deadline_date: null,
      applicability_id: 12,
      justification: 'Customer power budget',
      project_id: 5,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-01-03T00:00:00Z',
      verification_method_ids: [14],
      custom_fields: [],
      trace_summary: {
        child_ids: [],
        linked_test_ids: [],
        parent_links: [],
      },
    });
    vi.mocked(apiClient.listRequirementVersionsByProject).mockResolvedValue([
      {
        id: 30,
        requirement_id: 4,
        title: 'Power mode',
        description: 'The system shall provide 500W.',
        status_id: 13,
        author_id: 7,
        reviewer_id: 9,
        category_id: 11,
        applicability_id: 12,
        justification: 'Customer power budget',
        deadline_date: null,
        created_at: '2026-01-03T00:00:00Z',
        approval_state: 'approved',
        approved_by: 9,
        approved_at: '2026-01-03T00:00:00Z',
        custom_fields: [],
        verification_method_ids: [14],
      },
    ]);

    render(
      <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
        <Routes>
          <Route
            path="/:projectSlug/requirements/:requirementId/edit"
            element={<EditRequirementPage />}
          />
        </Routes>
      </MemoryRouter>,
    );

    expect(
      await screen.findByText('Comments are locked on this approved version.', {}, LOADED),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /add comment/i })).not.toBeInTheDocument();
    // The prompt comes from a passive effect that can run after the text is
    // on screen, so wait for it rather than asserting at once (issue #345).
    await waitFor(() => expect(window.confirm).toHaveBeenCalledWith(EDIT_APPROVED_CONFIRM_MESSAGE), LOADED);
  });

  it('leaves the editor when the approved-edit warning is cancelled', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      id: 4,
      current_version_id: 30,
      title: 'Power mode',
      description: 'The system shall provide 500W.',
      status_id: 13,
      author_id: 7,
      reviewer_id: 9,
      reference_code: 'REQ-PWR-001',
      category_id: 11,
      parent_id: null,
      creation_date: '2026-01-01T00:00:00Z',
      update_date: '2026-01-03T00:00:00Z',
      deadline_date: null,
      applicability_id: 12,
      justification: 'Customer power budget',
      project_id: 5,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-01-03T00:00:00Z',
      verification_method_ids: [14],
      custom_fields: [],
      trace_summary: {
        child_ids: [],
        linked_test_ids: [],
        parent_links: [],
      },
    });
    vi.mocked(window.confirm).mockReturnValue(false);

    render(
      <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
        <Routes>
          <Route
            path="/:projectSlug/requirements/:requirementId/edit"
            element={<EditRequirementPage />}
          />
          <Route
            path="/:projectSlug/requirements/:requirementId"
            element={<div>requirement view</div>}
          />
        </Routes>
      </MemoryRouter>,
    );

    expect(await screen.findByText('requirement view', {}, LOADED)).toBeInTheDocument();
    expect(window.confirm).toHaveBeenCalledWith(EDIT_APPROVED_CONFIRM_MESSAGE);
  });

  it('skips the approved-edit prompt when a prior confirm ack is present', async () => {
    setEditApprovedAck(4);
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      id: 4,
      current_version_id: 30,
      title: 'Power mode',
      description: 'The system shall provide 500W.',
      status_id: 13,
      author_id: 7,
      reviewer_id: 9,
      reference_code: 'REQ-PWR-001',
      category_id: 11,
      parent_id: null,
      creation_date: '2026-01-01T00:00:00Z',
      update_date: '2026-01-03T00:00:00Z',
      deadline_date: null,
      applicability_id: 12,
      justification: 'Customer power budget',
      project_id: 5,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-01-03T00:00:00Z',
      verification_method_ids: [14],
      custom_fields: [],
      trace_summary: {
        child_ids: [],
        linked_test_ids: [],
        parent_links: [],
      },
    });

    render(
      <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
        <Routes>
          <Route
            path="/:projectSlug/requirements/:requirementId/edit"
            element={<EditRequirementPage />}
          />
        </Routes>
      </MemoryRouter>,
    );

    expect(
      await screen.findByText('Comments are locked on this approved version.', {}, LOADED),
    ).toBeInTheDocument();
    // Wait until the prompt effect has run (it consumes the ack); only then
    // does "not called" show the ack skipped the prompt (issue #345).
    await waitFor(() => expect(sessionStorage.getItem('marreq-edit-approved-ack:4')).toBeNull(), LOADED);
    expect(window.confirm).not.toHaveBeenCalled();
  });

  describe('with the requirement workflow on', () => {
    function renderEditor() {
      render(
        <MemoryRouter initialEntries={['/space-project/requirements/4/edit']}>
          <Routes>
            <Route path="/:projectSlug/requirements/:requirementId/edit" element={<EditRequirementPage />} />
          </Routes>
        </MemoryRouter>,
      );
    }

    beforeEach(() => {
      // A failed save keeps a local draft; start each case without one.
      localStorage.clear();
      vi.mocked(apiClient.listRequirementStatuses).mockResolvedValue([
        { id: 13, title: 'Verified', description: '', tag: 'VER', project_id: 5, is_system: false, tag_color: '#16a34a' },
        { id: 20, title: 'In review', description: '', tag: 'REV', project_id: 5, is_system: false, tag_color: '#d97706' },
        { id: 22, title: 'Approved', description: '', tag: 'APP', project_id: 5, is_system: false, tag_color: '#2563eb' },
      ]);
      vi.mocked(apiClient.getRequirementTransitions).mockResolvedValue({
        requirement_id: 4,
        status_id: 13,
        current_version_id: 30,
        workflow_enabled: true,
        moves: [],
        edit_outcomes: [
          transition(4, '13', '20', 'edit', 'Substantive'),
          transition(5, '13', '22', 'edit', 'Editorial', { reviewers_only: true, requires_reason: true }),
        ],
      });
    });

    it('asks the change kind before saving and sends it with the patch', async () => {
      const user = userEvent.setup();
      renderEditor();
      const rationale = await screen.findByLabelText('Rationale (optional)', {}, LOADED);
      expect(screen.getByText('Saving creates a new version: you choose which kind of change it is.')).toBeInTheDocument();
      await user.type(rationale, ' (updated)');
      await user.click(screen.getByRole('button', { name: /save requirement/i }));

      const dialog = await screen.findByRole('dialog', { name: 'Save changes to REQ-PWR-001' });
      expect(apiClient.patchRequirementByProject).not.toHaveBeenCalled();
      expect(within(dialog).getByText(/This requirement is Verified/)).toBeInTheDocument();
      const save = within(dialog).getByRole('button', { name: 'Save version' });
      expect(save).toBeDisabled();

      await user.click(within(dialog).getByRole('radio', { name: /Editorial/ }));
      expect(within(dialog).getByText(/Goes to Approved · reviewers only · reason required/)).toBeInTheDocument();
      expect(save).toBeDisabled();
      await user.type(within(dialog).getByLabelText('Reason (required)'), 'Typo in the unit');
      await user.click(save);

      await waitFor(() =>
        expect(apiClient.patchRequirementByProject).toHaveBeenCalledWith(
          5,
          4,
          {
            justification: 'Customer power budget (updated)',
            change_kind: 'Editorial',
            change_reason: 'Typo in the unit',
            expected_version_id: 30,
            expected_approval_state: 'draft',
          },
          'csrf-test',
        ),
        LOADED,
      );
    });

    it('shows a workflow rule refused by the server in the dialog', async () => {
      vi.mocked(apiClient.patchRequirementByProject).mockRejectedValue(
        new Error("Only project reviewers can save this kind of change in 'Approved'."),
      );
      const user = userEvent.setup();
      renderEditor();
      const rationale = await screen.findByLabelText('Rationale (optional)', {}, LOADED);
      await user.type(rationale, '!');
      await user.click(screen.getByRole('button', { name: /save requirement/i }));
      const dialog = await screen.findByRole('dialog');
      await user.click(within(dialog).getByRole('radio', { name: /Substantive/ }));
      await user.click(within(dialog).getByRole('button', { name: 'Save version' }));
      expect(await within(dialog).findByRole('alert')).toHaveTextContent('Only project reviewers can save');
    });

    it('saves without asking when the state has a single outcome', async () => {
      vi.mocked(apiClient.getRequirementTransitions).mockResolvedValue({
        requirement_id: 4,
        status_id: 13,
        current_version_id: 30,
        workflow_enabled: true,
        moves: [],
        edit_outcomes: [transition(4, '13', '20', 'edit', '')],
      });
      const user = userEvent.setup();
      renderEditor();
      const rationale = await screen.findByLabelText('Rationale (optional)', {}, LOADED);
      expect(screen.getByText('Saving creates a new version in In review.')).toBeInTheDocument();
      await user.type(rationale, '!');
      await user.click(screen.getByRole('button', { name: /save requirement/i }));
      await waitFor(() =>
        expect(apiClient.patchRequirementByProject).toHaveBeenCalledWith(
          5,
          4,
          { justification: 'Customer power budget!', expected_version_id: 30, expected_approval_state: 'draft' },
          'csrf-test',
        ),
        LOADED,
      );
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    });

    it('does not let the status be changed in the form', async () => {
      renderEditor();
      await screen.findByLabelText('Rationale (optional)', {}, LOADED);
      const status = screen.getByTitle(/use Move to on the requirement page/);
      expect(status).toBeDisabled();
    });
  });
});
