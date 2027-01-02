import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { getCsrfToken, getDashboard, logoutJson } from '@/api/client';
import { ApiError } from '@/api/transport';
import type { DashboardPayload, DashboardProject } from '@/api/types';
import { parseUser } from '@/utils/parseUser';
import { claimRecentPages, clearRecentPages } from '@/utils/recentPages';
import { allowUserDrafts, clearUserDrafts } from '@/utils/requirementDraft';

type DashboardContextValue = {
  dashboard: DashboardPayload | null;
  loading: boolean;
  error: string | null;
  /** The last refresh found no valid session. */
  sessionEnded: boolean;
  /**
   * Reload the dashboard. If that fails for another reason than the session (a
   * gateway error, no connection), the data already loaded is kept and the
   * promise resolves, with the reason in `error`. It rejects when the session
   * has ended or nothing was loaded before.
   */
  refresh: () => Promise<void>;
  setSelectedProjectId: (id: number) => void;
  /** End the session. Rejects when the server did not end it: the user is still signed in. */
  logout: () => Promise<void>;
  csrfToken: string | null;
};

const DashboardContext = createContext<DashboardContextValue | null>(null);

export function DashboardProvider({ children }: { children: ReactNode }) {
  const [dashboard, setDashboard] = useState<DashboardPayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [sessionEnded, setSessionEnded] = useState(false);
  const [csrfToken, setCsrfToken] = useState<string | null>(null);
  const loaded = useRef(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const d = await getDashboard();
      const user = parseUser(d.user);
      if (user) {
        allowUserDrafts(user.id);
        claimRecentPages(user.id);
      }
      loaded.current = true;
      setSessionEnded(false);
      setDashboard(d);
      setCsrfToken(d.csrf_token);
    } catch (e) {
      const ended = e instanceof ApiError && (e.status === 401 || e.status === 403);
      setError(e instanceof Error ? e.message : 'Failed to load dashboard');
      setSessionEnded(ended);
      if (loaded.current && !ended) return;
      loaded.current = false;
      setDashboard(null);
      setCsrfToken(null);
      throw e;
    } finally {
      setLoading(false);
    }
  }, []);

  const setSelectedProjectId = useCallback((id: number) => {
    setDashboard((prev) =>
      prev ? { ...prev, selected_project_id: id } : prev,
    );
    document.cookie = `selected_project_id=${id}; path=/; SameSite=Lax`;
  }, []);

  const logout = useCallback(async () => {
    try {
      await logoutJson(csrfToken ?? (await getCsrfToken()));
    } catch (e) {
      // 401: the session had already ended.
      if (!(e instanceof ApiError && e.status === 401)) throw e;
    }
    // Signing out on a shared browser must not leave unsaved requirement text behind (issue #255).
    const user = parseUser(dashboard?.user);
    if (user) clearUserDrafts(user.id);
    clearRecentPages();
    loaded.current = false;
    setDashboard(null);
    setCsrfToken(null);
  }, [csrfToken, dashboard?.user]);

  const value = useMemo(
    () => ({
      dashboard,
      loading,
      error,
      sessionEnded,
      refresh,
      setSelectedProjectId,
      logout,
      csrfToken,
    }),
    [dashboard, loading, error, sessionEnded, refresh, setSelectedProjectId, logout, csrfToken],
  );

  return (
    <DashboardContext.Provider value={value}>{children}</DashboardContext.Provider>
  );
}

export function useDashboard() {
  const ctx = useContext(DashboardContext);
  if (!ctx) throw new Error('useDashboard outside DashboardProvider');
  return ctx;
}

export function useProjects(): DashboardProject[] {
  return useDashboard().dashboard?.projects ?? [];
}
