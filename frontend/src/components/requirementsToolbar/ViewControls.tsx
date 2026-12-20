import type { RequirementsColumnId, RequirementsSortColumn } from '@/api/types';
import ToolbarMenu from './ToolbarMenu';
import { icon, menuItem, menuSectionLabel, menuSeparator, toolbarButton, toolbarIconButton } from './toolbarStyles';

const SORT_LABELS: Record<Exclude<RequirementsSortColumn, null>, string> = {
  key: 'Key',
  title: 'Title',
  category: 'Category',
  status: 'Status',
  approval: 'Approval',
  modified: 'Modified',
  author: 'Author',
};

const COLUMN_LABELS: [RequirementsColumnId, string][] = [
  ['key', 'Key'],
  ['title', 'Title'],
  ['category', 'Category'],
  ['parents', 'Parents'],
  ['status', 'Status'],
  ['approval', 'Approval'],
  ['verification', 'Verification'],
  ['modified', 'Modified'],
  ['author', 'Author'],
  ['actions', 'Actions'],
];

function check(on: boolean) {
  return (
    <span aria-hidden className={`${icon} ${on ? 'text-stitch-accent' : 'text-transparent'}`}>
      check
    </span>
  );
}

/** Sort column and direction in one compact menu (Table and List). */
export function SortMenu({
  column,
  dir,
  onChange,
}: {
  column: RequirementsSortColumn;
  dir: 'asc' | 'desc';
  onChange: (column: RequirementsSortColumn, dir: 'asc' | 'desc') => void;
}) {
  const current = column ? `${SORT_LABELS[column]} ${dir === 'asc' ? '↑' : '↓'}` : 'Default';
  return (
    <ToolbarMenu
      label={`Sort requirements: ${current}`}
      title="Sort"
      menuLabel="Sort requirements"
      align="right"
      triggerClassName={toolbarButton}
      trigger={
        <>
          <span aria-hidden className={icon}>swap_vert</span>
          <span className={column ? 'hidden text-stitch-accent @3xl:inline' : 'hidden @5xl:inline'}>
            {column ? current : 'Sort'}
          </span>
        </>
      }
    >
      {(close) => (
        <>
          <p aria-hidden className={menuSectionLabel}>Sort by</p>
          <div role="group" aria-label="Sort by">
            {([null, ...Object.keys(SORT_LABELS)] as RequirementsSortColumn[]).map((c) => (
              <button
                key={c ?? 'default'}
                type="button"
                role="menuitemradio"
                aria-checked={c === column}
                onClick={() => {
                  onChange(c, c ? dir : 'asc');
                  close(true);
                }}
                className={menuItem}
              >
                {check(c === column)}
                {c ? SORT_LABELS[c] : 'Default order'}
              </button>
            ))}
          </div>
          <div className={menuSeparator} />
          <div role="group" aria-label="Direction">
            {(['asc', 'desc'] as const).map((d) => (
              <button
                key={d}
                type="button"
                role="menuitemradio"
                aria-checked={column !== null && dir === d}
                aria-disabled={column === null || undefined}
                disabled={column === null}
                onClick={() => {
                  onChange(column, d);
                  close(true);
                }}
                className={menuItem}
              >
                {check(column !== null && dir === d)}
                {d === 'asc' ? 'Ascending' : 'Descending'}
              </button>
            ))}
          </div>
        </>
      )}
    </ToolbarMenu>
  );
}

/** Visible Table columns. The menu stays open so several can be toggled. */
export function ColumnsMenu({
  isVisible,
  onToggle,
}: {
  isVisible: (id: RequirementsColumnId) => boolean;
  onToggle: (id: RequirementsColumnId) => void;
}) {
  return (
    <ToolbarMenu
      label="Columns"
      title="Columns"
      menuLabel="Visible columns"
      align="right"
      triggerClassName={toolbarIconButton}
      trigger={<span aria-hidden className={icon}>view_column</span>}
    >
      {() => (
        <>
          <p aria-hidden className={menuSectionLabel}>Columns</p>
          {COLUMN_LABELS.map(([id, label]) => (
            <button
              key={id}
              type="button"
              role="menuitemcheckbox"
              aria-checked={isVisible(id)}
              onClick={() => onToggle(id)}
              className={menuItem}
            >
              {check(isVisible(id))}
              {label}
            </button>
          ))}
        </>
      )}
    </ToolbarMenu>
  );
}

export type OverflowAction = {
  id: string;
  label: string;
  iconName: string;
  onSelect: () => void;
  disabled?: boolean;
  busy?: boolean;
};

/** "More actions": exports and other secondary commands. */
export function OverflowMenu({ actions }: { actions: OverflowAction[] }) {
  return (
    <ToolbarMenu
      label="More actions"
      title="More actions"
      menuLabel="More actions"
      align="right"
      triggerClassName={toolbarIconButton}
      trigger={<span aria-hidden className={icon}>more_horiz</span>}
    >
      {(close) =>
        actions.map((a) => (
          <button
            key={a.id}
            type="button"
            role="menuitem"
            aria-disabled={a.disabled || a.busy || undefined}
            disabled={a.disabled || a.busy}
            onClick={() => {
              close(true);
              a.onSelect();
            }}
            className={menuItem}
          >
            <span aria-hidden className={`${icon}${a.busy ? ' animate-spin' : ''}`}>
              {a.busy ? 'progress_activity' : a.iconName}
            </span>
            {a.label}
          </button>
        ))
      }
    </ToolbarMenu>
  );
}
