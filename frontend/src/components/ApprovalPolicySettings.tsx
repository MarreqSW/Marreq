import { useEffect, useState } from 'react';
import { getApprovalPolicy, saveApprovalPolicy } from '@/api/client';

interface Props {
  projectId: number;
  csrfToken: string | null | undefined;
  canConfigure: boolean;
}

/** Project settings › Members & reviewers › Approval rule. */
export default function ApprovalPolicySettings({ projectId, csrfToken, canConfigure }: Props) {
  /** `null` until the saved rule is known: the checkbox must not show a guess. */
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setEnabled(null);
    setLoadFailed(false);
    setError(null);
    getApprovalPolicy(projectId).then(
      (policy) => {
        if (!cancelled) setEnabled(policy.author_cannot_approve);
      },
      () => {
        if (!cancelled) setLoadFailed(true);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [projectId, loadAttempt]);

  async function change(next: boolean) {
    if (!csrfToken) return;
    setError(null);
    setBusy(true);
    try {
      const saved = await saveApprovalPolicy(projectId, { author_cannot_approve: next }, csrfToken);
      setEnabled(saved.author_cannot_approve);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to save the approval rule');
    } finally {
      setBusy(false);
    }
  }

  return (
    <section id="approval-rule" className="mb-10 scroll-mt-8">
      <h3 className="text-sm font-bold text-stitch-fg uppercase tracking-widest mb-2">Approval rule</h3>
      <label className="flex items-start gap-3 text-sm text-stitch-fg max-w-2xl">
        <input
          type="checkbox"
          className="mt-0.5 rounded-sm border-stitch-border"
          checked={enabled ?? false}
          disabled={!canConfigure || !csrfToken || busy || enabled === null}
          onChange={(e) => void change(e.target.checked)}
          aria-describedby="approval-rule-help"
        />
        Authors cannot approve their own versions
      </label>
      <p id="approval-rule-help" className="text-xs text-stitch-muted mt-2 max-w-2xl">
        A requirement or use case version must be approved by a reviewer who is not its author and did not write it.
        This includes administrators. Authors who are reviewers can still mark their versions as reviewed. Use it when
        the project has at least two reviewers.
      </p>
      {loadFailed && (
        <p role="alert" className="text-sm text-red-300 mt-3">
          The approval rule could not be loaded, so it cannot be changed now.{' '}
          <button
            type="button"
            className="font-bold underline"
            onClick={() => setLoadAttempt((n) => n + 1)}
          >
            Try again
          </button>
        </p>
      )}
      {error && (
        <p role="alert" className="text-sm text-red-300 mt-3">
          {error}
        </p>
      )}
      {!canConfigure && (
        <p className="text-xs text-stitch-muted mt-3">
          You need “Manage project configuration” to change this rule.
        </p>
      )}
    </section>
  );
}
