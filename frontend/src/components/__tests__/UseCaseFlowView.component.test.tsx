import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { UseCaseDocument } from '@/api/types';
import UseCaseFlowView from '@/components/useCases/UseCaseFlowView';

const doc: UseCaseDocument = {
  schema: 'marreq.use-case.v1',
  title: 'Downlink',
  primary_actor: null,
  secondary_actors: [],
  summary: null,
  preconditions: [],
  main: [
    { id: 's_One', text: 'Schedule the pass.' },
    { id: 's_Two', text: 'Receive the frames.' },
  ],
  branches: [
    {
      id: 'b_Alt',
      kind: 'alternative',
      title: 'Station unavailable',
      from_step: 's_One',
      steps: [{ id: 's_Pick', text: 'Pick the next station.' }],
      end: { type: 'rejoin', step: 's_Two' },
    },
    {
      id: 'b_Lost',
      kind: 'exception',
      title: 'Link lost',
      from_step: 's_Two',
      steps: [{ id: 's_Alarm', text: 'Raise an alarm.' }],
      end: { type: 'end', outcome: 'failure' },
    },
  ],
  postconditions: [],
};
const labels = { s_One: '1', s_Two: '2', b_Alt: 'A1', s_Pick: 'A1.1', b_Lost: 'E2', s_Alarm: 'E2.1' };
const KEY = 'marreq:use-case-flow:test';
// React Flow wraps each node in a focusable role="button", so the toggle inside is found by its label.

function Harness({ initial = null as string | null, onSelect = vi.fn() }) {
  const [selected, setSelected] = useState<string | null>(initial);
  return (
    <>
      <UseCaseFlowView
        doc={doc}
        labels={labels}
        selected={selected}
        onSelect={(id) => {
          onSelect(id);
          setSelected(id);
        }}
        storageKey={KEY}
      />
      <button type="button" onClick={() => setSelected('s_Alarm')}>
        select E2.1
      </button>
    </>
  );
}

beforeAll(() => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

afterEach(() => sessionStorage.clear());

describe('UseCaseFlowView branch collapsing', () => {
  it('collapses and expands a branch from its toggle without selecting it', async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<Harness onSelect={onSelect} />);

    expect(await screen.findByText('Pick the next station.')).toBeInTheDocument();
    const toggle = screen.getByLabelText('Collapse A1');
    expect(toggle).toHaveAttribute('aria-expanded', 'true');

    await user.click(toggle);
    expect(screen.queryByText('Pick the next station.')).not.toBeInTheDocument();
    expect(screen.getByText('Station unavailable')).toBeInTheDocument();
    expect(screen.getByText('1 step · continues at 2')).toBeInTheDocument();
    expect(screen.getByLabelText('Expand A1')).toHaveAttribute('aria-expanded', 'false');
    expect(onSelect).not.toHaveBeenCalled();
    expect(JSON.parse(sessionStorage.getItem(KEY)!)).toEqual(['b_Alt']);

    await user.click(screen.getByLabelText('Expand A1'));
    expect(screen.getByText('Pick the next station.')).toBeInTheDocument();
  });

  it('collapses and expands every branch at once', async () => {
    const user = userEvent.setup();
    render(<Harness />);

    const expandAll = await screen.findByRole('button', { name: /expand all/i });
    expect(expandAll).toBeDisabled();
    await user.click(screen.getByRole('button', { name: /collapse all/i }));
    expect(screen.queryByText('Pick the next station.')).not.toBeInTheDocument();
    expect(screen.queryByText('Raise an alarm.')).not.toBeInTheDocument();
    expect(screen.queryByText('Use case ends without success')).not.toBeInTheDocument();
    expect(screen.getByText('1 step · use case ends without success')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /collapse all/i })).toBeDisabled();

    await user.click(screen.getByRole('button', { name: /expand all/i }));
    expect(screen.getByText('Raise an alarm.')).toBeInTheDocument();
  });

  it('restores collapsed branches for the session and opens the branch of a selected step', async () => {
    const user = userEvent.setup();
    sessionStorage.setItem(KEY, JSON.stringify(['b_Lost']));
    render(<Harness />);

    expect(await screen.findByLabelText('Expand E2')).toBeInTheDocument();
    expect(screen.queryByText('Raise an alarm.')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'select E2.1' }));
    expect(screen.getByText('Raise an alarm.')).toBeInTheDocument();
  });

  it('selects the branch when the branch of the selected step is collapsed', async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<Harness initial="s_Pick" onSelect={onSelect} />);

    await user.click(await screen.findByLabelText('Collapse A1'));
    expect(onSelect).toHaveBeenCalledWith('b_Alt');
    expect(screen.queryByText('Pick the next station.')).not.toBeInTheDocument();
  });
});
