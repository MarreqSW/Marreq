/**
 * MCP tools for the configurable requirement workflow: read, check and replace
 * a project's workflow, and move one requirement along it. Reads need
 * read_extended or draft_write; writes need draft_write.
 */

import { z } from "zod";
import { contextAllowsReadExtended } from "./context.js";
import type { MarreqClient } from "./client.js";
import type { GapToolDeps } from "./gap-tools.js";

type AnyArgs = Record<string, any>; // eslint-disable-line @typescript-eslint/no-explicit-any
type WorkflowInput = Parameters<MarreqClient["updateRequirementWorkflow"]>[0];

const id = (what: string) => z.number().int().positive().describe(what);

const workflowState = z.looseObject({
  key: z.string().min(1).describe("Status id as a string for an existing state, or new:<name> for a state the save creates."),
  status_id: z.number().int().positive().nullable().optional(),
  title: z.string(),
  tag: z.string(),
  description: z.string().optional(),
  tag_color: z.string().nullable().optional(),
  approval_level: z.enum(["draft", "reviewed", "approved"]).nullable().optional()
    .describe("Approval a requirement takes on entering the state; null keeps its approval."),
  is_initial: z.boolean().optional(),
  is_final: z.boolean().optional(),
  requires_closed_out: z.boolean().optional().describe("Entering the state needs a closed verification close-out."),
  position: z.number().int().optional(),
  canvas_x: z.number().nullable().optional(),
  canvas_y: z.number().nullable().optional(),
});

const workflowTransition = z.looseObject({
  id: z.number().int().positive().nullable().optional(),
  from_key: z.string().min(1),
  to_key: z.string().min(1),
  from_status_id: z.number().int().positive().nullable().optional(),
  to_status_id: z.number().int().positive().nullable().optional(),
  kind: z.enum(["move", "edit"])
    .describe("move changes the state only; edit names where a requirement in from_key lands when its text is edited."),
  label: z.string().max(80).optional().describe("For edit transitions, the change kind that tells several edits from one state apart."),
  reviewers_only: z.boolean().optional(),
  requires_reason: z.boolean().optional(),
  position: z.number().int().optional(),
});

const workflowDocument = z.looseObject({
  enabled: z.boolean().describe("false keeps the legacy status and approval rules."),
  states: z.array(workflowState),
  transitions: z.array(workflowTransition),
}).describe(
  "Workflow document as get_requirement_workflow or get_requirement_workflow_template returns it (project_id, issues and other read-only fields are ignored)."
);

/** Only the fields PUT and validate read; the rest of a read document is dropped. */
const workflowBody = (workflow: AnyArgs): WorkflowInput => ({
  enabled: workflow.enabled,
  states: workflow.states,
  transitions: workflow.transitions,
});

/** The audit trail records the shape of the document, not all of it. */
const workflowSummary = (a: AnyArgs) => ({
  enabled: a.workflow?.enabled,
  states: a.workflow?.states?.length,
  transitions: a.workflow?.transitions?.length,
});

