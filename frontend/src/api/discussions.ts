import { fetchJson, JSON_HEADERS } from './transport';

export type CommentAccess = {
  revision?: number;
  updated_at?: string | null;
  can_edit?: boolean;
  can_delete?: boolean;
};

export type CommentUpdate = {
  revision: number;
  updated_at: string | null;
  body: string;
};

export type Discussion = {
  projectId: number;
  parentId: number;
  resource: 'requirements' | 'use-cases';
};

function commentsPath({ projectId, parentId, resource }: Discussion) {
  return `/api/projects/${projectId}/${resource}/${parentId}/comments`;
}

export function updateComment(
  discussion: Discussion, id: number, revision: number, body: string, csrfToken: string,
) {
  return fetchJson<CommentUpdate>(`${commentsPath(discussion)}/${id}`, {
    method: 'PATCH',
    headers: { ...JSON_HEADERS, 'X-CSRF-Token': csrfToken },
    body: JSON.stringify({ expected_revision: revision, body }),
  });
}

export function deleteComment(discussion: Discussion, id: number, revision: number, csrfToken: string) {
  return fetchJson<void>(`${commentsPath(discussion)}/${id}?expected_revision=${revision}`, {
    method: 'DELETE',
    headers: { 'X-CSRF-Token': csrfToken },
  });
}

export async function refreshComment(discussion: Discussion, id: number) {
  const comments = await fetchJson<(CommentAccess & { id: number; body: string })[]>(
    commentsPath(discussion),
  );
  return comments.find((comment) => comment.id === id);
}
