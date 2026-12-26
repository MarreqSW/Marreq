import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import type { BuildInfo } from '@/api/types';
import { resetBuildInfoCache } from '@/hooks/useBuildInfo';
import { getFrontendBuildConstants } from '@/utils/semverRange';
import AboutPage from '../AboutPage';

vi.mock('@/api/client');
vi.mock('@/components/start/AppTopBar', () => ({ default: () => null }));

const uiVersion = getFrontendBuildConstants().version;
const build: BuildInfo = {
  backend_version: '0.1.7',
  backend_git_sha: '56c09392abcdef',
  build_date: '2026-12-02T23:05:36Z',
  deployment_mode: 'server',
  frontend_compatibility: { min_version: uiVersion, max_version: uiVersion },
};

function renderAbout() {
  render(
    <MemoryRouter>
      <AboutPage />
    </MemoryRouter>,
  );
}
const region = (name: string) => screen.getByRole('region', { name });

beforeEach(() => {
  vi.resetAllMocks();
  resetBuildInfoCache();
  vi.mocked(apiClient.getBuildInfo).mockResolvedValue(build);
});

describe('AboutPage', () => {
  it('shows the UI and API builds separately', async () => {
    renderAbout();
    expect(await within(region('API')).findByText('0.1.7')).toBeInTheDocument();
    expect(region('API')).toHaveTextContent('56c0939');
    expect(region('API')).toHaveTextContent('2026-12-02 23:05 UTC');
    expect(region('Web UI')).toHaveTextContent(uiVersion);
    expect(region('Web UI')).not.toHaveTextContent('0.1.7');
    expect(region('Installation')).toHaveTextContent('Self-hosted');
    expect(region('Installation')).toHaveTextContent('Yes');
  });

  it('names a Cloud deployment and an incompatible pair', async () => {
    vi.mocked(apiClient.getBuildInfo).mockResolvedValue({
      ...build,
      deployment_mode: 'cloud',
      frontend_compatibility: { min_version: '9.0.0', max_version: '9.0.0' },
    });
    renderAbout();
    expect(await within(region('Installation')).findByText('Cloud')).toBeInTheDocument();
    expect(region('Installation')).toHaveTextContent('No');
  });

  it('marks an unrecorded commit and build date as unavailable', async () => {
    vi.mocked(apiClient.getBuildInfo).mockResolvedValue({ ...build, backend_git_sha: 'unknown', build_date: null });
    renderAbout();
    expect(await within(region('API')).findByText('0.1.7')).toBeInTheDocument();
    expect(within(region('API')).getAllByText('Unavailable')).toHaveLength(2);
  });

  it('does not report values as unavailable, or let them be copied, while loading', () => {
    vi.mocked(apiClient.getBuildInfo).mockReturnValue(new Promise(() => {}));
    renderAbout();
    expect(region('API')).not.toHaveTextContent('Unavailable');
    expect(region('Web UI')).toHaveTextContent(uiVersion);
    expect(screen.getByRole('button', { name: /copy diagnostic/i })).toBeDisabled();
  });

  it('keeps the UI version and invents nothing when the API is down', async () => {
    vi.mocked(apiClient.getBuildInfo).mockRejectedValue(new Error('offline'));
    renderAbout();
    expect(await screen.findByText(/API could not be reached/)).toBeInTheDocument();
    expect(region('Web UI')).toHaveTextContent(uiVersion);
    expect(within(region('API')).getAllByText('Unavailable')).toHaveLength(3);
    expect(within(region('Installation')).getAllByText('Unavailable')).toHaveLength(2);
  });

  it('links to the official resources', () => {
    renderAbout();
    const repo = 'https://github.com/MarreqSW/Marreq';
    for (const [name, href] of [
      [/documentation/i, `${repo}/blob/main/docs/README.md`],
      [/source code/i, repo],
      [/release notes/i, `${repo}/releases`],
      [/report an issue/i, `${repo}/issues/new/choose`],
    ] as const) {
      const link = screen.getByRole('link', { name });
      expect(link).toHaveAttribute('href', href);
      expect(link).toHaveAttribute('rel', 'noopener noreferrer');
    }
  });

  it('copies exactly the text it shows', async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
    renderAbout();
    await within(region('API')).findByText('0.1.7');
    await user.click(screen.getByRole('button', { name: /copy diagnostic/i }));
    expect(writeText).toHaveBeenCalledWith(screen.getByTestId('about-diagnostics-text').textContent);
    expect(writeText.mock.calls[0]![0]).toContain('API version: 0.1.7');
    await waitFor(() => expect(screen.getByRole('status', { name: 'Copy result' })).toHaveTextContent('Copied.'));
  });

  it('selects the text when the browser has no clipboard access (plain HTTP)', async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator, 'clipboard', 'get').mockReturnValue(undefined as unknown as Clipboard);
    renderAbout();
    await within(region('API')).findByText('0.1.7');
    await user.click(screen.getByRole('button', { name: /copy diagnostic/i }));
    await waitFor(() =>
      expect(screen.getByRole('status', { name: 'Copy result' })).toHaveTextContent(/text is selected/),
    );
    expect(screen.getByTestId('about-diagnostics-text')).toHaveFocus();
    expect(window.getSelection()?.toString()).toContain('API version: 0.1.7');
  });
});
