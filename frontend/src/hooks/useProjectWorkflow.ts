import { useEffect, useMemo, useState } from 'react';
import { getRequirementWorkflow } from '@/api/client';
import type { RequirementWorkflowDocument, WorkflowTransition } from '@/api/types';

export type ProjectWorkflowSummary = {
  /** The project's workflow document; null until loaded or when it cannot be read. */
  workflow: RequirementWorkflowDocument | null;
  /** The workflow is switched on: it decides statuses instead of the legacy rules. */
  enabled: boolean;
  /** Status ids of the initial states (where new requirements start). */
  initialStatusIds: number[];
  /** Edit outcomes of the state with this status id. */
  editOutcomes: (statusId: number) => WorkflowTransition[];
};

/** Reads the project's requirement workflow; a failure reads as "disabled" (legacy rules). */
export function useProjectWorkflow(projectId: number): ProjectWorkflowSummary {
  const [workflow, setWorkflow] = useState<RequirementWorkflowDocument | null>(null);

  useEffect(() => {
    if (!Number.isFinite(projectId)) return;
    let cancelled = false;
    (async () => {
      try {
        const doc = (await getRequirementWorkflow(projectId)) ?? null;
        if (!cancelled) setWorkflow(doc);
      } catch {
        if (!cancelled) setWorkflow(null);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [projectId]);

  return useMemo(() => {
    const enabled = Boolean(workflow?.enabled);
    const initialStatusIds = (workflow?.states ?? [])
      .filter((s) => s.is_initial && s.status_id != null)
      .map((s) => s.status_id as number);
    const transitions = workflow?.transitions ?? [];
    return {
      workflow,
      enabled,
      initialStatusIds,
      editOutcomes: (statusId: number) =>
        transitions.filter((t) => t.kind === 'edit' && t.from_status_id === statusId),
    };
  }, [workflow]);
}
