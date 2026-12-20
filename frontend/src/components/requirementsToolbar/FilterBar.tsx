import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import { useDismissOnOutsidePointer } from '@/hooks/useMenuKeyboard';
import FilterChip from './FilterChip';
import FilterMenu from './FilterMenu';
import type { FilterField, FilterFieldId } from './filterFields';
import { selectedLabel } from './filterFields';
import { icon, popoverPanel, toolbarButton } from './toolbarStyles';

type Props = {
  fields: FilterField[];
  onChange: (id: FilterFieldId, value: string | null) => void;
  onClearAll: () => void;
  /** Filters are kept but do not apply here (Graph). */
  disabledReason?: string;
  /** `inline`: one row, extra chips collapse into "+N more". `wrap`: the narrow-screen panel. */
  layout?: 'inline' | 'wrap';
};

const CHIP_GAP = 6;
/** Widths of the controls after the chips, including their gap ("+ Filter" is measured when laid out). */
const ADD_WIDTH = 80;
const CLEAR_WIDTH = 62;
const MORE_WIDTH = 72;

/**
 * How many of the chips (of `widths`) fit in `rowWidth` together with
 * "+ Filter", and either "Clear all" (all shown) or "+N more" (some hidden).
 */
export function chipsThatFit(
  widths: number[],
  rowWidth: number,
  withClear = true,
  addWidth = ADD_WIDTH,
): number {
  const total = widths.length;
  const needed = (n: number) =>
    widths.slice(0, n).reduce((sum, w) => sum + w + CHIP_GAP, 0) +
    addWidth +
    (n < total ? MORE_WIDTH : withClear && total >= 2 ? CLEAR_WIDTH : 0);
  for (let n = total; n > 0; n -= 1) {
    if (needed(n) <= rowWidth) return n;
  }
  return 0;
}

/**
 * Active-filter chips and the "+ Filter" entry point (issue #465). Inline, the
 * row never wraps: chips that do not fit are summarised as "+N more".
 */
