import { icon } from './requirementsToolbar/toolbarStyles';

const PENDING = {
  draft: { label: 'Draft', iconName: 'edit_note', className: 'text-stitch-muted' },
  reviewed: { label: 'Reviewed', iconName: 'rate_review', className: 'text-amber-700 dark:text-amber-300' },
} as const;

/**
 * Compact approval marker for the Requirements table while its Approval column
 * is hidden (issue #462). Approved, the usual state, has no marker; a state this
 * client does not know is spelled out, so it cannot be mistaken for Approved.
 */
export function ApprovalIndicator({ state }: { state: string }) {
  const key = state.toLowerCase();
  if (key === 'approved') return null;
  if (key !== 'draft' && key !== 'reviewed') {
    return <span className="text-[10px] text-stitch-muted">{state.replace(/_/g, ' ')}</span>;
  }
  const { label, iconName, className } = PENDING[key];
  return (
    <span
      role="img"
      aria-label={`Approval: ${label}`}
      title={`Approval: ${label}`}
      className={`inline-flex shrink-0 align-middle ${className}`}
    >
      <span aria-hidden className={icon}>{iconName}</span>
    </span>
  );
}

/** Explains the markers, and what it means when there is none. */
export function ApprovalLegend() {
  return (
    <p className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-stitch-muted">
      <span>Approval:</span>
      {Object.values(PENDING).map(({ label, iconName, className }) => (
        <span key={label} className="inline-flex items-center gap-1">
          <span aria-hidden className={`${icon} ${className}`}>{iconName}</span>
          {label}
        </span>
      ))}
      <span>No icon = Approved</span>
    </p>
  );
}
