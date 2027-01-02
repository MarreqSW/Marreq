import { useCallback, useEffect, useState } from 'react';
import { listUsersIfAdmin } from '@/api/client';

/**
 * Whether the user may see an administrator page. `allowed` stays null while
 * the server is asked, and when it could not answer (`error` says why): that
 * is not the same as being refused.
 */
export function useAdminAccess() {
  const [allowed, setAllowed] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let alive = true;
    setError(null);
    listUsersIfAdmin().then(
      (users) => {
        if (alive) setAllowed(users !== null);
      },
      (e) => {
        if (alive) setError(e instanceof Error ? e.message : 'The server did not answer');
      },
    );
    return () => {
      alive = false;
    };
  }, [attempt]);

  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  return { allowed, error, retry };
}
