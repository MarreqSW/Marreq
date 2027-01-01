import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { RouterProvider, createMemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appRoutes } from '@/App';
import { ThemeProvider } from '@/context/ThemeContext';
import { resetBuildInfoCache } from '@/hooks/useBuildInfo';
import { getFrontendBuildConstants } from '@/utils/semverRange';

vi.mock('@/components/NotificationPanel', () => ({ default: () => null }));

const uiVersion = getFrontendBuildConstants().version;
const responses: Record<string, unknown> = {
  '/api/dashboard': {
    user: { id: 1, username: 'alice', name: 'Alice', is_admin: false },
    projects: [],
    selected_project_id: null,
    csrf_token: 'csrf',
  },
  '/api/meta/build': {
    backend_version: '0.1.7',
    backend_git_sha: 'unknown',
    build_date: null,
    deployment_mode: 'cloud',
    frontend_compatibility: { min_version: uiVersion, max_version: uiVersion },
  },
};

/** Answer every request with `status`, or fail like a dropped connection when it is `null`. */
function stubApi(status: number | null) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string) => {
      if (status == null) throw new TypeError('Failed to fetch');
      return new Response(JSON.stringify(responses[url] ?? {}), {
        status,
        headers: { 'content-type': 'application/json' },
      });
    }),
  );
}

function renderAt(path: string) {
  const router = createMemoryRouter(appRoutes, { initialEntries: [path] });
  render(
    <ThemeProvider>
      <RouterProvider router={router} />
    </ThemeProvider>,
  );
  return router;
}

beforeEach(() => resetBuildInfoCache());
// The stub stays in place between tests: pages still finish requests while they unmount.

describe('About route', () => {
  it('opens for a user without any project', async () => {
    stubApi(200);
    const router = renderAt('/settings/about');
    expect(await screen.findByRole('heading', { name: 'About Marreq' })).toBeInTheDocument();
    expect(await screen.findByText('0.1.7')).toBeInTheDocument();
    expect(router.state.location.pathname).toBe('/settings/about');
  });

  it.each([401, 403])('sends a signed-out user (%i) to the login page', async (status) => {
    stubApi(status);
    const router = renderAt('/settings/about');
    await waitFor(() => expect(router.state.location.pathname).toBe('/login'));
    expect(screen.queryByRole('heading', { name: 'About Marreq' })).not.toBeInTheDocument();
  });

  it.each([
    ['a gateway error', 502],
    ['a dropped connection', null],
  ])('still shows the UI version on %s', async (_name, status) => {
    stubApi(status);
    const router = renderAt('/settings/about');
    expect(await screen.findByRole('heading', { name: 'About Marreq' })).toBeInTheDocument();
    expect(await screen.findByText(/API could not be reached/)).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Web UI' })).toHaveTextContent(uiVersion);
    expect(router.state.location.pathname).toBe('/settings/about');
  });
});

describe('when the server cannot be reached', () => {
  it('offers to try again instead of signing the user out', async () => {
    stubApi(502);
    const router = renderAt('/groups');
    const retry = await screen.findByRole('button', { name: 'Try again' });
    expect(router.state.location.pathname).toBe('/groups');
    stubApi(200);
    await userEvent.click(retry);
    await waitFor(() => expect(screen.queryByText(/could not be reached/)).not.toBeInTheDocument());
    expect(router.state.location.pathname).toBe('/groups');
  });

  it('keeps the page during an outage and leaves it when the session ends', async () => {
    stubApi(200);
    const router = renderAt('/settings/about');
    await screen.findByText('0.1.7');
    stubApi(502);
    await act(() => router.navigate('/settings/about?again'));
    await act(() => router.navigate('/change-password'));
    expect(await screen.findByLabelText(/current password/i)).toBeInTheDocument();
    stubApi(401);
    await act(() => router.navigate('/settings/about'));
    await waitFor(() => expect(router.state.location.pathname).toBe('/login'));
  });
});
