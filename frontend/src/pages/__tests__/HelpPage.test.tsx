import { render, screen } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useOutletContext } from 'react-router-dom';
import { describe, expect, it, vi, beforeEach } from 'vitest';
import { ThemeProvider } from '@/context/ThemeContext';
import HelpPage from '../HelpPage';
import type { ProjectOutletContext } from '@/types/projectOutlet';

vi.mock('@/context/DashboardContext', () => ({
  useDashboard: () => ({
    dashboard: {
      projects: [{ id: 5, name: 'Space Project' }],
    },
  }),
}));

vi.mock('react-router-dom', async () => {
  const actual = await vi.importActual<typeof import('react-router-dom')>('react-router-dom');
  return {
    ...actual,
    useOutletContext: vi.fn(),
  };
});

describe('HelpPage', () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  it('renders help sections and shortcut links', () => {
    vi.mocked(useOutletContext).mockReturnValue({
      projectId: 5,
      basePath: '/space-project',
      globalSearch: '',
      setGlobalSearch: vi.fn(),
    } satisfies ProjectOutletContext);

    render(
      <ThemeProvider>
        <MemoryRouter initialEntries={['/space-project/help']}>
          <Routes>
            <Route path="/:projectSlug/help" element={<HelpPage />} />
          </Routes>
        </MemoryRouter>
      </ThemeProvider>,
    );

    expect(screen.getByRole('heading', { name: /help & reference/i })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: /^navigation$/i })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: /^traceability$/i })).toBeInTheDocument();
    // Issue #373: no leftovers of the classic UI.
    expect(screen.queryByText(/classic|legacy/i)).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: /dashboard/i })).toHaveAttribute(
      'href',
      '/space-project/dashboard',
    );
    expect(screen.getByRole('link', { name: /reports/i })).toHaveAttribute(
      'href',
      '/space-project/reports',
    );
    expect(screen.getByRole('link', { name: /project settings/i })).toHaveAttribute(
      'href',
      '/space-project/settings',
    );

    // Versions live in About Marreq (issue #461).
    expect(screen.getByRole('link', { name: 'About Marreq' })).toHaveAttribute('href', '/settings/about');
    expect(screen.queryByRole('heading', { name: /versions/i })).not.toBeInTheDocument();
  });
});
