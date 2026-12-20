import { type ReactNode, useCallback, useEffect, useId, useRef, useState } from 'react';
import {
  focusFirstMenuItem,
  useDismissOnOutsidePointer,
  useMenuKeyboard,
} from '@/hooks/useMenuKeyboard';
import { popoverPanel } from './toolbarStyles';

type Props = {
  /** Accessible name of the trigger. */
  label: string;
  /** Visible trigger content. */
  trigger: ReactNode;
  triggerClassName: string;
  /** Accessible name of the popup. */
  menuLabel: string;
  align?: 'left' | 'right';
  panelClassName?: string;
  /** Unavailable here: shown as the trigger's tooltip, the popup stays closed. */
  disabledReason?: string;
  /** Visible tooltip when available. */
  title?: string;
  children: (close: (returnFocus: boolean) => void) => ReactNode;
};

/**
 * A toolbar trigger with an attached `role="menu"` popup (issue #465), using
 * the keyboard model of `AddStatusMenu` (#361): ↓ on the trigger opens,
 * ↑/↓/Home/End move, Escape returns focus to the trigger, Tab closes.
 */
export default function ToolbarMenu({
  label,
  trigger,
  triggerClassName,
  menuLabel,
  align = 'left',
  panelClassName = '',
  disabledReason,
  title,
  children,
}: Props) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const menuId = useId();

  const close = useCallback((returnFocus: boolean) => {
    setOpen(false);
    if (returnFocus) buttonRef.current?.focus();
  }, []);
  const dismiss = useCallback(() => setOpen(false), []);
  useDismissOnOutsidePointer(open, rootRef, dismiss);
  const onMenuKeyDown = useMenuKeyboard(menuRef, close);

  useEffect(() => {
    if (open) focusFirstMenuItem(menuRef.current);
  }, [open]);

  const disabled = Boolean(disabledReason);

  return (
    <div className="relative shrink-0" ref={rootRef}>
      <button
        ref={buttonRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={label}
        aria-disabled={disabled || undefined}
        title={disabledReason ?? title}
        onClick={() => {
          if (!disabled) setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown' && !open && !disabled) {
            e.preventDefault();
            setOpen(true);
          }
        }}
        className={triggerClassName}
      >
        {trigger}
      </button>
      {open ? (
        <div
          ref={menuRef}
          id={menuId}
          role="menu"
          aria-label={menuLabel}
          onKeyDown={onMenuKeyDown}
          className={`${popoverPanel} ${align === 'right' ? 'right-0' : 'left-0'} ${panelClassName}`}
        >
          {children(close)}
        </div>
      ) : null}
    </div>
  );
}
