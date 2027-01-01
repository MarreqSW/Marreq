import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Outlet, Route, Routes } from 'react-router-dom';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import type { EffectivePermissions, RequirementWorkflow } from '@/api/types';
import { state, workflowDocument } from '@/test/workflowFixtures';
import CatalogWorkflowPage from '../CatalogWorkflowPage';

vi.mock('@/api/client');
vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({ csrfToken: 'csrf' }),
}));

function renderPage() {
  return render(
    <MemoryRouter initialEntries={['/p/workflow']}>
      <Routes>
        <Route
          path="/p"
          element={<Outlet context={{ projectId: 5, basePath: '/p', globalSearch: '', setGlobalSearch: vi.fn() }} />}
        >
          <Route path="workflow" element={<CatalogWorkflowPage />} />
        </Route>
      </Routes>
    </MemoryRouter>,
  );
}

function admin(manage = true) {
  vi.mocked(apiClient.getMyPermissions).mockResolvedValue({
    edit_requirements: true,
    manage_project_configuration: manage,
  } as EffectivePermissions);
}

/**
 * Select a state from the list view (the keyboard-friendly alternative to the
 * canvas, whose tiles React Flow only shows once it has measured them).
 */
async function selectState(user: ReturnType<typeof userEvent.setup>, title: string) {
  const list = screen.getByRole('button', { name: 'List' });
  if (list.getAttribute('aria-pressed') !== 'true') await user.click(list);
  await user.click(within(screen.getByRole('table', { name: 'States' })).getByRole('button', { name: title }));
}

function sentWorkflow(): RequirementWorkflow {
  const call = vi.mocked(apiClient.saveRequirementWorkflow).mock.calls.at(-1);
  if (!call) throw new Error('not published');
  return call[1];
}

