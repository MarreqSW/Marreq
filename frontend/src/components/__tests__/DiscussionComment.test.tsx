import { useState } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as api from '@/api/discussions';
import { ApiError } from '@/api/transport';
import DiscussionComment from '../DiscussionComment';

const discussion = { projectId: 1, parentId: 2, resource: 'requirements' } as const;
const initial = {
  id: 3, revision: 1, body: 'Original comment', can_edit: true, can_delete: true,
  updated_at: null as string | null,
};

function Fixture({ canEdit = true, canDelete = true }) {
  const [comment, setComment] = useState<typeof initial | null>({
    ...initial, can_edit: canEdit, can_delete: canDelete,
  });
  if (!comment) return <p>No comments yet.</p>;
  return <DiscussionComment comment={comment} discussion={discussion}
    members={[]} csrfToken="csrf" formatTimestamp={(value) => value}
    onChanged={(_, update) => setComment(update ? { ...comment, ...update } : null)}
    bodyClassName="" />;
}

async function action(user: ReturnType<typeof userEvent.setup>, label: string) {
  await user.click(screen.getByText('Comment actions'));
  await user.click(screen.getByRole('button', { name: label }));
}

afterEach(() => vi.restoreAllMocks());

describe('DiscussionComment', () => {
  it('uses the server capabilities to show only available actions', async () => {
    const user = userEvent.setup();
    const { rerender } = render(<Fixture canEdit={false} canDelete={false} />);
    expect(screen.queryByText('Comment actions')).toBeNull();
    rerender(<Fixture key="moderator" canEdit={false} />);
    await user.click(screen.getByText('Comment actions'));
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeVisible();
  });

  it('supports cancel and renders the edit timestamp after saving the current revision', async () => {
    const user = userEvent.setup();
    const update = vi.spyOn(api, 'updateComment').mockResolvedValue({
      revision: 2, body: 'Corrected', updated_at: '2026-12-10T12:00:00',
    });
    render(<Fixture />);
    await action(user, 'Edit');
    const editor = screen.getByRole('textbox', { name: 'Edit comment' });
    await user.clear(editor);
    await user.type(editor, 'Unsaved');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(update).not.toHaveBeenCalled();
    expect(screen.getByText('Original comment')).toBeVisible();

    await action(user, 'Edit');
    const next = screen.getByRole('textbox', { name: 'Edit comment' });
    await user.clear(next);
    await user.type(next, 'Corrected');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(update).toHaveBeenCalledExactlyOnceWith(discussion, 3, 1, 'Corrected', 'csrf');
    expect(screen.getByText('Edited 2026-12-10T12:00:00')).toBeVisible();
    expect(screen.getByText('Corrected')).toBeVisible();
  });

  it('keeps unsaved text on conflict and only retries after the user loads and reviews the latest revision', async () => {
    const user = userEvent.setup();
    const update = vi.spyOn(api, 'updateComment')
      .mockRejectedValueOnce(new ApiError(409, 'comment revision has changed'))
      .mockResolvedValueOnce({ revision: 3, body: 'My draft', updated_at: null });
    vi.spyOn(api, 'refreshComment').mockResolvedValue({
      ...initial, body: 'Other edit', revision: 2,
    });
    render(<Fixture />);
    await action(user, 'Edit');
    const editor = screen.getByRole('textbox', { name: 'Edit comment' });
    await user.clear(editor);
    await user.type(editor, 'My draft');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.getByRole('alert')).toHaveTextContent('This comment changed');
    expect(editor).toHaveValue('My draft');
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Load latest comment' }));
    await user.click(screen.getByText('Current comment'));
    expect(screen.getByText('Other edit')).toBeVisible();
    expect(editor).toHaveValue('My draft');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(update).toHaveBeenLastCalledWith(discussion, 3, 2, 'My draft', 'csrf');
  });

  it('requires confirmation and prevents duplicate deletes during a pending request', async () => {
    const user = userEvent.setup();
    const confirm = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValue(true);
    let resolve!: () => void;
    const remove = vi.spyOn(api, 'deleteComment').mockReturnValue(new Promise((done) => { resolve = done; }));
    render(<Fixture />);
    await action(user, 'Delete');
    expect(remove).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    await user.click(screen.getByText('Comment actions'));
    expect(screen.getByRole('button', { name: 'Delete' })).toBeDisabled();
    expect(confirm).toHaveBeenCalledTimes(2);
    expect(remove).toHaveBeenCalledExactlyOnceWith(discussion, 3, 1, 'csrf');
    resolve();
    await waitFor(() => expect(screen.getByText('No comments yet.')).toBeVisible());
    expect(screen.queryByText('Original comment')).toBeNull();
  });
});
