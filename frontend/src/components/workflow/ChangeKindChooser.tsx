import { useId } from 'react';

export type ChangeKindOption = {
  /** The change kind sent to the server (the edit outcome label). */
  kind: string;
  /** What the editor reads. */
  label: string;
  /** Title of the state the new version lands in. */
  targetTitle: string;
  targetColor?: string;
  requiresReason: boolean;
  reviewersOnly: boolean;
};

type Props = {
  options: ChangeKindOption[];
  value: string | null;
  onChange?: (kind: string) => void;
  /** Static preview in the workflow editor. */
  disabled?: boolean;
};

/** Radio list of change kinds: what an editor picks when saving a requirement. */
export default function ChangeKindChooser({ options, value, onChange, disabled }: Props) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label="Kind of change" className="space-y-2">
      {options.map((option) => {
        const checked = option.kind === value;
        const hint = [
          option.targetTitle ? `Goes to ${option.targetTitle}` : null,
          option.reviewersOnly ? 'reviewers only' : null,
          option.requiresReason ? 'reason required' : null,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <label
            key={option.kind || '(any)'}
            className={`flex cursor-pointer items-start gap-3 rounded-lg border px-3 py-2.5 transition-colors ${
              checked
                ? 'border-stitch-accent bg-stitch-accent/10'
                : 'border-stitch-border bg-stitch-elevated hover:border-stitch-accent/50'
            } ${disabled ? 'cursor-default' : ''}`}
          >
            <input
              type="radio"
              name={name}
              className="mt-1 accent-stitch-accent"
              checked={checked}
              disabled={disabled}
              onChange={() => onChange?.(option.kind)}
            />
            <span className="min-w-0">
              <span className="block text-sm font-semibold text-stitch-fg">{option.label}</span>
              <span className="mt-0.5 flex items-center gap-1.5 text-xs text-stitch-muted">
                {option.targetColor ? (
                  <span
                    aria-hidden
                    className="inline-block h-2 w-2 shrink-0 rounded-full"
                    style={{ backgroundColor: option.targetColor }}
                  />
                ) : null}
                {hint}
              </span>
            </span>
          </label>
        );
      })}
    </div>
  );
}
