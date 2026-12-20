import { useCallback, useEffect, useMemo, useState, type MouseEvent } from 'react';
import ReactFlow, {
  Background,
  Controls,
  Handle,
  MarkerType,
  Position,
  type Edge,
  type Node,
  type NodeProps,
} from 'reactflow';
import 'reactflow/dist/style.css';
import type { UseCaseDocument, UseCaseLabels } from '@/api/types';

/** Flow view of a use case (screen 9 of #388, issue #403), derived from the document and its labels. */

const COLUMN = 380;
const ROW = 96;
const NODE_WIDTH = 260;

type FlowNodeData = {
  /** `start`, `end`, `step` (main), `branch` (a branch's title), `branch-step`, `terminal`. */
  kind: 'start' | 'end' | 'step' | 'branch' | 'branch-step' | 'terminal';
  label: string;
  text: string;
  /** Alternative or exception, for branch nodes and their steps. */
  tone?: 'alternative' | 'exception';
  /** Element (or branch) id in the document; absent for start and end. */
  elementId?: string;
  selected?: boolean;
  /** Branch nodes: whether the branch's steps are hidden, and a summary of what is hidden. */
  collapsed?: boolean;
  summary?: string;
  /** Branch nodes with steps: show or hide them. */
  onToggle?: (branchId: string) => void;
};

function FlowNode({ data }: NodeProps<FlowNodeData>) {
  const tone =
    data.tone === 'exception'
      ? 'border-rose-600'
      : data.tone === 'alternative'
        ? 'border-sky-600'
        : 'border-stitch-accent';
  const ring = data.selected ? 'ring-2 ring-amber-500' : '';
  if (data.kind === 'start' || data.kind === 'end' || data.kind === 'terminal') {
    return (
      <div
        className={`rounded-full border-2 bg-stitch-surface px-4 py-1.5 text-center text-xs font-semibold text-stitch-fg shadow-sm ${
          data.kind === 'terminal' && data.text.includes('without') ? 'border-rose-600' : 'border-emerald-600'
        }`}
        style={{ width: NODE_WIDTH }}
      >
        <Handle type="target" id="top" position={Position.Top} className="opacity-0" />
        {data.text}
        <Handle type="source" id="bottom" position={Position.Bottom} className="opacity-0" />
      </div>
    );
  }
  const stacked =
    data.kind === 'branch' && data.collapsed
      ? 'shadow-[4px_4px_0_-1px_var(--color-stitch-surface),4px_4px_0_0_var(--color-stitch-border),8px_8px_0_-1px_var(--color-stitch-surface),8px_8px_0_0_var(--color-stitch-border)]'
      : 'shadow-sm';
  const onToggle = data.onToggle;
  const toggle =
    data.kind === 'branch' && onToggle && data.elementId ? (
      <button
        type="button"
        className="nodrag nopan inline-flex h-5 w-5 shrink-0 items-center justify-center rounded border border-stitch-border bg-stitch-elevated text-stitch-fg hover:border-stitch-accent hover:text-stitch-accent"
        aria-expanded={!data.collapsed}
        aria-label={`${data.collapsed ? 'Expand' : 'Collapse'} ${data.label || 'branch'}`}
        title={data.collapsed ? 'Show the steps' : 'Hide the steps'}
        onClick={(event: MouseEvent) => {
          event.stopPropagation();
          onToggle(data.elementId!);
        }}
      >
        <span className="material-symbols-outlined text-sm leading-none" aria-hidden>
          {data.collapsed ? 'chevron_right' : 'expand_more'}
        </span>
      </button>
    ) : null;
  return (
    <div
      className={`rounded-md border border-l-4 bg-stitch-surface px-3 py-2 text-left ${stacked} ${tone} ${ring}`}
      style={{ width: NODE_WIDTH }}
    >
      <Handle type="target" id="top" position={Position.Top} className="opacity-0" />
      <Handle type="target" id="left" position={Position.Left} className="opacity-0" />
      <Handle type="target" id="right-in" position={Position.Right} className="opacity-0" />
      <Handle type="source" id="left-out" position={Position.Left} className="opacity-0" />
      <div className="mb-0.5 flex items-center gap-1.5">
        {toggle}
        <span className="font-mono text-[11px] font-bold text-stitch-fg">{data.label}</span>
        {data.kind === 'branch' ? (
          <span
            className={`rounded-sm px-1 text-[9px] font-bold uppercase tracking-wider ${
              data.tone === 'exception'
                ? 'bg-rose-500/15 text-rose-800 dark:text-rose-300'
                : 'bg-sky-500/15 text-sky-800 dark:text-sky-300'
            }`}
          >
            {data.tone}
          </span>
        ) : null}
      </div>
      <p className={`line-clamp-3 text-xs text-stitch-fg ${data.kind === 'branch' ? 'font-semibold' : ''}`}>
        {data.text}
      </p>
      {data.kind === 'branch' && data.collapsed && data.summary ? (
        <p className="mt-1.5 border-t border-dashed border-stitch-border pt-1 text-[11px] text-stitch-muted">
          {data.summary}
        </p>
      ) : null}
      <Handle type="source" id="bottom" position={Position.Bottom} className="opacity-0" />
      <Handle type="source" id="right" position={Position.Right} className="opacity-0" />
    </div>
  );
}

