import { useRef, type KeyboardEvent, type ReactNode } from 'react';

export type DetailTab<T extends string> = {
  id: T;
  label: string;
  icon?: string;
  count?: number;
};

type Props<T extends string> = {
  tabs: readonly DetailTab<T>[];
  active: T;
  onChange: (id: T) => void;
  /** Accessible name of the tab list. */
  label: string;
  idPrefix: string;
};

export function detailTabId(prefix: string, id: string): string {
  return `${prefix}-tab-${id}`;
}

export function detailPanelId(prefix: string, id: string): string {
  return `${prefix}-panel-${id}`;
}

/**
 * Underlined tab strip for secondary content on detail pages. Follows the WAI-ARIA
 * tabs pattern: one tab in the tab order, arrow keys / Home / End move between tabs
 * and activate them.
 */
export default function DetailTabs<T extends string>({
  tabs,
  active,
  onChange,
  label,
  idPrefix,
}: Props<T>) {
  const refs = useRef(new Map<T, HTMLButtonElement>());

  function focusAndSelect(index: number) {
    const tab = tabs[(index + tabs.length) % tabs.length];
    if (!tab) return;
    onChange(tab.id);
    refs.current.get(tab.id)?.focus();
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const index = tabs.findIndex((tab) => tab.id === active);
    if (event.key === 'ArrowRight') focusAndSelect(index + 1);
    else if (event.key === 'ArrowLeft') focusAndSelect(index - 1);
    else if (event.key === 'Home') focusAndSelect(0);
    else if (event.key === 'End') focusAndSelect(tabs.length - 1);
    else return;
    event.preventDefault();
  }

  return (
    <div
      role="tablist"
      aria-label={label}
      onKeyDown={onKeyDown}
      className="flex gap-1 overflow-x-auto border-b border-stitch-border"
    >
      {tabs.map((tab) => {
        const selected = tab.id === active;
        return (
          <button
            key={tab.id}
            ref={(node) => {
              if (node) refs.current.set(tab.id, node);
              else refs.current.delete(tab.id);
            }}
            id={detailTabId(idPrefix, tab.id)}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={detailPanelId(idPrefix, tab.id)}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(tab.id)}
            className={`-mb-px inline-flex shrink-0 items-center gap-1.5 border-b-2 px-3 py-2.5 text-xs font-semibold transition-colors focus-visible:outline-2 focus-visible:outline-stitch-accent ${
              selected
                ? 'border-stitch-accent text-stitch-fg'
                : 'border-transparent text-stitch-muted hover:text-stitch-fg'
            }`}
          >
            {tab.icon ? (
              <span className="material-symbols-outlined text-base" aria-hidden>
                {tab.icon}
              </span>
            ) : null}
            {tab.label}
            {tab.count != null ? <TabCount>{tab.count}</TabCount> : null}
          </button>
        );
      })}
    </div>
  );
}

function TabCount({ children }: { children: ReactNode }) {
  return (
    <span className="rounded-full bg-stitch-elevated px-1.5 text-[10px] font-bold text-stitch-muted">
      {children}
    </span>
  );
}
