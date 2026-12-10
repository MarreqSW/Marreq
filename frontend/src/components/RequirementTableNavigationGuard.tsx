import { useContext, useEffect } from 'react';
import { UNSAFE_DataRouterContext, useBlocker } from 'react-router-dom';

function RouteGuard({ pending, saving }: { pending: boolean; saving: boolean }) {
  const blocker = useBlocker(({ currentLocation, nextLocation }) =>
    (pending || saving) && currentLocation.pathname !== nextLocation.pathname,
  );
  useEffect(() => {
    if (blocker.state !== 'blocked') return;
    if (saving || !window.confirm('Leave the Requirements Table and discard unsaved changes?')) {
      blocker.reset();
    } else {
      blocker.proceed();
    }
  }, [blocker, saving]);
  return null;
}

export default function RequirementTableNavigationGuard({
  pending, saving,
}: { pending: boolean; saving: boolean }) {
  const dataRouter = useContext(UNSAFE_DataRouterContext);
  useEffect(() => {
    if (!pending && !saving) return;
    function warn(event: BeforeUnloadEvent) {
      event.preventDefault();
      event.returnValue = '';
    }
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [pending, saving]);
  return dataRouter ? <RouteGuard pending={pending} saving={saving} /> : null;
}