const nodeTypes = { useCase: FlowNode };

const MAIN_EDGE = { stroke: 'var(--color-stitch-accent)', strokeWidth: 2 };

/** Branches that can be collapsed: those with steps to hide. */
export function collapsibleBranchIds(doc: UseCaseDocument): string[] {
  return doc.branches.filter((branch) => branch.steps.length > 0).map((branch) => branch.id);
}

function branchSummary(branch: UseCaseDocument['branches'][number], labels: UseCaseLabels): string {
  const count = `${branch.steps.length} ${branch.steps.length === 1 ? 'step' : 'steps'}`;
  const end =
    branch.end.type === 'rejoin'
      ? `continues at ${labels[branch.end.step] ?? '?'}`
      : branch.end.outcome === 'success'
        ? 'use case ends'
        : 'use case ends without success';
  return `${count} · ${end}`;
}

/**
 * Nodes and edges for a use case: the main scenario top to bottom between a
 * start and an end; the branches in one column beside it, each starting just
 * below its origin step (or below the branch before it, so that no edge runs
 * through a node), then rejoining (dashed, back to the main column) or ending.
 * A collapsed branch keeps its title node, its edge from the origin step and its
 * rejoin edge; its steps and terminal node are summarised on the title node.
 */
export function buildUseCaseFlow(
  doc: UseCaseDocument,
  labels: UseCaseLabels,
  selected: string | null = null,
  collapsed: ReadonlySet<string> = new Set(),
  onToggle?: (branchId: string) => void,
): { nodes: Node<FlowNodeData>[]; edges: Edge[] } {
  const nodes: Node<FlowNodeData>[] = [];
  const edges: Edge[] = [];
  const node = (id: string, x: number, y: number, data: FlowNodeData) =>
    nodes.push({ id, type: 'useCase', position: { x, y }, data, draggable: false });
  const arrow = { type: MarkerType.ArrowClosed };
  // Every edge names its handles: a node has several of each kind.
  const down = { sourceHandle: 'bottom', targetHandle: 'top' };

  node('start', 0, 0, {
    kind: 'start',
    label: '',
    text: doc.preconditions.length
      ? `Start: ${doc.preconditions.map((p) => p.text).join(' · ')}`
      : 'Start',
  });
  const rowOf = new Map<string, number>();
  let previous = 'start';
  doc.main.forEach((step, i) => {
    const row = i + 1;
    rowOf.set(step.id, row);
    node(step.id, 0, row * ROW, {
      kind: 'step',
      label: labels[step.id] ?? String(i + 1),
      text: step.text,
      elementId: step.id,
      selected: selected === step.id,
    });
    edges.push({ id: `${previous}->${step.id}`, source: previous, target: step.id, ...down, markerEnd: arrow, style: MAIN_EDGE });
    previous = step.id;
  });
  const endRow = doc.main.length + 1;
  node('end', 0, endRow * ROW, {
    kind: 'end',
    label: '',
    text: doc.postconditions.length
      ? `End: ${doc.postconditions.map((p) => p.text).join(' · ')}`
      : 'End',
  });
  edges.push({ id: `${previous}->end`, source: previous, target: 'end', ...down, markerEnd: arrow, style: MAIN_EDGE });

  // Rows of the branch column are taken top to bottom.
  let nextFree = 0;
  doc.branches.forEach((branch) => {
    const x = COLUMN;
    const originRow = Math.max((rowOf.get(branch.from_step) ?? 1) + 0.5, nextFree) - 0.5;
    const tone = branch.kind;
    const color = tone === 'exception' ? '#e11d48' : '#0284c7';
    const branchSelected = selected === branch.id;
    const canCollapse = branch.steps.length > 0;
    const isCollapsed = canCollapse && collapsed.has(branch.id);
    node(branch.id, x, originRow * ROW + ROW / 2, {
      kind: 'branch',
      label: labels[branch.id] ?? '',
      text: branch.title,
      tone,
      elementId: branch.id,
      selected: branchSelected,
      collapsed: isCollapsed,
      summary: isCollapsed ? branchSummary(branch, labels) : undefined,
      onToggle: canCollapse ? onToggle : undefined,
    });
    edges.push({
      id: `${branch.from_step}->${branch.id}`,
      source: branch.from_step,
      sourceHandle: 'right',
      target: branch.id,
      targetHandle: 'left',
      markerEnd: arrow,
      style: { stroke: color, strokeWidth: 1.5 },
    });
    if (isCollapsed) {
      nextFree = originRow + 1.75;
      if (branch.end.type === 'rejoin') {
        edges.push(rejoinEdge(branch.id, branch.end.step, labels, color));
      }
      return;
    }
    let last = branch.id;
    branch.steps.forEach((step, j) => {
      node(step.id, x, (originRow + j + 1) * ROW + ROW / 2, {
        kind: 'branch-step',
        label: labels[step.id] ?? '',
        text: step.text,
        tone,
        elementId: step.id,
        selected: selected === step.id || branchSelected,
      });
      edges.push({ id: `${last}->${step.id}`, source: last, target: step.id, ...down, markerEnd: arrow, style: { stroke: color, strokeWidth: 1.5 } });
      last = step.id;
    });
    const lastRow = originRow + branch.steps.length + 0.5;
    if (branch.end.type === 'rejoin') {
      nextFree = lastRow + 1;
      edges.push(rejoinEdge(last, branch.end.step, labels, color));
    } else {
      nextFree = lastRow + 2;
      const terminal = `${branch.id}:end`;
      node(terminal, x, (originRow + branch.steps.length + 1) * ROW + ROW / 2, {
        kind: 'terminal',
        label: '',
        text: branch.end.outcome === 'success' ? 'Use case ends' : 'Use case ends without success',
      });
      edges.push({ id: `${last}->${terminal}`, source: last, target: terminal, ...down, markerEnd: arrow, style: { stroke: color, strokeWidth: 1.5 } });
    }
  });
  return { nodes, edges };
}

