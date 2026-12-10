import { useEffect, useId, useRef } from 'react';
import { editableFields, type EditableField, type EditValues, type PendingEdit } from './requirementTableEdits';

export default function RequirementTableSaveDialog({
  edits, valueLabel, onCancel, onConfirm,
}: {
  edits: ReadonlyMap<number, PendingEdit>;
  valueLabel: (field: EditableField, value: EditValues[EditableField] | undefined) => string;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);

  return (
    <dialog
      ref={dialog}
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onCancel();
      }}
      className="fixed inset-0 m-auto max-h-[85dvh] w-[calc(100%-1.5rem)] max-w-xl overflow-y-auto rounded-xl border border-stitch-border bg-stitch-surface p-5 text-stitch-fg shadow-xl backdrop:bg-black/55"
    >
      <h2 id={titleId} className="font-headline text-lg font-bold">Review requirement changes</h2>
      <p className="mt-2 text-sm text-stitch-muted">
        Each requirement saves separately as a new Draft version. Linked verifications and use cases may need review.
      </p>
      <ul className="my-4 space-y-3">
        {[...edits].map(([id, { original, changes }]) => (
          <li key={id} className="rounded-lg border border-stitch-border p-3 break-words">
            <h3 className="text-sm font-bold">{original.reference_code || `REQ-${id}`} · {original.title}</h3>
            <dl className="mt-2 space-y-2 text-sm">
              {(Object.keys(changes) as EditableField[]).map((field) => (
                <div key={field}>
                  <dt className="font-semibold">{editableFields[field]}</dt>
                  <dd>Original: {valueLabel(field, original[field])}</dd>
                  <dd>Proposed: {valueLabel(field, changes[field])}</dd>
                </div>
              ))}
            </dl>
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap justify-end gap-3">
        <button type="button" autoFocus onClick={onCancel} className="rounded-md border border-stitch-border px-3 py-2 text-sm">
          Continue editing
        </button>
        <button type="button" onClick={onConfirm} className="rounded-md bg-stitch-accent px-3 py-2 text-sm font-bold text-stitch-canvas">
          Confirm save
        </button>
      </div>
    </dialog>
  );
}
