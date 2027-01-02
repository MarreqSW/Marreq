import { act, renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import { ApiError } from '@/api/transport';
import type { DashboardPayload } from '@/api/types';
import { readRecentPages, recordVisit } from '@/utils/recentPages';
import { readDraft, requirementDraftKey, writeDraft } from '@/utils/requirementDraft';
import { DashboardProvider, useDashboard } from '../DashboardContext';

vi.mock('@/api/client');

const wrapper = ({ children }: { children: ReactNode }) => <DashboardProvider>{children}</DashboardProvider>;

afterEach(() => {
  localStorage.clear();
  vi.resetAllMocks();
});

describe('DashboardContext sign-out', () => {
  // Issue #255: a shared browser keeps no unsaved requirement text after sign-out.
  it('removes the signed-out user’s requirement drafts', async () => {
    vi.mocked(apiClient.getDashboard).mockResolvedValue({
      user: { id: 7, username: 'author' },
      csrf_token: 'csrf',
    } as unknown as DashboardPayload);
    vi.mocked(apiClient.logoutJson).mockResolvedValue(undefined);
    const draft = { savedAt: new Date().toISOString(), baseVersionId: null, values: { title: 'x' } };
    writeDraft(requirementDraftKey(7, 5, 'new'), draft);
    writeDraft(requirementDraftKey(8, 5, 'new'), draft);

    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    await act(() => result.current.logout());

    expect(apiClient.logoutJson).toHaveBeenCalledWith('csrf');
    expect(readDraft(requirementDraftKey(7, 5, 'new'))).toBeNull();
    expect(readDraft(requirementDraftKey(8, 5, 'new'))).not.toBeNull();
  });
});

describe('DashboardContext recent pages', () => {
  const signedInAs = (id: number) =>
    vi.mocked(apiClient.getDashboard).mockResolvedValue({
      user: { id, username: `user${id}` },
      csrf_token: 'csrf',
    } as unknown as DashboardPayload);

  it('keeps them for the same user and never shows them to another one', async () => {
    signedInAs(7);
    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    recordVisit(1, '/secret-project/requirements/3', '/requirements/3');
    await act(() => result.current.refresh());
    expect(readRecentPages()).toHaveLength(1);
    // The session of user 7 expired and somebody else signed in.
    signedInAs(8);
    await act(() => result.current.refresh());
    expect(readRecentPages()).toEqual([]);
  });

  it('forgets them on sign-out', async () => {
    signedInAs(7);
    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    recordVisit(1, '/secret-project/requirements/3', '/requirements/3');
    await act(() => result.current.logout());
    expect(readRecentPages()).toEqual([]);
  });
});

describe('DashboardContext failed sign-out', () => {
  async function signOutFailingWith(failure: Error) {
    vi.mocked(apiClient.getDashboard).mockResolvedValue({
      user: { id: 7, username: 'author' },
      csrf_token: 'csrf',
    } as unknown as DashboardPayload);
    vi.mocked(apiClient.logoutJson).mockRejectedValue(failure);
    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    return result;
  }

  it('keeps the session when the server did not end it', async () => {
    const result = await signOutFailingWith(new ApiError(500, 'server down'));
    await act(() => expect(result.current.logout()).rejects.toThrow('server down'));
    expect(result.current.dashboard).not.toBeNull();
  });

  it('counts an already ended session as signed out', async () => {
    const result = await signOutFailingWith(new ApiError(401, 'not authenticated'));
    await act(() => result.current.logout());
    expect(result.current.dashboard).toBeNull();
  });
});

describe('DashboardContext refresh', () => {
  const payload = { user: { id: 7, username: 'author' }, csrf_token: 'csrf' } as unknown as DashboardPayload;

  it('keeps what is loaded when the server cannot be reached, so a save is not reported as failed', async () => {
    vi.mocked(apiClient.getDashboard).mockResolvedValueOnce(payload);
    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    for (const failure of [new ApiError(502, 'Bad gateway'), new TypeError('Failed to fetch')]) {
      vi.mocked(apiClient.getDashboard).mockRejectedValueOnce(failure);
      await act(() => result.current.refresh());
      expect(result.current).toMatchObject({
        dashboard: payload, csrfToken: 'csrf', error: failure.message, sessionEnded: false, loading: false,
      });
    }
  });

  it('forgets everything when the session has ended', async () => {
    vi.mocked(apiClient.getDashboard).mockResolvedValueOnce(payload);
    const { result } = renderHook(() => useDashboard(), { wrapper });
    await act(() => result.current.refresh());
    vi.mocked(apiClient.getDashboard).mockRejectedValueOnce(new ApiError(401, 'not authenticated'));
    await act(() => expect(result.current.refresh()).rejects.toThrow('not authenticated'));
    expect(result.current).toMatchObject({ dashboard: null, csrfToken: null, sessionEnded: true });
  });
});