function rejoinEdge(source: string, target: string, labels: UseCaseLabels, color: string): Edge {
  return {
    id: `${source}->rejoin:${target}`,
    source,
    sourceHandle: 'left-out',
    target,
    targetHandle: 'right-in',
    markerEnd: { type: MarkerType.ArrowClosed },
    label: `continues at ${labels[target] ?? '?'}`,
    style: { stroke: color, strokeWidth: 1.5, strokeDasharray: '6 4' },
    labelStyle: { fontSize: 10, fill: 'var(--color-stitch-fg)' },
    labelBgStyle: { fill: 'var(--color-stitch-surface)' },
  };
}

function readCollapsed(storageKey: string | undefined): Set<string> {
  if (!storageKey) return new Set();
  try {
    const raw = sessionStorage.getItem(storageKey);
    const ids: unknown = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(ids) ? ids.filter((id): id is string => typeof id === 'string') : []);
  } catch {
    return new Set();
  }
}

type Props = {
  doc: UseCaseDocument;
  labels: UseCaseLabels;
  /** The selected element or branch, shared with the document view. */
  selected: string | null;
  onSelect: (elementId: string | null) => void;
  /** Session storage key that keeps the collapsed branches while the tab is open. */
  storageKey?: string;
};

export default function UseCaseFlowView({ doc, labels, selected, onSelect, storageKey }: Props) {
  // The collapsed branches belong to one storage key; another use case starts from its own.
  const [state, setState] = useState(() => ({ key: storageKey, ids: readCollapsed(storageKey) }));
  if (state.key !== storageKey) setState({ key: storageKey, ids: readCollapsed(storageKey) });
  const collapsedIds = state.ids;
  const setCollapsedIds = useCallback(
    (update: (prev: Set<string>) => Set<string>) =>
      setState((prev) => ({ key: prev.key, ids: update(prev.ids) })),
    [],
  );

  useEffect(() => {
    if (!state.key) return;
    try {
      sessionStorage.setItem(state.key, JSON.stringify([...state.ids]));
    } catch {
      // Storage full or unavailable: the state just isn't remembered.
    }
  }, [state]);

  const collapsible = useMemo(() => collapsibleBranchIds(doc), [doc]);
  // A branch whose step is selected (for example from the document view) is shown expanded.
  const selectedOwner = useMemo(
    () => doc.branches.find((branch) => branch.steps.some((step) => step.id === selected))?.id ?? null,
    [doc, selected],
  );
  const collapsed = useMemo(() => {
    const ids = new Set(collapsible.filter((id) => collapsedIds.has(id)));
    if (selectedOwner) ids.delete(selectedOwner);
    return ids;
  }, [collapsible, collapsedIds, selectedOwner]);

  const toggle = useCallback(
    (branchId: string) => {
      const collapsing = !collapsed.has(branchId);
      // Collapsing the branch of the selected step selects the branch itself, which stays visible.
      if (collapsing && selectedOwner === branchId) onSelect(branchId);
      setCollapsedIds((prev) => {
        const next = new Set(prev);
        if (collapsing) next.add(branchId);
        else next.delete(branchId);
        return next;
      });
    },
    [collapsed, selectedOwner, onSelect],
  );

  const setAll = (collapse: boolean) => {
    if (collapse && selectedOwner) onSelect(selectedOwner);
    setCollapsedIds(() => new Set(collapse ? collapsible : []));
  };

  const { nodes, edges } = useMemo(
    () => buildUseCaseFlow(doc, labels, selected, collapsed, toggle),
    [doc, labels, selected, collapsed, toggle],
  );
  const actionClass =
    'inline-flex items-center gap-1 rounded-md border border-stitch-border bg-stitch-surface px-2 py-1 text-[11px] font-semibold text-stitch-fg shadow-sm hover:border-stitch-accent hover:text-stitch-accent disabled:cursor-not-allowed disabled:opacity-40';
  return (
    <div
      className="relative h-[640px] min-w-0 flex-1 overflow-hidden rounded-lg border border-stitch-border bg-stitch-canvas shadow-sm"
      data-testid="use-case-flow"
    >
      {collapsible.length > 0 ? (
        <div className="absolute right-2 top-2 z-10 flex gap-1.5" role="group" aria-label="Branches">
          <button
            type="button"
            className={actionClass}
            disabled={collapsed.size === 0}
            onClick={() => setAll(false)}
          >
            <span className="material-symbols-outlined text-sm" aria-hidden>
              unfold_more
            </span>
            Expand all
          </button>
          <button
            type="button"
            className={actionClass}
            disabled={collapsed.size === collapsible.length}
            onClick={() => setAll(true)}
          >
            <span className="material-symbols-outlined text-sm" aria-hidden>
              unfold_less
            </span>
            Collapse all
          </button>
        </div>
      ) : null}
      <ReactFlow
        nodes={nodes}
        edges={edges}
        nodeTypes={nodeTypes}
        fitView
        fitViewOptions={{ padding: 0.15 }}
        nodesConnectable={false}
        elementsSelectable
        onNodeClick={(_, node) => onSelect((node.data as FlowNodeData).elementId ?? null)}
        onPaneClick={() => onSelect(null)}
        proOptions={{ hideAttribution: true }}
      >
        <Background gap={24} size={1} />
        <Controls showInteractive={false} />
      </ReactFlow>
    </div>
  );
}
