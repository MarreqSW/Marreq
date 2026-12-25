import { memo, useCallback, useMemo, type ReactNode } from 'react';
import ReactFlow, {
  Background,
  BaseEdge,
  EdgeLabelRenderer,
  Handle,
  MarkerType,
  MiniMap,
  Panel,
  Position,
  useReactFlow,
  type Edge,
  type EdgeProps,
  type Node,
  type NodeChange,
  type NodeProps,
} from 'reactflow';
import 'reactflow/dist/style.css';
import type { WorkflowState } from '@/api/types';
import {
  APPROVAL_LABELS,
  editLabel,
  moveLabel,
  stateColor,
  stateIcon,
  type EditorTransition,
  type TransitionKind,
  type WorkflowDraft,
} from './workflowModel';

/** What is selected in the editor: a state (by key) or a transition (by uid). */
export type WorkflowSelection = { type: 'state'; key: string } | { type: 'transition'; uid: string } | null;

const NODE_WIDTH = 168;
const TILE = 56;
/** Distance from a tile's centre where edges start and end. */
const EDGE_GAP = 36;
const EDIT_COLOR = '#f59e0b';

type StateNodeData = { state: WorkflowState; selected: boolean };

function Chip({ icon, children, tone = 'muted' }: { icon: string; children: ReactNode; tone?: 'muted' | 'accent' }) {
  return (
    <span
      className={`inline-flex items-center gap-0.5 rounded-full border px-1.5 py-px text-[10px] font-semibold leading-4 ${
        tone === 'accent'
          ? 'border-stitch-accent/40 text-stitch-accent'
          : 'border-stitch-border text-stitch-muted'
      } bg-stitch-surface/80`}
    >
      <span className="material-symbols-outlined text-[12px] leading-none" aria-hidden>
        {icon}
      </span>
      {children}
    </span>
  );
}

const centreHandle = {
  top: TILE / 2,
  left: '50%',
  width: 1,
  height: 1,
  minWidth: 1,
  minHeight: 1,
  border: 0,
  opacity: 0,
  transform: 'translate(-50%, -50%)',
} as const;

const StateNode = memo(function StateNode({ data }: NodeProps<StateNodeData>) {
  const { state, selected } = data;
  const color = stateColor(state);
  const count = state.requirement_count ?? 0;
  return (
    <div className="flex flex-col items-center text-center" style={{ width: NODE_WIDTH }}>
      <div
        className={`relative flex items-center justify-center rounded-2xl border-2 shadow-md transition-shadow ${
          selected ? 'ring-4 ring-stitch-accent/40' : ''
        }`}
        style={{ width: TILE, height: TILE, borderColor: color, backgroundColor: `${color}26` }}
      >
        <span className="material-symbols-outlined text-[28px]" style={{ color }} aria-hidden>
          {stateIcon(state)}
        </span>
        {count > 0 ? (
          <span
            className="absolute -right-2 -top-2 min-w-5 rounded-full border border-stitch-border bg-stitch-surface px-1 text-[10px] font-bold leading-4 text-stitch-fg"
            title={`${count} requirement${count === 1 ? '' : 's'} in this state`}
          >
            {count}
          </span>
        ) : null}
        <Handle type="target" id="c" position={Position.Top} style={centreHandle} isConnectable={false} />
        <Handle type="source" id="c" position={Position.Top} style={centreHandle} isConnectable={false} />
      </div>
      <div className="mt-1.5 max-w-full truncate text-sm font-bold text-stitch-fg">{state.title || '—'}</div>
      <div className="mt-1 flex flex-wrap justify-center gap-1">
        {state.is_initial ? <Chip icon="flag">initial</Chip> : null}
        {state.approval_level ? (
          <Chip icon={state.approval_level === 'approved' ? 'verified' : 'edit_note'}>
            {APPROVAL_LABELS[state.approval_level].toLowerCase()}
          </Chip>
        ) : null}
        {state.requires_closed_out ? <Chip icon="task_alt">close-out</Chip> : null}
        {state.is_final ? <Chip icon="block">final</Chip> : null}
        {state.key.startsWith('new:') ? (
          <Chip icon="add" tone="accent">
            new
          </Chip>
        ) : null}
      </div>
    </div>
  );
});

