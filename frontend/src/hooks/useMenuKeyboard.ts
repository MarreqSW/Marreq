import { type KeyboardEvent, type RefObject, useCallback, useEffect } from 'react';

/** Focusable items of a menu, in DOM order. */
function menuItems(menu: HTMLElement | null): HTMLElement[] {
  if (!menu) return [];
  return Array.from(
    menu.querySelectorAll<HTMLElement>(
      '[role^="menuitem"]:not([aria-disabled="true"]), [data-menu-item]:not([disabled])',
    ),
  );
}

export function focusFirstMenuItem(menu: HTMLElement | null) {
  menuItems(menu)[0]?.focus();
}

/**
 * Keyboard handling shared by Marreq menus (issues #361, #465): ↑/↓ and
 * Home/End move between items, Escape closes and returns focus to the trigger,
 * Tab closes and lets focus move on.
 */
export function useMenuKeyboard(
  menuRef: RefObject<HTMLElement | null>,
  onClose: (returnFocus: boolean) => void,
) {
  return useCallback(
    (e: KeyboardEvent<HTMLElement>) => {
      const items = menuItems(menuRef.current);
      const at = items.indexOf(document.activeElement as HTMLElement);
      const focus = (i: number) => items[(i + items.length) % items.length]?.focus();
      // Text inputs inside a menu keep their own Home/End.
      const inInput = (e.target as HTMLElement).tagName === 'INPUT';
      switch (e.key) {
        case 'ArrowDown':
          e.preventDefault();
          focus(at + 1);
          break;
        case 'ArrowUp':
          e.preventDefault();
          focus(at - 1);
          break;
        case 'Home':
          if (inInput) break;
          e.preventDefault();
          focus(0);
          break;
        case 'End':
          if (inInput) break;
          e.preventDefault();
          focus(items.length - 1);
          break;
        case 'Escape':
          e.preventDefault();
          e.stopPropagation();
          onClose(true);
          break;
        case 'Tab':
          onClose(false);
          break;
      }
    },
    [menuRef, onClose],
  );
}

/** Closes an open popover when the pointer goes down outside `rootRef`. */
export function useDismissOnOutsidePointer(
  open: boolean,
  rootRef: RefObject<HTMLElement | null>,
  onDismiss: () => void,
) {
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) onDismiss();
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, [open, rootRef, onDismiss]);
}
