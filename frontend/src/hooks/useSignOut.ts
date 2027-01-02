import { useCallback } from 'react';
import { useNavigate } from 'react-router-dom';
import { useDashboard } from '@/context/DashboardContext';

/**
 * Sign out and go to the login page. If the server cannot end the session the
 * user is told: on a shared computer they must know that they are still signed in.
 */
export function useSignOut(): () => Promise<void> {
  const { logout } = useDashboard();
  const navigate = useNavigate();
  return useCallback(async () => {
    try {
      await logout();
    } catch (e) {
      const reason = e instanceof Error && e.message ? ` (${e.message})` : '';
      window.alert(`You are still signed in: signing out failed${reason}. Try again.`);
      return;
    }
    navigate('/login', { replace: true });
  }, [logout, navigate]);
}