type FlowEdgeData = {
  transition: EditorTransition;
  label: string;
  /** Perpendicular distance of the curve's middle from the straight line (signed). */
  offset: number;
  selected: boolean;
  color: string;
  onSelect: (uid: string) => void;
};

function WorkflowEdge({ id, sourceX, sourceY, targetX, targetY, data, markerEnd }: EdgeProps<FlowEdgeData>) {
  if (!data) return null;
  const { transition, offset, selected, color, label } = data;
  const isEdit = transition.kind === 'edit';
  const sx = sourceX;
  const sy = sourceY;
  const tx = targetX;
  const ty = targetY;
  let path: string;
  let labelX: number;
  let labelY: number;
  if (Math.hypot(tx - sx, ty - sy) < 1) {
    // A state's edit outcome that stays in the same state: a loop above the tile.
    const lift = 70 + Math.abs(offset) / 3;
    path = `M ${sx - 14} ${sy - EDGE_GAP + 6} C ${sx - 60} ${sy - EDGE_GAP - lift}, ${sx + 60} ${sy - EDGE_GAP - lift}, ${sx + 14} ${sy - EDGE_GAP + 6}`;
    labelX = sx;
    labelY = sy - EDGE_GAP - lift * 0.75;
  } else {
    const dx = tx - sx;
    const dy = ty - sy;
    const len = Math.hypot(dx, dy);
    const nx = -dy / len;
    const ny = dx / len;
    const cx = (sx + tx) / 2 + nx * offset * 2;
    const cy = (sy + ty) / 2 + ny * offset * 2;
    const toward = (fromX: number, fromY: number) => {
      const vx = cx - fromX;
      const vy = cy - fromY;
      const l = Math.hypot(vx, vy) || 1;
      return [fromX + (vx / l) * EDGE_GAP, fromY + (vy / l) * EDGE_GAP] as const;
    };
    const [ax, ay] = toward(sx, sy);
    const [bx, by] = toward(tx, ty);
    path = `M ${ax} ${ay} Q ${cx} ${cy} ${bx} ${by}`;
    labelX = (ax + 2 * cx + bx) / 4;
    labelY = (ay + 2 * cy + by) / 4;
  }
  return (
    <>
      <BaseEdge
        id={id}
        path={path}
        markerEnd={markerEnd}
        interactionWidth={18}
        style={{
          stroke: color,
          strokeWidth: selected ? 3 : 1.75,
          strokeDasharray: isEdit ? '6 5' : undefined,
        }}
      />
      <EdgeLabelRenderer>
        <button
          type="button"
          className={`nodrag nopan absolute inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-semibold shadow-sm ${
            isEdit
              ? 'border-amber-500/60 bg-stitch-surface text-amber-700 dark:text-amber-300'
              : 'border-stitch-border bg-stitch-surface text-stitch-fg'
          } ${selected ? 'ring-2 ring-stitch-accent' : ''}`}
          style={{ transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`, pointerEvents: 'all' }}
          onClick={(event) => {
            event.stopPropagation();
            data.onSelect(transition.uid);
          }}
        >
          {isEdit ? (
            <span className="material-symbols-outlined text-[13px] leading-none" aria-hidden>
              edit
            </span>
          ) : null}
          {transition.reviewers_only ? (
            <span className="material-symbols-outlined text-[13px] leading-none text-amber-500" aria-label="Reviewers only">
              shield
            </span>
          ) : null}
          {label}
          {transition.requires_reason ? (
            <span className="material-symbols-outlined text-[13px] leading-none text-stitch-muted" aria-label="Reason required">
              chat
            </span>
          ) : null}
        </button>
      </EdgeLabelRenderer>
    </>
  );
}

const nodeTypes = { wfState: StateNode };
const edgeTypes = { wf: WorkflowEdge };

/** Signed curve offsets: moves in two lanes per pair, edits arc further out. */
function edgeOffsets(draft: WorkflowDraft, positions: Map<string, { x: number; y: number }>): Map<string, number> {
  const seen = new Map<string, number>();
  const offsets = new Map<string, number>();
  for (const t of draft.transitions) {
    const group = `${t.from_key}>${t.to_key}:${t.kind}`;
    const index = seen.get(group) ?? 0;
    seen.set(group, index + 1);
    if (t.kind === 'move') {
      offsets.set(t.uid, -(16 + 26 * index));
    } else {
      const a = positions.get(t.from_key);
      const b = positions.get(t.to_key);
      const length = a && b ? Math.hypot(b.x - a.x, b.y - a.y) : 0;
      offsets.set(t.uid, Math.max(56, length * 0.16) + 30 * index);
    }
  }
  return offsets;
}

function ToolbarButton({
  icon,
  label,
  onClick,
  disabled,
  tone,
  iconOnly,
}: {
  icon: string;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  tone?: 'edit';
  iconOnly?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      aria-label={iconOnly ? label : undefined}
      title={iconOnly ? label : undefined}
      className={`inline-flex items-center gap-1.5 rounded-md border border-stitch-border bg-stitch-surface px-2.5 py-1.5 text-xs font-semibold transition-colors hover:border-stitch-accent/50 disabled:opacity-40 ${
        tone === 'edit' ? 'text-amber-700 dark:text-amber-300' : 'text-stitch-fg'
      }`}
    >
      <span className="material-symbols-outlined text-base leading-none" aria-hidden>
        {icon}
      </span>
      {iconOnly ? null : label}
    </button>
  );
}

function CanvasControls({ onTidy, editable }: { onTidy: () => void; editable: boolean }) {
  const flow = useReactFlow();
  return (
    <div className="flex gap-1 rounded-lg border border-stitch-border bg-stitch-elevated/90 p-1 shadow-sm backdrop-blur-xs">
      <ToolbarButton icon="auto_awesome_mosaic" label="Tidy" onClick={() => { onTidy(); requestAnimationFrame(() => flow.fitView({ padding: 0.2 })); }} disabled={!editable} />
      <ToolbarButton icon="remove" label="Zoom out" iconOnly onClick={() => flow.zoomOut()} />
      <ToolbarButton icon="add" label="Zoom in" iconOnly onClick={() => flow.zoomIn()} />
      <ToolbarButton icon="fit_screen" label="Fit to view" iconOnly onClick={() => flow.fitView({ padding: 0.2 })} />
    </div>
  );
}

type Props = {
  draft: WorkflowDraft;
  selection: WorkflowSelection;
  editable: boolean;
  onSelect: (selection: WorkflowSelection) => void;
  onMoveState: (key: string, x: number, y: number) => void;
  onAddState: () => void;
  onAddTransition: (kind: TransitionKind) => void;
  onTidy: () => void;
  height?: number;
};

/** React Flow canvas of the requirement workflow: states as tiles, moves and edit outcomes as edges. */
export default function WorkflowCanvas({
  draft,
  selection,
  editable,
  onSelect,
  onMoveState,
  onAddState,
  onAddTransition,
  onTidy,
  height = 520,
}: Props) {
  const positions = useMemo(
    () =>
      new Map(
        draft.states.map((s) => [
          s.key,
          { x: (s.canvas_x ?? 0) + NODE_WIDTH / 2, y: (s.canvas_y ?? 0) + TILE / 2 },
        ]),
      ),
    [draft.states],
  );

  const nodes = useMemo<Node<StateNodeData>[]>(
    () =>
      draft.states.map((state) => ({
        id: state.key,
        type: 'wfState',
        position: { x: state.canvas_x ?? 0, y: state.canvas_y ?? 0 },
        data: { state, selected: selection?.type === 'state' && selection.key === state.key },
        ariaLabel: `State ${state.title}`,
      })),
    [draft.states, selection],
  );

  const selectTransition = useCallback(
    (uid: string) => onSelect({ type: 'transition', uid }),
    [onSelect],
  );

  const edges = useMemo<Edge<FlowEdgeData>[]>(() => {
    const offsets = edgeOffsets(draft, positions);
    const byKey = new Map(draft.states.map((s) => [s.key, s]));
    return draft.transitions
      .filter((t) => byKey.has(t.from_key) && byKey.has(t.to_key))
      .map((t) => {
        const source = byKey.get(t.from_key)!;
        const target = byKey.get(t.to_key)!;
        const color = t.kind === 'edit' ? EDIT_COLOR : stateColor(source);
        return {
          id: t.uid,
          type: 'wf',
          source: t.from_key,
          target: t.to_key,
          sourceHandle: 'c',
          targetHandle: 'c',
          markerEnd: { type: MarkerType.ArrowClosed, color, width: 16, height: 16 },
          data: {
            transition: t,
            label: t.kind === 'edit' ? editLabel(t) : moveLabel(t, target),
            offset: offsets.get(t.uid) ?? 0,
            selected: selection?.type === 'transition' && selection.uid === t.uid,
            color,
            onSelect: selectTransition,
          },
        };
      });
  }, [draft, positions, selection, selectTransition]);

  const onNodesChange = useCallback(
    (changes: NodeChange[]) => {
      if (!editable) return;
      for (const change of changes) {
        if (change.type === 'position' && change.position) {
          onMoveState(change.id, change.position.x, change.position.y);
        }
      }
    },
    [editable, onMoveState],
  );

  const colorOf = useCallback((node: Node<StateNodeData>) => stateColor(node.data.state), []);

  return (
    <div
      className="overflow-hidden rounded-xl border border-stitch-border bg-stitch-canvas"
      style={{ height }}
    >
      <ReactFlow
        nodes={nodes}
        edges={edges}
        nodeTypes={nodeTypes}
        edgeTypes={edgeTypes}
        onNodesChange={onNodesChange}
        onNodeClick={(_, node) => onSelect({ type: 'state', key: node.id })}
        onEdgeClick={(_, edge) => onSelect({ type: 'transition', uid: edge.id })}
        nodesDraggable={editable}
        nodesConnectable={false}
        elementsSelectable
        fitView
        fitViewOptions={{ padding: 0.2 }}
        minZoom={0.3}
        maxZoom={2}
        proOptions={{ hideAttribution: true }}
      >
        <Background gap={24} size={1} />
        <Panel position="top-left">
          <div className="flex gap-1 rounded-lg border border-stitch-border bg-stitch-elevated/90 p-1 shadow-sm backdrop-blur-xs">
            <ToolbarButton icon="add_circle" label="State" onClick={onAddState} disabled={!editable} />
            <ToolbarButton icon="arrow_right_alt" label="Transition" onClick={() => onAddTransition('move')} disabled={!editable || draft.states.length === 0} />
            <ToolbarButton icon="edit" label="Edit rule" tone="edit" onClick={() => onAddTransition('edit')} disabled={!editable || draft.states.length === 0} />
          </div>
        </Panel>
        <Panel position="top-right">
          <CanvasControls onTidy={onTidy} editable={editable} />
        </Panel>
        <Panel position="bottom-left">
          <div className="flex flex-wrap items-center gap-3 rounded-lg border border-stitch-border bg-stitch-elevated/90 px-3 py-1.5 text-[11px] text-stitch-muted shadow-sm backdrop-blur-xs">
            <span className="inline-flex items-center gap-1.5">
              <svg width="22" height="6" aria-hidden>
                <line x1="0" y1="3" x2="22" y2="3" stroke="currentColor" strokeWidth="2" />
              </svg>
              Move
            </span>
            <span className="inline-flex items-center gap-1.5">
              <svg width="22" height="6" aria-hidden>
                <line x1="0" y1="3" x2="22" y2="3" stroke={EDIT_COLOR} strokeWidth="2" strokeDasharray="5 4" />
              </svg>
              Where an edit lands
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="material-symbols-outlined text-[14px] text-amber-500" aria-hidden>
                shield
              </span>
              Reviewers only
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="material-symbols-outlined text-[14px]" aria-hidden>
                chat
              </span>
              Reason required
            </span>
          </div>
        </Panel>
        <MiniMap
          position="bottom-right"
          pannable
          zoomable
          nodeColor={colorOf}
          nodeStrokeWidth={0}
          maskColor="rgba(0,0,0,0.25)"
          style={{ width: 168, height: 104 }}
          className="overflow-hidden rounded-lg! border! border-stitch-border! bg-stitch-surface!"
          ariaLabel="Workflow overview"
        />
      </ReactFlow>
    </div>
  );
}