beforeAll(() => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

describe('CatalogWorkflowPage', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(apiClient.getRequirementWorkflow).mockResolvedValue(workflowDocument());
    vi.mocked(apiClient.validateRequirementWorkflow).mockResolvedValue({ can_save: true, can_enable: true, issues: [] });
    vi.mocked(apiClient.saveRequirementWorkflow).mockImplementation(async (_pid, body) =>
      workflowDocument({ enabled: body.enabled }),
    );
    vi.spyOn(window, 'confirm').mockReturnValue(true);
  });

  afterEach(() => vi.mocked(window.confirm).mockRestore());

  it('shows the states and is read-only without manage project configuration', async () => {
    admin(false);
    renderPage();
    expect(await screen.findByText('manage project configuration')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Requirement workflow' })).toBeInTheDocument();
    expect(screen.getByText('Active')).toBeInTheDocument();
    // The canvas draws its states after the rest of the page.
    expect((await screen.findAllByText('Verified')).length).toBeGreaterThan(0);
    expect(screen.getByRole('button', { name: /publish workflow/i })).toBeDisabled();
    expect(screen.getByRole('button', { name: /reset to default/i })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'State' })).toBeDisabled();
    expect(screen.getByLabelText('Title')).toBeDisabled();
  });

  it('adds a state and a transition, then publishes the whole document', async () => {
    const user = userEvent.setup();
    admin();
    renderPage();
    const addState = await screen.findByRole('button', { name: 'State' });
    await waitFor(() => expect(addState).toBeEnabled());

    await user.click(addState);
    const title = screen.getByLabelText('Title');
    expect(title).toHaveValue('New state');
    await user.clear(title);
    await user.type(title, 'Retired');
    expect(screen.getByText(/1 unsaved change/)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Transition' }));
    const dialog = screen.getByRole('dialog', { name: 'New transition' });
    await user.selectOptions(within(dialog).getByLabelText('From'), 'Approved');
    await user.selectOptions(within(dialog).getByLabelText('To'), 'Retired');
    await user.type(within(dialog).getByLabelText('Label'), 'Retire');
    await user.click(within(dialog).getByRole('button', { name: 'Add' }));
    expect(screen.getByRole('region', { name: 'Transition' })).toHaveTextContent('Approved → Retired');

    await user.click(screen.getByRole('button', { name: /publish workflow/i }));
    await waitFor(() => expect(apiClient.saveRequirementWorkflow).toHaveBeenCalledTimes(1));
    const body = sentWorkflow();
    expect(body.enabled).toBe(true);
    const added = body.states.find((s) => s.title === 'Retired');
    expect(added).toMatchObject({ key: 'new:new_state', status_id: null, is_initial: false });
    expect(body.transitions).toContainEqual(
      expect.objectContaining({ from_key: '3', to_key: 'new:new_state', kind: 'move', label: 'Retire', id: null }),
    );
    expect(body.transitions).toHaveLength(6);
    expect(vi.mocked(apiClient.saveRequirementWorkflow).mock.calls[0]![2]).toBe('csrf');
    expect(await screen.findByText(/workflow published/i)).toBeInTheDocument();
  });

  it('edits the change kinds of a state and previews what editors see', async () => {
    const user = userEvent.setup();
    admin();
    renderPage();
    await screen.findByRole('button', { name: /reset to default/i });
    await selectState(user, 'Verified');
    const inspector = screen.getByRole('region', { name: 'State Verified' });
    expect(inspector).toHaveTextContent('61 requirements · approved · entered when the close-out is closed');
    await user.click(within(inspector).getByRole('tab', { name: /when edited/i }));

    const preview = within(inspector).getByRole('complementary', { name: /preview/i });
    expect(within(preview).getByRole('radio', { name: /Substantive/ })).toBeChecked();
    expect(within(preview).getByText(/Goes to Approved · reviewers only · reason required/)).toBeInTheDocument();

    await user.click(within(inspector).getByRole('button', { name: 'Outcome' }));
    const kinds = within(inspector).getAllByLabelText('Change kind');
    expect(kinds).toHaveLength(3);
    await user.type(kinds[2]!, 'Clarification');
    expect(within(preview).getByRole('radio', { name: /Clarification/ })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: /publish workflow/i }));
    await waitFor(() => expect(apiClient.saveRequirementWorkflow).toHaveBeenCalled());
    expect(sentWorkflow().transitions.filter((t) => t.from_key === '4' && t.kind === 'edit').map((t) => t.label)).toEqual([
      'Substantive',
      'Editorial',
      'Clarification',
    ]);
  });

  it('prevents deleting a state that still has requirements', async () => {
    const user = userEvent.setup();
    admin();
    renderPage();
    await screen.findByRole('button', { name: /reset to default/i });
    await selectState(user, 'Verified');
    const inspector = screen.getByRole('region', { name: 'State Verified' });
    await waitFor(() =>
      expect(within(inspector).getByRole('button', { name: /delete state/i })).toBeDisabled(),
    );
    expect(inspector).toHaveTextContent('61 requirements are in this state. Move them to another state before deleting it.');

    await selectState(user, 'Approved');
    const approved = screen.getByRole('region', { name: 'State Approved' });
    await user.click(within(approved).getByRole('button', { name: /delete state/i }));
    expect(within(screen.getByRole('table', { name: 'States' })).queryByRole('button', { name: 'Approved' })).not.toBeInTheDocument();
  });

  it('blocks publishing an active workflow with errors', async () => {
    const user = userEvent.setup();
    admin();
    vi.mocked(apiClient.validateRequirementWorkflow).mockResolvedValue({
      can_save: true,
      can_enable: false,
      issues: [{ severity: 'error', code: 'no_initial', message: 'The workflow needs an initial state.' }],
    });
    renderPage();
    await screen.findByRole('button', { name: /reset to default/i });
    await selectState(user, 'Draft');
    await waitFor(() => expect(screen.getByLabelText(/^Initial/)).toBeEnabled());
    await user.click(screen.getByLabelText(/^Initial/));
    expect(await screen.findByText('The workflow needs an initial state.', {}, { timeout: 2000 })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /publish workflow/i })).toBeDisabled();
    expect(apiClient.validateRequirementWorkflow).toHaveBeenCalledWith(
      5,
      expect.objectContaining({ enabled: true }),
      'csrf',
    );
  });

  it('shows the server message when publishing is refused', async () => {
    const user = userEvent.setup();
    admin();
    vi.mocked(apiClient.saveRequirementWorkflow).mockRejectedValue(
      new Error("Status 'Approved' is used by requirement versions and cannot be deleted."),
    );
    renderPage();
    await screen.findByRole('button', { name: /reset to default/i });
    await selectState(user, 'Approved');
    await user.click(await screen.findByRole('button', { name: /delete state/i }));
    await user.click(screen.getByRole('button', { name: /publish workflow/i }));
    expect(await screen.findByRole('alert')).toHaveTextContent('cannot be deleted');
  });

  describe('when the workflow is off', () => {
    beforeEach(() => {
      vi.mocked(apiClient.getRequirementWorkflow).mockResolvedValue(workflowDocument({ enabled: false }));
      vi.mocked(apiClient.getRequirementWorkflowTemplate).mockResolvedValue(
        workflowDocument({
          enabled: false,
          states: [
            state({ key: '1', title: 'Draft', is_initial: true }),
            state({ key: 'new:rejected', status_id: null, title: 'Rejected' }),
          ],
          transitions: [],
        }),
      );
    });

    it('explains the legacy rules and adopts the default workflow', async () => {
      const user = userEvent.setup();
      admin();
      renderPage();
      const banner = await screen.findByRole('region', { name: 'Workflow is off' });
      expect(banner).toHaveTextContent('The legacy rules apply');
      await user.click(within(banner).getByRole('button', { name: /adopt the default workflow/i }));

      await waitFor(() => expect(apiClient.saveRequirementWorkflow).toHaveBeenCalledTimes(1));
      const body = sentWorkflow();
      expect(body.enabled).toBe(true);
      expect(body.states.map((s) => s.key)).toEqual(['1', 'new:rejected']);
      expect(await screen.findByText('Active')).toBeInTheDocument();
      expect(screen.queryByRole('region', { name: 'Workflow is off' })).not.toBeInTheDocument();
    });

    it('does not offer adoption to a read-only user', async () => {
      admin(false);
      renderPage();
      const banner = await screen.findByRole('region', { name: 'Workflow is off' });
      expect(within(banner).queryByRole('button')).not.toBeInTheDocument();
    });
  });

  it('lists states and transitions in the list view', async () => {
    const user = userEvent.setup();
    admin(false);
    renderPage();
    await user.click(await screen.findByRole('button', { name: 'List' }));
    const states = screen.getByRole('table', { name: 'States' });
    expect(within(states).getAllByRole('row')).toHaveLength(5);
    const transitions = screen.getByRole('table', { name: 'Transitions' });
    await user.click(within(transitions).getByRole('button', { name: 'Editorial' }));
    expect(screen.getByRole('region', { name: 'Transition' })).toHaveTextContent('Verified → Approved');
  });

  it('loads the default template on reset without publishing it', async () => {
    const user = userEvent.setup();
    admin();
    vi.mocked(apiClient.getRequirementWorkflowTemplate).mockResolvedValue(
      workflowDocument({ states: [state({ key: '1', title: 'Draft', is_initial: true })], transitions: [] }),
    );
    renderPage();
    const reset = await screen.findByRole('button', { name: /reset to default/i });
    await waitFor(() => expect(reset).toBeEnabled());
    await user.click(screen.getByRole('button', { name: 'List' }));
    await user.click(reset);
    await waitFor(() => expect(within(screen.getByRole('table', { name: 'States' })).queryByRole('button', { name: 'Verified' })).not.toBeInTheDocument());
    expect(apiClient.saveRequirementWorkflow).not.toHaveBeenCalled();
  });
});

