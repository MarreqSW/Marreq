import type { Requirement } from '@/api/types';

export const editableFields = {
  title: 'Title',
  category_id: 'Category',
  status_id: 'Status',
  verification_method_ids: 'Verification methods',
} as const;

export type EditableField = keyof typeof editableFields;
export type EditValues = Pick<Requirement, 'title' | 'category_id' | 'status_id'> & {
  verification_method_ids: number[];
};

export type PendingEdit = {
  original: Requirement & { current_version_id: number };
  changes: Partial<EditValues>;
  error?: string;
};

function matchesOriginal<K extends EditableField>(
  field: K,
  value: EditValues[K],
  original: Requirement,
) {
  if (Array.isArray(value)) {
    const ids = original.verification_method_ids ?? [];
    return ids.length === value.length && ids.every((id) => value.includes(id));
  }
  return value === original[field];
}

export function stageEdit<K extends EditableField>(
  pending: ReadonlyMap<number, PendingEdit>,
  requirement: PendingEdit['original'],
  field: K,
  value: EditValues[K],
): Map<number, PendingEdit> {
  const prior = pending.get(requirement.id);
  const original = prior?.original ?? requirement;
  const changes = { ...prior?.changes, [field]: value };
  if (matchesOriginal(field, value, original)) delete changes[field];
  const next = new Map(pending);
  if (Object.keys(changes).length) next.set(requirement.id, { original, changes, error: prior?.error });
  else next.delete(requirement.id);
  return next;
}
