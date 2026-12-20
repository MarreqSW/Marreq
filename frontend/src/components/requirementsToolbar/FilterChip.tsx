import { useCallback, useRef, useState } from 'react';
import { statusChipAppearance } from '@/components/StatusBadge';
import { useDismissOnOutsidePointer } from '@/hooks/useMenuKeyboard';
import FilterMenu from './FilterMenu';
import type { FilterField, FilterFieldId } from './filterFields';
import { selectedLabel } from './filterFields';

type Props = {
  field: FilterField;
  fields: FilterField[];
  onSelect: (id: FilterFieldId, value: string) => void;
  onRemove: (id: FilterFieldId) => void;
  /** Read-only (Graph): the chip shows a kept filter that does not apply here. */
  disabledReason?: string;
};

/**
 * An active filter: `Field: Value` opens the field's values to change it, ×
 * removes it (issue #465). Status values use their catalog colours, like
 * `StatusFilterChip` in the traceability matrix (#361).
 */
export default function FilterChip({ field, fields, onSelect, onRemove, disabledReason }: Props) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLButtonElement>(null);
  const value = selectedLabel(field);
  const tagColor = field.options.find((o) => o.value === field.value)?.tagColor ?? null;
  const look = field.statusColors
    ? statusChipAppearance(value, tagColor)
    : { className: 'bg-stitch-elevated text-stitch-fg border-stitch-border', style: undefined };
  const dismiss = useCallback(() => setOpen(false), []);
  useDismissOnOutsidePointer(open, rootRef, dismiss);

  const part =
    'inline-flex h-full items-center outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent';

  if (disabledReason) {
    return (
      <span
        title={disabledReason}
        className={`inline-flex h-7 shrink-0 items-center rounded-md border px-2 text-[11px] font-semibold opacity-55 ${look.className}`}
        style={look.style}
      >
        <span className="font-normal opacity-80">{field.label}:</span>&nbsp;
        <span className="max-w-[160px] truncate">{value}</span>
      </span>
    );
  }

  return (
    <div ref={rootRef} className="relative shrink-0">
      <div
        className={`inline-flex h-7 items-stretch overflow-hidden rounded-md border text-[11px] font-semibold ${look.className}`}
        style={look.style}
      >
        <button
          ref={bodyRef}
          type="button"
          aria-haspopup="menu"
          aria-expanded={open}
          aria-label={`${field.label} filter: ${value}. Change`}
          title={`${field.label}: ${value}`}
          onClick={() => setOpen((o) => !o)}
          className={`${part} pl-2 pr-1 hover:brightness-95 dark:hover:brightness-110`}
        >
          <span className="font-normal opacity-80">{field.label}:</span>&nbsp;
          <span className="max-w-[160px] truncate">{value}</span>
        </button>
        <button
          type="button"
          aria-label={`Remove ${field.label} filter: ${value}`}
          title={`Remove ${field.label} filter`}
          onClick={() => onRemove(field.id)}
          className={`${part} px-1.5 opacity-70 hover:opacity-100 hover:bg-black/10 dark:hover:bg-white/10`}
        >
          <span aria-hidden className="text-[14px] leading-none">×</span>
        </button>
      </div>
      {open ? (
        <FilterMenu
          fields={fields}
          initialFieldId={field.id}
          onSelect={(id, v) => {
            setOpen(false);
            onSelect(id, v);
            bodyRef.current?.focus();
          }}
          onClose={(returnFocus) => {
            setOpen(false);
            if (returnFocus) bodyRef.current?.focus();
          }}
        />
      ) : null}
    </div>
  );
}
