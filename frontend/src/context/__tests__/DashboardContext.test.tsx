import { act, renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as apiClient from '@/api/client';
import { ApiError } from '@/api/transport';
import type { DashboardPayload } from '@/api/types';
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
