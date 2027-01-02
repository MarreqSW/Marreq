type Props = {
  /** Why the check failed; null while it runs. */
  error: string | null;
  onRetry: () => void;
};

/** An administrator page before the server has said whether the user may see it. */
export default function AdminAccessPending({ error, onRetry }: Props) {
  return (
    <div className="p-8 text-center text-stitch-muted text-sm border border-stitch-border rounded-xl bg-stitch-surface">
      {error == null ? (
        'Loading…'
      ) : (
        <div role="alert" className="space-y-3">
          <p className="font-semibold text-stitch-fg">This page could not be loaded</p>
          <p>{error}</p>
          <button
            type="button"
            onClick={onRetry}
            className="rounded-md border border-stitch-border px-3 py-2 text-xs font-bold uppercase tracking-wider text-stitch-accent hover:bg-stitch-higher"
          >
            Try again
          </button>
        </div>
      )}
    </div>
  );
}
