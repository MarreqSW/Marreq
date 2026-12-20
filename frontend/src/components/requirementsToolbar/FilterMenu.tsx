import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from 'react';
import { StatusBadge } from '@/components/StatusBadge';
import { focusFirstMenuItem, useMenuKeyboard } from '@/hooks/useMenuKeyboard';
import type { FilterField, FilterFieldId } from './filterFields';
import { selectedLabel } from './filterFields';
import { icon, menuItem, menuSectionLabel, menuSeparator, popoverPanel } from './toolbarStyles';

/** Above this many values, the value step offers a search box. */
const SEARCH_THRESHOLD = 8;

type Props = {
  fields: FilterField[];
  /** Opens directly on this field's values (editing an existing chip). */
  initialFieldId?: FilterFieldId;
  onSelect: (id: FilterFieldId, value: string) => void;
  onClose: (returnFocus: boolean) => void;
  align?: 'left' | 'right';
};

/**
 * The "+ Filter" popup (issue #465): first a field, then one of its values.
 * A value applies at once and closes the popup. ← or Backspace returns to the
 * field list.
 */
export default function FilterMenu({ fields, initialFieldId, onSelect, onClose, align = 'left' }: Props) {
  const [fieldId, setFieldId] = useState<FilterFieldId | null>(initialFieldId ?? null);
  const [query, setQuery] = useState('');
  const menuRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const menuId = useId();
  const onMenuKeyDown = useMenuKeyboard(menuRef, onClose);
  const field = fields.find((f) => f.id === fieldId) ?? null;

  const lastFieldRef = useRef<FilterFieldId | null>(null);

  // Values open on the selected (or first) value; going back returns to the field left.
  useEffect(() => {
    const menu = menuRef.current;
    if (!menu) return;
    if (fieldId) {
      lastFieldRef.current = fieldId;
      if (searchRef.current) {
        searchRef.current.focus();
        return;
      }
      const target =
        menu.querySelector<HTMLElement>('[role="menuitemradio"][aria-checked="true"]') ??
        menu.querySelector<HTMLElement>('[role="menuitemradio"]');
      if (target) target.focus();
      else focusFirstMenuItem(menu);
      return;
    }
    const previous = lastFieldRef.current
      ? menu.querySelector<HTMLElement>(`[data-field="${lastFieldRef.current}"]`)
      : null;
    if (previous) previous.focus();
    else focusFirstMenuItem(menu);
  }, [fieldId]);

  const options = useMemo(() => {
    if (!field) return [];
    const q = query.trim().toLowerCase();
    return q ? field.options.filter((o) => o.label.toLowerCase().includes(q)) : field.options;
  }, [field, query]);

  function back() {
    setQuery('');
    setFieldId(null);
  }

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    const inSearch = e.target === searchRef.current;
    if (field && !initialFieldId && (e.key === 'ArrowLeft' || e.key === 'Backspace') &&
      !(inSearch && (e.key === 'ArrowLeft' || query))) {
      e.preventDefault();
      back();
      return;
    }
    onMenuKeyDown(e);
  }

  return (
    <div
      ref={menuRef}
      id={menuId}
      role="menu"
      aria-label={field ? `${field.label} filter values` : 'Filter fields'}
      onKeyDown={onKeyDown}
      className={`${popoverPanel} ${align === 'right' ? 'right-0' : 'left-0'} max-h-80 overflow-y-auto`}
    >
      {field ? (
        <>
          {initialFieldId ? (
            <p className={menuSectionLabel}>{field.label}</p>
          ) : (
            <button type="button" role="menuitem" onClick={back} className={`${menuItem} text-stitch-muted`}>
              <span aria-hidden className={icon}>chevron_left</span>
              {field.label}
            </button>
          )}
          {field.options.length > SEARCH_THRESHOLD ? (
            <div className="px-2 py-1">
              <input
                ref={searchRef}
                type="search"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                aria-label={`Search ${field.label.toLowerCase()} values`}
                placeholder={`Search ${field.label.toLowerCase()}…`}
                className="h-8 w-full rounded-md border border-stitch-border bg-stitch-canvas px-2 text-xs text-stitch-fg outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent"
              />
            </div>
          ) : null}
          <div className={menuSeparator} />
          {options.map((o) => {
            const on = o.value === field.value;
            return (
              <button
                key={o.value}
                type="button"
                role="menuitemradio"
                aria-checked={on}
                onClick={() => onSelect(field.id, o.value)}
                className={menuItem}
              >
                <span aria-hidden className={`${icon} ${on ? 'text-stitch-accent' : 'text-transparent'}`}>
                  check
                </span>
                {field.statusColors ? <StatusBadge title={o.label} tagColor={o.tagColor ?? null} /> : o.label}
              </button>
            );
          })}
          {options.length === 0 ? (
            <p className="px-3 py-2 text-xs text-stitch-muted">No matching values</p>
          ) : null}
        </>
      ) : (
        <>
          <p className={menuSectionLabel}>Filter by</p>
          {fields.map((f) => (
            <button
              key={f.id}
              data-field={f.id}
              type="button"
              role="menuitem"
              aria-haspopup="menu"
              onClick={() => setFieldId(f.id)}
              onKeyDown={(e) => {
                if (e.key === 'ArrowRight') {
                  e.preventDefault();
                  setFieldId(f.id);
                }
              }}
              className={menuItem}
            >
              <span className="flex-1">{f.label}</span>
              {f.value !== null ? (
                <span className="max-w-[120px] truncate text-stitch-accent">{selectedLabel(f)}</span>
              ) : null}
              <span aria-hidden className={`${icon} text-stitch-muted`}>chevron_right</span>
            </button>
          ))}
        </>
      )}
    </div>
  );
}
