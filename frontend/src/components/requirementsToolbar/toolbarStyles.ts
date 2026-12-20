/** Shared classes for the compact Requirements toolbar (issue #465). */

const focusRing =
  'outline-hidden focus-visible:ring-2 focus-visible:ring-stitch-accent focus-visible:ring-offset-0';

/** A quiet 32 px toolbar control. */
export const toolbarButton =
  `inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md px-2 text-xs font-semibold text-stitch-fg-secondary hover:bg-stitch-higher hover:text-stitch-fg aria-expanded:bg-stitch-higher aria-expanded:text-stitch-fg disabled:opacity-40 aria-disabled:cursor-not-allowed aria-disabled:opacity-50 aria-disabled:hover:bg-transparent ${focusRing}`;

/** A square 32 px icon-only toolbar control. */
export const toolbarIconButton =
  `inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-stitch-muted hover:bg-stitch-higher hover:text-stitch-fg aria-expanded:bg-stitch-higher aria-expanded:text-stitch-fg aria-pressed:text-stitch-accent disabled:opacity-40 ${focusRing}`;

/** Popover surface anchored below its trigger. */
export const popoverPanel =
  'absolute top-[calc(100%+4px)] z-60 min-w-[220px] rounded-lg border border-stitch-border bg-stitch-surface py-1 shadow-stitch';

/** One row inside a popover menu. */
export const menuItem =
  'flex w-full items-center gap-2 px-3 py-1.5 text-left text-xs text-stitch-fg hover:bg-stitch-elevated focus:bg-stitch-elevated focus:outline-hidden disabled:opacity-40 aria-disabled:opacity-40';

export const menuSectionLabel =
  'px-3 pt-2 pb-1 text-[10px] font-bold uppercase tracking-wider text-stitch-muted';

export const menuSeparator = 'my-1 h-px bg-stitch-border';

export const icon = 'material-symbols-outlined text-[18px] leading-none';