export default function FilterBar({ fields, onChange, onClearAll, disabledReason, layout = 'inline' }: Props) {
  const active = fields.filter((f) => f.value !== null);
  const [adding, setAdding] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const addRootRef = useRef<HTMLDivElement>(null);
  const addButtonRef = useRef<HTMLButtonElement>(null);
  const moreRootRef = useRef<HTMLDivElement>(null);
  const moreButtonRef = useRef<HTMLButtonElement>(null);
  const rowRef = useRef<HTMLDivElement>(null);
  const measureRef = useRef<HTMLDivElement>(null);
  const [fitCount, setFitCount] = useState<number>(Infinity);

  const dismissAdd = useCallback(() => setAdding(false), []);
  const dismissMore = useCallback(() => setMoreOpen(false), []);
  useDismissOnOutsidePointer(adding, addRootRef, dismissAdd);
  useDismissOnOutsidePointer(moreOpen, moreRootRef, dismissMore);

  const activeKey = active.map((f) => `${f.id}=${selectedLabel(f)}`).join('|');

  // Fit as many chips as the row allows, measuring an invisible copy of all of them.
  useLayoutEffect(() => {
    if (layout !== 'inline') return;
    const row = rowRef.current;
    const measure = measureRef.current;
    if (!row || !measure) return;
    const compute = () => {
      const widths = Array.from(measure.children).map((c) => (c as HTMLElement).offsetWidth);
      // Not laid out (e.g. hidden below the breakpoint, or a test DOM): show everything.
      if (row.clientWidth === 0 || widths.every((w) => w === 0)) {
        setFitCount(Infinity);
        return;
      }
      const add = addRootRef.current?.offsetWidth;
      setFitCount(chipsThatFit(widths, row.clientWidth, !disabledReason, add ? add + CHIP_GAP : ADD_WIDTH));
    };
    compute();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(compute);
    observer.observe(row);
    return () => observer.disconnect();
  }, [layout, activeKey, disabledReason]);

  const shown = layout === 'inline' ? active.slice(0, fitCount) : active;
  const hidden = layout === 'inline' ? active.slice(shown.length) : [];

  const chip = (f: FilterField) => (
    <FilterChip
      key={f.id}
      field={f}
      fields={fields}
      disabledReason={disabledReason}
      onSelect={(id, value) => onChange(id, value)}
      onRemove={(id) => onChange(id, null)}
    />
  );

  return (
    <div
      ref={rowRef}
      role="group"
      aria-label="Filters"
      className={`relative flex w-full min-w-0 items-center gap-1.5 ${layout === 'wrap' ? 'flex-wrap' : 'flex-nowrap'}`}
    >
      {layout === 'inline' ? (
        <div
          ref={measureRef}
          aria-hidden
          className="pointer-events-none invisible absolute left-0 top-0 flex gap-1.5 whitespace-nowrap"
        >
          {active.map((f) => (
            // Same text and padding as FilterChip: body pl-2 pr-1, then the × button (px-1.5).
            <span key={f.id} className="inline-flex h-7 items-center border pl-2 pr-[25px] text-[11px] font-semibold">
              <span className="font-normal">{f.label}:</span>&nbsp;
              <span className="max-w-[160px] truncate">{selectedLabel(f)}</span>
            </span>
          ))}
        </div>
      ) : null}

      {shown.map(chip)}

      {hidden.length > 0 ? (
        <div ref={moreRootRef} className="relative shrink-0">
          <button
            ref={moreButtonRef}
            type="button"
            aria-expanded={moreOpen}
            aria-label={`${shown.length ? `${hidden.length} more` : hidden.length} ${hidden.length === 1 ? 'filter' : 'filters'}`}
            onClick={() => setMoreOpen((o) => !o)}
            className="inline-flex h-7 items-center rounded-md border border-stitch-border bg-stitch-elevated px-2 text-[11px] font-semibold text-stitch-fg hover:bg-stitch-higher outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent"
          >
            {shown.length ? `+${hidden.length} more` : `${hidden.length} ${hidden.length === 1 ? 'filter' : 'filters'}`}
          </button>
          {moreOpen ? (
            <div
              role="group"
              aria-label="More active filters"
              onKeyDown={(e) => {
                if (e.key === 'Escape') {
                  e.preventDefault();
                  setMoreOpen(false);
                  moreButtonRef.current?.focus();
                }
              }}
              className={`${popoverPanel} left-0 flex max-w-xs flex-wrap gap-1.5 p-2`}
            >
              {hidden.map(chip)}
              {active.length >= 2 && !disabledReason ? (
                <button
                  type="button"
                  onClick={() => {
                    setMoreOpen(false);
                    onClearAll();
                    addButtonRef.current?.focus();
                  }}
                  className="h-7 rounded-md px-1.5 text-[11px] font-semibold text-stitch-accent hover:underline outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent"
                >
                  Clear all
                </button>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}

      <div ref={addRootRef} className="relative shrink-0">
        <button
          ref={addButtonRef}
          type="button"
          aria-haspopup="menu"
          aria-expanded={adding}
          aria-disabled={disabledReason ? true : undefined}
          title={disabledReason ?? 'Add a filter'}
          onClick={() => {
            if (!disabledReason) setAdding((a) => !a);
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown' && !adding && !disabledReason) {
              e.preventDefault();
              setAdding(true);
            }
          }}
          className={`${toolbarButton} border border-dashed border-stitch-border h-7`}
        >
          <span aria-hidden className={`${icon} text-[16px]`}>add</span>
          Filter
        </button>
        {adding ? (
          <FilterMenu
            fields={fields}
            onSelect={(id, value) => {
              setAdding(false);
              onChange(id, value);
              addButtonRef.current?.focus();
            }}
            onClose={(returnFocus) => {
              setAdding(false);
              if (returnFocus) addButtonRef.current?.focus();
            }}
          />
        ) : null}
      </div>

      {active.length >= 2 && hidden.length === 0 && !disabledReason ? (
        <button
          type="button"
          onClick={() => {
            onClearAll();
            addButtonRef.current?.focus();
          }}
          className="h-7 shrink-0 rounded-md px-1.5 text-[11px] font-semibold text-stitch-accent hover:underline outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent"
        >
          Clear all
        </button>
      ) : null}
    </div>
  );
}
