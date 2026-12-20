import { useRef, useState } from 'react';
import { deleteComment, refreshComment, updateComment } from '@/api/discussions';
import type { CommentAccess, CommentUpdate, Discussion } from '@/api/discussions';
import { ApiError } from '@/api/transport';
import type { ProjectMember } from '@/api/types';
import CommentBody from './CommentBody';
import MentionTextarea from './MentionTextarea';

type Props = {
  comment: CommentAccess & { id: number; body: string };
  discussion: Discussion;
  members: ProjectMember[];
  csrfToken: string | null;
  formatTimestamp: (date: string) => string;
  bodyClassName: string;
  onChanged: (id: number, update: (CommentAccess & CommentUpdate) | null) => void;
};

export default function DiscussionComment({
  comment, discussion, members, csrfToken, formatTimestamp, bodyClassName, onChanged,
}: Props) {
  const [draft, setDraft] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [conflict, setConflict] = useState(false);
  const [removed, setRemoved] = useState(false);
  const inFlight = useRef(false);
  const menu = useRef<HTMLDetailsElement>(null);
  const summary = useRef<HTMLElement>(null);
  const editing = draft !== null && Boolean(csrfToken);

  function closeMenu() {
    if (menu.current) menu.current.open = false;
  }

  async function submit(action: 'edit' | 'delete' | 'reload') {
    if (inFlight.current || comment.revision == null || !csrfToken) return;
    if (action === 'delete' && !window.confirm('Delete this comment?')) return;
    closeMenu();
    inFlight.current = true;
    setBusy(true);
    setError(null);
    try {
      if (action === 'reload') {
        const latest = await refreshComment(discussion, comment.id);
        if (!latest || latest.revision == null) {
          if (draft === null) onChanged(comment.id, null);
          else {
            setRemoved(true);
            setError('This comment is no longer available. You can copy your draft below.');
          }
          return;
        }
        onChanged(comment.id, { ...latest, revision: latest.revision, updated_at: latest.updated_at ?? null });
        if (draft !== null && !latest.can_edit) {
          setError('Editing is no longer available. You can copy your draft below.');
        }
      } else if (action === 'delete') {
        await deleteComment(discussion, comment.id, comment.revision, csrfToken);
        onChanged(comment.id, null);
      } else if (draft?.trim()) {
        const updated = await updateComment(discussion, comment.id, comment.revision, draft, csrfToken);
        onChanged(comment.id, updated);
        setDraft(null);
      }
      setConflict(false);
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        setConflict(true);
        setError('This comment changed while you were working.');
      } else {
        setError(e instanceof Error ? e.message : 'The comment could not be updated.');
      }
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  return (
    <div>
      {comment.updated_at && !removed ? (
        <time dateTime={comment.updated_at} className="text-[10px] text-stitch-muted">
          Edited {formatTimestamp(comment.updated_at)}
        </time>
      ) : null}
      {(!editing || conflict) && !removed ? (
        <CommentBody body={comment.body} members={members} className={bodyClassName} />
      ) : null}
      {draft === null && csrfToken && comment.revision != null && (comment.can_edit || comment.can_delete) ? (
        <details ref={menu} className="relative inline-block text-xs text-stitch-muted"
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              closeMenu();
              summary.current?.focus();
            }
          }}>
          <summary ref={summary} className="cursor-pointer hover:text-stitch-fg">Comment actions</summary>
          <div className="flex flex-wrap gap-3 py-1">
            {comment.can_edit ? (
              <button type="button" disabled={busy || conflict} onClick={() => {
                closeMenu();
                setError(null);
                setDraft(comment.body);
              }}>Edit</button>
            ) : null}
            {comment.can_delete ? (
              <button type="button" className="text-red-700 dark:text-red-300"
                disabled={busy || conflict} onClick={() => void submit('delete')}>Delete</button>
            ) : null}
          </div>
        </details>
      ) : null}
      {csrfToken && error ? <p role="alert" className="text-xs text-red-700 dark:text-red-300">{error}</p> : null}
      {csrfToken && conflict && !removed ? (
        <button type="button" disabled={busy} className="text-xs text-stitch-accent underline"
          onClick={() => void submit('reload')}>Load latest comment</button>
      ) : null}
      {editing ? (
        <div className="grid gap-2">
          {!conflict && !removed && comment.body !== draft ? (
            <details className="text-xs text-stitch-muted">
              <summary>Current comment</summary>
              <CommentBody body={comment.body} members={members} className={bodyClassName} />
            </details>
          ) : null}
          <MentionTextarea autoFocus disabled={busy} ariaLabel="Edit comment"
            className="min-h-[72px] w-full resize-y rounded-lg border border-stitch-border bg-stitch-elevated px-3 py-2 text-sm text-stitch-fg"
            value={draft} onChange={setDraft} members={members} />
          <div className="flex gap-3 text-xs">
            <button type="button" disabled={busy || conflict || removed || !comment.can_edit || !draft.trim()}
              className="font-semibold text-stitch-accent disabled:opacity-40"
              onClick={() => void submit('edit')}>{busy ? 'Working…' : 'Save'}</button>
            <button type="button" disabled={busy} onClick={() => {
              if (removed) onChanged(comment.id, null);
              setDraft(null);
              if (!conflict) setError(null);
            }}>Cancel</button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