export function registerWorkflowTools(deps: GapToolDeps) {
  const { server, ctx, forProject, projectField, withAudit, jsonContent } = deps;

  const add = (spec: {
    name: string;
    description: string;
    shape: z.ZodRawShape;
    run: (client: MarreqClient, args: AnyArgs) => Promise<unknown>;
    write?: boolean;
    destructive?: boolean;
    sameProjectOnly?: boolean;
    summary?: (args: AnyArgs) => unknown;
  }) => {
    server.registerTool(
      spec.name,
      {
        description: spec.description,
        inputSchema: z.object({ ...projectField, ...spec.shape }),
        ...(spec.destructive ? { annotations: { destructiveHint: true } } : {}),
      },
      async (args: AnyArgs) => {
        if (spec.sameProjectOnly && !ctx.remote && args?.project_id !== undefined && args.project_id !== ctx.projectId) {
          throw new Error("project_id must match MARREQ_PROJECT_ID in stdio mode");
        }
        const toolClient = forProject(args?.project_id);
        const summary = spec.summary ? spec.summary(args ?? {}) : args ?? {};
        const out = await withAudit(toolClient, spec.name, JSON.stringify(summary), Boolean(spec.write), () =>
          spec.run(toolClient, args ?? {})
        );
        return { content: [jsonContent(out)] };
      }
    );
  };

  // ----- RX: read_extended and up -----

  if (contextAllowsReadExtended(ctx)) {
    add({
      name: "get_requirement_workflow",
      description:
        "The project's requirement workflow: every requirement status as a state (approval it sets, initial/final, close-out gate, requirement_count), the move and edit transitions between them, and validation issues. enabled=false means the legacy status and approval rules apply.",
      shape: {},
      run: (c) => c.getRequirementWorkflow(),
    });

    add({
      name: "get_requirement_workflow_template",
      description:
        "The default workflow laid over the project's statuses (matching statuses are reused). Nothing is stored; to adopt it, send it to update_requirement_workflow with enabled=true.",
      shape: {},
      run: (c) => c.getRequirementWorkflowTemplate(),
    });

    add({
      name: "validate_requirement_workflow",
      description:
        "Check a workflow document without saving it: returns can_save, can_enable and the issues (errors and warnings). Run it before update_requirement_workflow.",
      shape: { workflow: workflowDocument },
      summary: workflowSummary,
      run: (c, a) => c.validateRequirementWorkflow(workflowBody(a.workflow)),
    });

    add({
      name: "list_requirement_transitions",
      description:
        "Where one requirement can go from its current state: each move with its target state, whether the caller may take it (allowed) or why not (blocked_reason), and the edit outcomes, whose labels are the change_kind values patch_requirement accepts. Empty when the workflow is disabled.",
      shape: { requirement_id: id("Requirement id") },
      run: (c, a) => c.listRequirementTransitions(a.requirement_id),
    });
  }

  // ----- DW: draft_write -----

  if (ctx.mode === "draft_write") {
    add({
      name: "update_requirement_workflow",
      description:
        "Replace the project's whole requirement workflow. This is a full replace, not a patch: send every state and transition to keep. Project statuses missing from states are DELETED (refused while a requirement uses them or for default statuses); states keyed new:<name> create statuses. Work as get_requirement_workflow → change the document → validate_requirement_workflow → update_requirement_workflow, and confirm deletions with the user first. A document with errors is refused with 422. Requires draft_write and manage_project_configuration; delegated OAuth requires configuration:write.",
      shape: { workflow: workflowDocument },
      write: true,
      destructive: true,
      sameProjectOnly: true,
      summary: workflowSummary,
      run: (c, a) => c.updateRequirementWorkflow(workflowBody(a.workflow)),
    });

    add({
      name: "transition_requirement",
      description:
        "Move a requirement to another state along a move transition of the enabled workflow (see list_requirement_transitions). Its text is unchanged; a new version records the state and the approval the target state carries. Reviewer-only moves and moves that raise approval need a project reviewer and, over OAuth, the requirements:approve scope; never approve without an explicit user instruction. Refused (422) when the move is not in the workflow, a required reason is missing or the target needs a closed close-out; 409 when expected_version_id is stale.",
      shape: {
        requirement_id: id("Requirement id"),
        to_status_id: id("Status id of the target state"),
        reason: z.string().min(1).optional().describe("Why the move is made; required when the transition asks for a reason."),
        expected_version_id: id("Current version id from the requirement read; a stale id is rejected.").optional(),
      },
      write: true,
      summary: (a) => ({
        requirement_id: a.requirement_id,
        to_status_id: a.to_status_id,
        expected_version_id: a.expected_version_id,
        reason_length: a.reason?.length,
      }),
      run: (c, a) =>
        c.transitionRequirement(a.requirement_id, {
          to_status_id: a.to_status_id,
          ...(a.reason != null ? { reason: a.reason } : {}),
          ...(a.expected_version_id != null ? { expected_version_id: a.expected_version_id } : {}),
        }),
    });
  }
}
