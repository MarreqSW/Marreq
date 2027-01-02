import { Link } from 'react-router-dom';
import { useSignOut } from '@/hooks/useSignOut';

type NoProjectsHomeProps = {
  /** Shown in the greeting line when present. */
  displayName: string;
};

/**
 * Shown on `/` when the session has no accessible projects (empty membership list for non-admins, or no projects in the instance for admins).
 */
export default function NoProjectsHome({ displayName }: NoProjectsHomeProps) {
  const signOut = useSignOut();

  return (
    <div className="min-h-screen flex flex-col items-center justify-center p-6 bg-stitch-canvas">
      <div className="w-full max-w-md rounded-xl border border-stitch-border bg-stitch-surface p-8 shadow-stitch">
        <p className="text-xs font-semibold uppercase tracking-wider text-stitch-muted mb-1">
          Marreq
        </p>
        <h1 className="text-2xl font-bold text-stitch-fg mb-2">You don&apos;t have any projects yet</h1>
        <p className="text-stitch-muted text-sm mb-6">
          {displayName ? `Signed in as ${displayName}. ` : null}
          Create a personal project to get started, or create a group for a team workspace.
        </p>

        <div className="flex flex-col gap-3">
          <Link
            to="/projects/new"
            className="w-full text-center rounded-lg bg-linear-to-br from-primary to-primary-container text-white font-semibold py-2.5 text-sm hover:opacity-95"
          >
            New project
          </Link>
          <Link
            to="/groups/new"
            className="w-full text-center rounded-lg border border-stitch-border bg-stitch-elevated text-stitch-fg font-semibold py-2.5 text-sm hover:bg-stitch-canvas"
          >
            New group
          </Link>
          <Link
            to="/change-password"
            className="w-full text-center rounded-lg border border-stitch-border bg-stitch-elevated text-stitch-fg font-semibold py-2.5 text-sm hover:bg-stitch-canvas"
          >
            Change password
          </Link>
          <Link
            to="/settings/about"
            className="w-full text-center rounded-lg border border-stitch-border bg-stitch-elevated text-stitch-fg font-semibold py-2.5 text-sm hover:bg-stitch-canvas"
          >
            About Marreq
          </Link>
          <button
            type="button"
            onClick={() => {
              void signOut();
            }}
            className="w-full text-center rounded-lg border border-transparent text-stitch-muted text-sm py-2 hover:text-stitch-fg"
          >
            Sign out
          </button>
        </div>
      </div>
    </div>
  );
}
