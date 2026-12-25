import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useOutletContext } from 'react-router-dom';
import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import type { ProjectOutletContext } from '@/types/projectOutlet';
import type { RequirementDetailPayload, RequirementVersion } from '@/api/types';
import ViewRequirementPage from '../ViewRequirementPage';
import { ApiError } from '@/api/transport';
import { state, transition } from '@/test/workflowFixtures';
import { EDIT_APPROVED_CONFIRM_MESSAGE, resetApprovedEditPromptsForTests } from '@/utils/confirmEditApprovedRequirement';

vi.mock('@/api/client');

vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({
    csrfToken: 'csrf-test',
    dashboard: {
      user: { id: 9, username: 'reviewer' },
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

const current: RequirementDetailPayload = {
  id: 42,
  current_version_id: 102,
  title: 'Current title',
  description: 'Current statement',
  status_id: 13,
  author_id: 7,
  reviewer_id: 9,
  reference_code: 'REQ-042',
  category_id: 11,
  parent_id: null,
  creation_date: '2026-01-01T00:00:00Z',
  update_date: '2026-03-01T00:00:00Z',
  deadline_date: null,
  applicability_id: 12,
  justification: 'Current rationale',
  project_id: 5,
  approval_state: 'draft',
  approved_by: null,
  approved_at: null,
  custom_fields: [{ field_id: 21, label: 'Priority', value: 'Medium' }],
  verification_method_ids: [14],
  trace_summary: { parent_links: [], child_ids: [99], linked_test_ids: [] },
};

const v1: RequirementVersion = {
  id: 101,
  requirement_id: 42,
  title: 'Approved title',
  description: 'Approved statement',
  status_id: 13,
  author_id: 7,
  reviewer_id: 9,
  category_id: 11,
  applicability_id: 12,
  justification: 'Approved rationale',
  deadline_date: null,
  created_at: '2026-02-01T00:00:00Z',
  approval_state: 'approved',
  approved_by: 9,
  approved_at: '2026-02-02T00:00:00Z',
  custom_fields: [{ field_id: 21, label: 'Priority', value: 'High' }],
  verification_method_ids: [14],
};

const v2: RequirementVersion = {
  ...v1,
  id: 102,
  title: 'Current title',
  description: 'Current statement',
  justification: 'Current rationale',
  created_at: '2026-03-01T00:00:00Z',
  approval_state: 'draft',
  approved_by: null,
  approved_at: null,
  custom_fields: [{ field_id: 21, label: 'Priority', value: 'Medium' }],
};

function renderView(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="/:projectSlug/requirements/:requirementId/versions/:versionId" element={<ViewRequirementPage />} />
        <Route path="/:projectSlug/requirements/:requirementId" element={<ViewRequirementPage />} />
        <Route
          path="/:projectSlug/requirements/:requirementId/edit"
          element={<div>requirement editor</div>}
        />
      </Routes>
    </MemoryRouter>,
  );
}

describe('ViewRequirementPage snapshot', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(apiClient.listAttachments).mockResolvedValue([]);
    vi.mocked(apiClient.getProjectStorage).mockRejectedValue(new Error('not needed'));
    vi.mocked(apiClient.getRequirementCloseOut).mockRejectedValue(new Error('not needed'));
    vi.mocked(useOutletContext).mockReturnValue({
      projectId: 5,
      basePath: '/space-project',
      globalSearch: '',
      setGlobalSearch: vi.fn(),
    } satisfies ProjectOutletContext);
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue(current);
    vi.mocked(apiClient.listRequirementVersionsByProject).mockResolvedValue([v2, v1]);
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
    vi.mocked(apiClient.listRequirements).mockResolvedValue([current]);
    vi.mocked(apiClient.listVerifications).mockResolvedValue([]);
    vi.mocked(apiClient.listUsersOptional).mockResolvedValue(null);
    vi.mocked(apiClient.listProjectMembers).mockResolvedValue([]);
    vi.mocked(apiClient.listRequirementComments).mockResolvedValue([]);
    vi.mocked(apiClient.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: true,
      approve_versions: true,
      is_project_reviewer: true,
      manage_custom_fields: true,
      manage_project_members: true,
    });
    vi.mocked(apiClient.listRequirementActivityByProject).mockResolvedValue([]);
    vi.mocked(apiClient.listVerificationMethodsByProject).mockResolvedValue([
      { id: 14, title: 'Test', description: '', tag: 'TEST', project_id: 5 },
    ]);
    vi.mocked(apiClient.getRequirementVersionByProject).mockResolvedValue(v1);
    vi.mocked(apiClient.listRequirementVersionLinks).mockResolvedValue([]);
    vi.mocked(apiClient.createRequirementComment).mockResolvedValue({
      id: 77,
      requirement_id: 42,
      requirement_version_id: 102,
      author_id: 9,
      author_name: 'Reviewer',
      body: 'Need a clarification on power.',
      created_at: '2026-03-02T00:00:00Z',
    });
    vi.mocked(apiClient.setRequirementVersionApproval).mockResolvedValue(v2);
    sessionStorage.clear();
    resetApprovedEditPromptsForTests();
    vi.spyOn(window, 'confirm').mockReturnValue(true);
  });

  afterEach(() => {
    vi.mocked(window.confirm).mockRestore();
    sessionStorage.clear();
    resetApprovedEditPromptsForTests();
  });

  it('links changelog rows to version snapshots on the current view', async () => {
    renderView('/space-project/requirements/42');

    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument());
    expect(screen.getByRole('link', { name: 'edit Edit' })).toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: /history/i }));
    expect(screen.getByRole('link', { name: 'v1' })).toHaveAttribute(
      'href',
      '/space-project/requirements/42/versions/101',
    );
    expect(screen.getByRole('link', { name: 'v2' })).toHaveAttribute(
      'href',
      '/space-project/requirements/42/versions/102',
    );
    expect(screen.getByRole('heading', { name: 'Rationale' })).toBeInTheDocument();
    expect(screen.getByText('Current rationale')).toBeInTheDocument();
  });

  it('puts statement and rationale first and groups metadata in the details sidebar', async () => {
    renderView('/space-project/requirements/42');

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument());
    expect(screen.getByRole('heading', { name: 'Statement' })).toBeInTheDocument();
    expect(screen.getByText('Current statement')).toBeInTheDocument();
    const details = screen.getByRole('complementary', { name: 'Requirement details' });
    expect(within(details).getByText('General')).toBeInTheDocument();
    expect(within(details).getByText('All')).toBeInTheDocument();
    expect(within(details).getByText('Test')).toBeInTheDocument();
    expect(within(details).getByText('Priority')).toBeInTheDocument();
    expect(within(details).getByText('Medium')).toBeInTheDocument();
    expect(screen.getAllByText('Medium')).toHaveLength(1);
  });

  it('opens Discussion by default and switches context tabs by click, keyboard and URL', async () => {
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    const discussion = await screen.findByRole('tab', { name: /discussion/i });
    expect(discussion).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tabpanel')).toHaveTextContent('No comments yet.');

    discussion.focus();
    await user.keyboard('{ArrowRight}');
    const traceability = screen.getByRole('tab', { name: /traceability/i });
    expect(traceability).toHaveAttribute('aria-selected', 'true');
    expect(traceability).toHaveFocus();
    expect(screen.getByRole('tabpanel')).toHaveTextContent('Child requirements');

    await user.keyboard('{End}');
    expect(screen.getByRole('tab', { name: /history/i })).toHaveAttribute('aria-selected', 'true');

    await user.click(screen.getByRole('tab', { name: /verification/i }));
    expect(screen.getByRole('tabpanel')).toHaveTextContent('Linked verifications');
  });

  it('opens the tab named in the URL', async () => {
    renderView('/space-project/requirements/42?tab=history');

    expect(await screen.findByRole('tab', { name: /history/i })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('link', { name: 'v1' })).toBeInTheDocument();
  });

  it('lists parent links once, under Traceability', async () => {
    const parent = { ...current, id: 40, current_version_id: 400, reference_code: 'REQ-040', title: 'Parent title' };
    vi.mocked(apiClient.listRequirements).mockResolvedValue([current, parent]);
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      ...current,
      trace_summary: {
        parent_links: [
          {
            id: 1,
            source_version_id: 102,
            target_version_id: 400,
            link_type: 'derives',
            rationale: null,
            project_id: 5,
            created_at: '2026-01-01T00:00:00Z',
            metadata: null,
          },
        ],
        child_ids: [],
        linked_test_ids: [],
      },
    });
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument());
    expect(screen.queryByText('REQ-040')).not.toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: /traceability/i }));
    expect(screen.getAllByRole('link', { name: 'REQ-040' })).toHaveLength(1);
    expect(screen.getByText('Parent title')).toBeInTheDocument();
  });

  it('shows a read-only historical snapshot without edit actions', async () => {
    renderView('/space-project/requirements/42/versions/101');

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Approved title' })).toBeInTheDocument());
    expect(screen.getByRole('status')).toHaveTextContent(/historical snapshot/i);
    expect(screen.getByRole('link', { name: /view current/i })).toHaveAttribute(
      'href',
      '/space-project/requirements/42',
    );
    expect(screen.queryByRole('link', { name: 'edit Edit' })).not.toBeInTheDocument();
    expect(screen.getByText('Approved statement')).toBeInTheDocument();
    expect(screen.getByText('Approved rationale')).toBeInTheDocument();
    expect(screen.getAllByText('High').length).toBeGreaterThan(0);
    expect(screen.queryByRole('tab', { name: /verification/i })).not.toBeInTheDocument();
    expect(screen.queryByRole('tab', { name: /attachments/i })).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole('tab', { name: /traceability/i }));
    expect(screen.getByText(/not frozen on this snapshot/i)).toBeInTheDocument();
    expect(screen.queryByText('Child requirements')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /add comment/i })).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Add a comment')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /mark as reviewed/i })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /approve requirement/i })).not.toBeInTheDocument();
  });

  it('lets a reviewer add a comment without edit permission', async () => {
    vi.mocked(apiClient.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: false,
      approve_versions: false,
      is_project_reviewer: true,
      manage_custom_fields: false,
      manage_project_members: false,
    });
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    const box = await screen.findByLabelText('Add a comment');
    await user.type(box, 'Need a clarification on power.');
    await user.click(screen.getByRole('button', { name: /add comment/i }));

    await waitFor(() =>
      expect(apiClient.createRequirementComment).toHaveBeenCalledWith(
        42,
        { body: 'Need a clarification on power.', requirement_version_id: 102 },
        'csrf-test',
      ),
    );
    expect(await screen.findByText('Need a clarification on power.')).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'edit Edit' })).not.toBeInTheDocument();
  });

  it('suggests project members after @ and highlights mentions in comments', async () => {
    vi.mocked(apiClient.listProjectMembers).mockResolvedValue([
      { user_id: 9, role: 2, role_label: 'Reviewer', username: 'bob', name: 'Bob Reviewer' },
    ]);
    vi.mocked(apiClient.listRequirementComments).mockResolvedValue([
      {
        id: 5,
        requirement_id: 42,
        requirement_version_id: null,
        author_id: 9,
        author_name: 'Bob Reviewer',
        body: 'Thanks @bob, and @nobody',
        created_at: '2026-01-01T10:00:00',
      },
    ]);
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    expect(await screen.findByText('@bob')).toHaveAttribute('title', 'Bob Reviewer');
    expect(screen.queryByText('@nobody')).not.toBeInTheDocument();

    const box = await screen.findByRole('combobox', { name: 'Add a comment' });
    await user.type(box, 'Ask @bo');
    await user.keyboard('{Enter}');
    expect(box).toHaveValue('Ask @bob ');
  });

  it('hides the composer when the current version is approved', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      ...current,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-03-02T00:00:00Z',
    });
    vi.mocked(apiClient.listRequirementVersionsByProject).mockResolvedValue([
      { ...v2, approval_state: 'approved', approved_by: 9, approved_at: '2026-03-02T00:00:00Z' },
      v1,
    ]);
    renderView('/space-project/requirements/42');

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument());
    expect(screen.getByText('Comments are locked on this approved version.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /add comment/i })).not.toBeInTheDocument();
    expect(screen.queryByText('Add a comment in the editor')).not.toBeInTheDocument();
  });

  it('lets a project reviewer mark a draft as reviewed', async () => {
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await user.click(await screen.findByRole('button', { name: /mark as reviewed/i }));

    await waitFor(() =>
      expect(apiClient.setRequirementVersionApproval).toHaveBeenCalledWith(
        5,
        42,
        102,
        'reviewed',
        'csrf-test',
      ),
    );
  });

  it('lets a project reviewer approve a reviewed requirement', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      ...current,
      approval_state: 'reviewed',
    });
    vi.mocked(apiClient.listRequirementVersionsByProject).mockResolvedValue([
      { ...v2, approval_state: 'reviewed' },
      v1,
    ]);
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await user.click(await screen.findByRole('button', { name: /approve requirement/i }));

    await waitFor(() =>
      expect(apiClient.setRequirementVersionApproval).toHaveBeenCalledWith(
        5,
        42,
        102,
        'approved',
        'csrf-test',
      ),
    );
  });

  it('opens the editor without a prompt when the current version is a draft', async () => {
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await user.click(await screen.findByRole('link', { name: 'edit Edit' }));

    expect(await screen.findByText('requirement editor')).toBeInTheDocument();
    expect(window.confirm).not.toHaveBeenCalled();
  });

  it('warns before editing an approved requirement and stays on cancel', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      ...current,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-03-02T00:00:00Z',
    });
    vi.mocked(window.confirm).mockReturnValue(false);
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await user.click(await screen.findByRole('link', { name: 'edit Edit' }));

    expect(window.confirm).toHaveBeenCalledWith(EDIT_APPROVED_CONFIRM_MESSAGE);
    expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument();
    expect(screen.queryByText('requirement editor')).not.toBeInTheDocument();
  });

  it('opens the editor after confirming an approved requirement', async () => {
    vi.mocked(apiClient.getRequirementByProject).mockResolvedValue({
      ...current,
      approval_state: 'approved',
      approved_by: 9,
      approved_at: '2026-03-02T00:00:00Z',
    });
    const user = userEvent.setup();
    renderView('/space-project/requirements/42');

    await user.click(await screen.findByRole('link', { name: 'edit Edit' }));

    expect(window.confirm).toHaveBeenCalledWith(EDIT_APPROVED_CONFIRM_MESSAGE);
    expect(await screen.findByText('requirement editor')).toBeInTheDocument();
  });

  it('hides approval actions when the user is not a project reviewer', async () => {
    vi.mocked(apiClient.getMyPermissions).mockResolvedValue({
      view_requirements: true,
      edit_requirements: true,
      approve_versions: false,
      is_project_reviewer: false,
      manage_custom_fields: false,
      manage_project_members: false,
    });
    renderView('/space-project/requirements/42');

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Current title' })).toBeInTheDocument());
    expect(screen.queryByRole('button', { name: /mark as reviewed/i })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /approve requirement/i })).not.toBeInTheDocument();
  });

  describe('with the requirement workflow on', () => {
    const inReview = state({ key: '20', title: 'In review', tag_color: '#d97706' });
    const draftState = state({ key: '13', title: 'Draft', is_initial: true });
    const rejected = state({ key: '21', title: 'Rejected', tag_color: '#dc2626' });
    const approved = state({ key: '22', title: 'Approved', approval_level: 'approved' });

    beforeEach(() => {
      vi.mocked(apiClient.getRequirementTransitions).mockResolvedValue({
        requirement_id: 42,
        status_id: 20,
        current_version_id: 102,
        workflow_enabled: true,
        moves: [
          { transition: transition(2, '20', '22', 'move', 'Approve', { reviewers_only: true }), to_state: approved, allowed: false, blocked_reason: 'Only project reviewers can take this move.' },
          { transition: transition(3, '20', '13', 'move', 'Request changes'), to_state: draftState, allowed: true },
          { transition: transition(4, '20', '21', 'move', 'Reject', { requires_reason: true }), to_state: rejected, allowed: true },
        ],
        edit_outcomes: [transition(9, '20', '13', 'edit', '')],
      });
      vi.mocked(apiClient.transitionRequirement).mockResolvedValue({ success: true, requirement: current });
    });

    it('replaces the approval buttons with a Move to menu', async () => {
      const user = userEvent.setup();
      renderView('/space-project/requirements/42');
      const trigger = await screen.findByRole('button', { name: /move to/i });
      expect(screen.queryByRole('button', { name: /mark as reviewed/i })).not.toBeInTheDocument();

      await user.click(trigger);
      const menu = screen.getByRole('menu', { name: 'Move to' });
      const approve = within(menu).getByRole('menuitem', { name: /approve/i });
      expect(approve).toHaveAttribute('aria-disabled', 'true');
      expect(approve).toHaveTextContent('Only project reviewers can take this move.');

      await user.click(approve);
      expect(apiClient.transitionRequirement).not.toHaveBeenCalled();

      await user.click(within(menu).getByRole('menuitem', { name: /request changes/i }));
      await waitFor(() =>
        expect(apiClient.transitionRequirement).toHaveBeenCalledWith(
          5,
          42,
          { to_status_id: 13, reason: null, expected_version_id: 102 },
          'csrf-test',
        ),
      );
      // The page reloads after the move.
      await waitFor(() => expect(apiClient.getRequirementTransitions).toHaveBeenCalledTimes(2));
    });

    it('asks for the reason a move requires', async () => {
      const user = userEvent.setup();
      renderView('/space-project/requirements/42');
      await user.click(await screen.findByRole('button', { name: /move to/i }));
      await user.click(screen.getByRole('menuitem', { name: /reject/i }));

      const dialog = screen.getByRole('dialog', { name: 'Reject' });
      const move = within(dialog).getByRole('button', { name: 'Move' });
      expect(move).toBeDisabled();
      await user.type(within(dialog).getByLabelText('Reason'), 'Duplicates SYS-FUN-003');
      await user.click(move);
      await waitFor(() =>
        expect(apiClient.transitionRequirement).toHaveBeenCalledWith(
          5,
          42,
          { to_status_id: 21, reason: 'Duplicates SYS-FUN-003', expected_version_id: 102 },
          'csrf-test',
        ),
      );
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    });

    it('explains a conflict when the requirement changed meanwhile', async () => {
      vi.mocked(apiClient.transitionRequirement).mockRejectedValue(new ApiError(409, 'stale version'));
      const user = userEvent.setup();
      renderView('/space-project/requirements/42');
      await user.click(await screen.findByRole('button', { name: /move to/i }));
      await user.click(screen.getByRole('menuitem', { name: /request changes/i }));
      expect(await screen.findByText(/changed since you opened it/)).toBeInTheDocument();
      await user.click(screen.getByRole('button', { name: 'Reload' }));
      await waitFor(() => expect(apiClient.getRequirementByProject).toHaveBeenCalledTimes(2));
    });

    it('keeps the legacy buttons when the workflow is off', async () => {
      vi.mocked(apiClient.getRequirementTransitions).mockResolvedValue({
        requirement_id: 42,
        status_id: 13,
        current_version_id: 102,
        workflow_enabled: false,
        moves: [],
        edit_outcomes: [],
      });
      renderView('/space-project/requirements/42');
      expect(await screen.findByRole('button', { name: /mark as reviewed/i })).toBeInTheDocument();
      expect(screen.queryByRole('button', { name: /move to/i })).not.toBeInTheDocument();
    });
  });
});
