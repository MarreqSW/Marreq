#!/usr/bin/env node
import { buildInfo } from "./build-info.js";
import { pathToFileURL } from "node:url";
import { randomUUID } from "node:crypto";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";
import { contextAllowsReadExtended, loadContext } from "./context.js";
import type { SessionContext } from "./context.js";
import { MarreqAuthenticationError, MarreqClient } from "./client.js";
import { loadTransportConfig, startRemoteServer } from "./remote.js";
import { registerGapTools } from "./gap-tools.js";
import { registerWorkflowTools } from "./workflow-tools.js";
import { paginate, paginationFields } from "./pagination.js";
import { registerResources } from "./resources.js";
import { registerPrompts } from "./prompts.js";

/** Requirement statements and verification descriptions use "Marreq statement Markdown" (marreq-core/src/rich_text.rs). */
const DESCRIPTION_FORMAT =
  "Verification description in Marreq statement Markdown: paragraphs separated by a blank line, '- ' bulleted and '1. ' numbered lists, **bold**, *italic*, `code`, [label](https://...) links (http/https/mailto only). Max 2000 bytes including markup.";
const STATEMENT_FORMAT =
  "Requirement statement in Marreq statement Markdown: paragraphs separated by a blank line, '- ' bulleted and '1. ' numbered lists, **bold**, *italic*, `code`, [label](https://...) links (http/https/mailto only). Max 2000 bytes including markup.";

function jsonContent(data: unknown) {
  const text =
    typeof data === "string" ? data : JSON.stringify(data, null, 2);
  return { type: "text" as const, text };
}

async function withAudit<T>(
  client: MarreqClient,
  toolName: string,
  paramsSummary: string,
  isWrite: boolean,
  fn: () => Promise<T>
) {
  let resultSummary: string;
  try {
    const out = await fn();
    resultSummary =
      typeof out === "object"
        ? JSON.stringify(out).slice(0, 500)
        : String(out);
    await client.postAudit({
      project_id: client.projectId || undefined,
      session_id: client.sessionId,
      tool_name: toolName,
      params_summary: paramsSummary,
      result_summary: resultSummary,
      is_write: isWrite,
    }).catch((error) => {
      console.error(`MCP audit persistence failed for ${toolName}: ${error instanceof Error ? error.message : "unknown error"}`);
    });
    return out;
  } catch (err) {
    resultSummary = err instanceof Error ? err.message : String(err);
    await client.postAudit({
      project_id: client.projectId || undefined,
      session_id: client.sessionId,
      tool_name: toolName,
      params_summary: paramsSummary,
      result_summary: `error: ${resultSummary}`,
      is_write: isWrite,
    }).catch((auditError) => {
      console.error(`MCP audit persistence failed for ${toolName}: ${auditError instanceof Error ? auditError.message : "unknown error"}`);
    });
    throw err;
  }
}

export function createMarreqServer(ctx: SessionContext) {
  const client = new MarreqClient(ctx);
  const projectField = { project_id: z.number().int().positive().optional() };
  const operationKey = ctx.remote
    ? z.string().min(16).max(200)
    : z.string().min(16).max(200).optional();
  const forProject = (projectId: number | undefined) => {
    if (!ctx.remote) return client;
    if (!projectId) throw new Error("project_id is required in remote mode");
    return client.withProject(projectId);
  };

  const server = new McpServer({
    name: "marreq-mcp-server",
    version: buildInfo.version,
  });

  // MCP SDK 1.x does not yet model ChatGPT's top-level `securitySchemes`
  // extension. Decorate only the public tools/list handler result so the wire
  // representation is correct while keeping the SDK responsible for schemas,
  // dispatch, and validation.
  const protocol = server.server as unknown as {
    setRequestHandler: (schema: unknown, handler: (...args: unknown[]) => unknown) => void;
  };
  const setRequestHandler = protocol.setRequestHandler.bind(protocol);
  protocol.setRequestHandler = (schema, handler) => setRequestHandler(schema, async (...args) => {
    const result = await handler(...args) as { tools?: Array<Record<string, unknown>> };
    if (Array.isArray(result?.tools)) {
      result.tools = result.tools.map((tool) => {
        const metadata = tool._meta as Record<string, unknown> | undefined;
        const securitySchemes = metadata?.securitySchemes;
        if (!securitySchemes) return tool;
        const { securitySchemes: _legacy, ...remainingMetadata } = metadata;
        return {
          ...tool,
          securitySchemes,
          ...(Object.keys(remainingMetadata).length ? { _meta: remainingMetadata } : { _meta: undefined }),
        };
      });
    }
    return result;
  });

  const toolScopes: Record<string, string[]> = {
    list_projects: ["projects:read"],
    get_requirement: ["requirements:read"],
    list_requirements: ["requirements:read"],
    get_versions: ["requirements:read"],
    semantic_search_requirements: ["requirements:read"],
    compare_versions: ["requirements:read"],
    get_requirement_activity: ["requirements:read"],
    list_requirement_comments: ["requirements:read"],
    list_project_catalog: ["requirements:read"],
    create_category: ["configuration:write"],
    update_category: ["configuration:write"],
    create_applicability: ["configuration:write"],
    update_applicability: ["configuration:write"],
    create_requirement: ["requirements:write"],
    patch_requirement: ["requirements:write"],
    create_requirement_comment: ["requirements:write"],
    set_approval: ["requirements:approve"],
    list_verifications: ["verifications:read"],
    get_verification: ["verifications:read"],
    get_verification_activity: ["verifications:read"],
    create_verification: ["verifications:write"],
    update_verification: ["verifications:write"],
    trace_up: ["requirements:read", "traceability:read"],
    trace_down: ["requirements:read", "verifications:read", "traceability:read"],
    coverage_report: ["traceability:read"],
    dependency_matrix: ["requirements:read", "traceability:read"],
    get_verification_matrix: ["traceability:read"],
    put_verification_matrix: ["traceability:write"],
    clear_suspect: ["traceability:write"],
    get_baseline: ["baselines:read"],
    list_baselines: ["baselines:read"],
    diff_baselines: ["baselines:read"],
    diff_baseline_vs_current: ["requirements:read", "baselines:read"],
    create_baseline: ["baselines:write"],
    list_use_cases: ["use_cases:read"],
    get_use_case: ["use_cases:read"],
    get_use_case_diff: ["use_cases:read"],
    list_use_case_links: ["use_cases:read"],
    create_use_case: ["use_cases:write"],
    edit_use_case_draft: ["use_cases:write"],
    publish_use_case_draft: ["use_cases:write"],
    link_use_case_element: ["use_cases:write"],
    // Tool gaps (issue #416)
    list_requirement_link_types: ["traceability:read"],
    list_requirement_links: ["traceability:read"],
    link_requirements: ["traceability:write"],
    unlink_requirements: ["traceability:write"],
    unlink_use_case_element: ["use_cases:write"],
    clear_use_case_link_suspect: ["use_cases:write"],
    list_linked_use_cases: ["use_cases:read"],
    ask_requirements: ["requirements:read"],
    list_project_members: ["projects:read"],
    list_reviewers: ["projects:read"],
    get_my_permissions: ["projects:read"],
    list_saved_views: ["requirements:read"],
    list_attachments: ["requirements:read", "verifications:read"],
    get_attention: ["projects:read"],
    list_use_case_versions: ["use_cases:read"],
    list_use_case_comments: ["use_cases:read"],
    create_use_case_comment: ["use_cases:write"],
    discard_use_case_draft: ["use_cases:write"],
    get_close_out: ["requirements:read"],
    impacted_tests: ["requirements:read", "verifications:read"],
    list_verification_snapshots: ["verifications:read"],
    compare_verification_snapshots: ["verifications:read"],
    set_verification_field: ["verifications:write"],
    get_baseline_contents: ["baselines:read"],
    diff_baseline_verification_vs_current: ["verifications:read", "baselines:read"],
    // Requirement workflow
    get_requirement_workflow: ["requirements:read"],
    get_requirement_workflow_template: ["requirements:read"],
    validate_requirement_workflow: ["requirements:read"],
    list_requirement_transitions: ["requirements:read"],
    update_requirement_workflow: ["configuration:write"],
    transition_requirement: ["requirements:write"],
  };
  const originalRegisterTool = server.registerTool.bind(server);
  const unsafeRegisterTool = originalRegisterTool as unknown as (
    name: string,
    config: Record<string, unknown>,
    callback: (...args: unknown[]) => Promise<unknown>
  ) => unknown;
  server.registerTool = ((name: string, config: Record<string, unknown>, callback: (...args: unknown[]) => unknown) => {
    const scopes = toolScopes[name];
    const mutating = scopes?.some((scope) => scope.endsWith(":write") || scope.endsWith(":approve")) ?? false;
    const replayProtectedCreate = [
      "create_requirement",
      "create_baseline",
      "create_requirement_comment",
      "create_verification",
      "create_use_case",
      "publish_use_case_draft",
      "link_requirements",
      "create_use_case_comment",
    ].includes(name);
    const annotations = {
      readOnlyHint: !mutating,
      destructiveHint: false,
      idempotentHint: !mutating || Boolean(ctx.remote && replayProtectedCreate),
      openWorldHint: false,
      ...((config.annotations as Record<string, unknown> | undefined) ?? {}),
    };
    const securedConfig = ctx.remote && scopes
      ? { ...config, annotations, _meta: { ...((config._meta as Record<string, unknown> | undefined) ?? {}), securitySchemes: [{ type: "oauth2", scopes }] } }
      : { ...config, annotations };
    return unsafeRegisterTool(name, securedConfig, async (...args: unknown[]) => {
      try {
        return await callback(...args);
      } catch (error) {
        if (ctx.remote && error instanceof MarreqAuthenticationError) {
          const challenge = error.challenge ?? `Bearer resource_metadata="${new URL(ctx.mcpPublicUrl!).origin}/.well-known/oauth-protected-resource${new URL(ctx.mcpPublicUrl!).pathname}", error="invalid_token", error_description="The access token is invalid or expired"`;
          return {
            isError: true,
            content: [{ type: "text", text: "Marreq authorization is required" }],
            _meta: { "mcp/www_authenticate": challenge },
          };
        }
        throw error;
      }
    });
  }) as typeof server.registerTool;

  server.registerTool(
    "list_projects",
    {
      description: "List only projects accessible to the authenticated Marreq user.",
      inputSchema: z.object({ ...paginationFields }),
      annotations: { readOnlyHint: true },
    },
    async (args) => {
      const out = await withAudit(client, "list_projects", "{}", false, () => client.listProjects());
      return { content: [jsonContent(paginate(out, args ?? {}))] };
    }
  );

  server.registerTool(
    "get_requirement",
    {
      description: "Get a requirement by id (project-scoped, with trace summary)",
      inputSchema: z.object({ ...projectField, requirement_id: z.string() }),
    },
    async ({ project_id, requirement_id }) => {
      const id = parseInt(requirement_id, 10);
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "get_requirement",
        JSON.stringify({ requirement_id }),
        false,
        () => toolClient.getRequirement(id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "list_requirements",
    {
      description:
        "List requirements in the project with optional filters (approval_state, has_tests, status_id, category_id, free-text q, a saved view_id from list_saved_views) and sorting (sort_column, sort_dir). Pass limit (and cursor from next_cursor) to page; without them the whole list is returned.",
      inputSchema: z.object({
        ...projectField,
        filter: z
          .object({
            approval_state: z.enum(["draft", "reviewed", "approved"]).optional(),
            has_tests: z.boolean().optional(),
            status_id: z.number().int().positive().optional(),
            category_id: z.number().int().positive().optional(),
            q: z.string().optional().describe("Text to find in code, title or statement"),
            view_id: z.number().int().positive().optional().describe("Saved view id (list_saved_views)"),
          })
          .optional(),
        sort_column: z.string().optional(),
        sort_dir: z.enum(["asc", "desc"]).optional(),
        ...paginationFields,
      }),
    },
    async (args) => {
      const f = args?.filter;
      const toolClient = forProject(args?.project_id);
      const out = await withAudit(
        toolClient,
        "list_requirements",
        JSON.stringify(args ?? {}),
        false,
        () =>
          toolClient.listRequirements(f?.approval_state, f?.has_tests, {
            status_id: f?.status_id,
            category_id: f?.category_id,
            q: f?.q,
            view_id: f?.view_id,
            sort_column: args?.sort_column,
            sort_dir: args?.sort_dir,
          })
      );
      return { content: [jsonContent(paginate(out, args ?? {}))] };
    }
  );

  server.registerTool(
    "get_versions",
    {
      description: "Get version history for a requirement",
      inputSchema: z.object({ ...projectField, requirement_id: z.string() }),
    },
    async ({ project_id, requirement_id }) => {
      const id = parseInt(requirement_id, 10);
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "get_versions",
        JSON.stringify({ requirement_id }),
        false,
        () => toolClient.getVersions(id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "semantic_search_requirements",
    {
      description: "Semantic requirement search when embeddings are enabled; returns an explicit disabled response otherwise.",
      inputSchema: z.object({ ...projectField, query: z.string().min(1), limit: z.number().int().min(1).max(50).optional() }),
      annotations: { readOnlyHint: true },
    },
    async ({ project_id, query, limit }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(toolClient, "semantic_search_requirements", JSON.stringify({ query_length: query.length, limit }), false, () => toolClient.semanticSearchRequirements(query, limit));
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "compare_versions",
    {
      description: "Structured diff between two requirement versions",
      inputSchema: z.object({
        ...projectField,
        requirement_id: z.string(),
        v1: z.number(),
        v2: z.number(),
      }),
    },
    async ({ project_id, requirement_id, v1, v2 }) => {
      const id = parseInt(requirement_id, 10);
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "compare_versions",
        JSON.stringify({ requirement_id, v1, v2 }),
        false,
        () => toolClient.compareVersions(id, v1, v2)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "trace_up",
    {
      description: "Get parent requirement(s) for a requirement",
      inputSchema: z.object({ ...projectField, requirement_id: z.string() }),
    },
    async ({ project_id, requirement_id }) => {
      const id = parseInt(requirement_id, 10);
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "trace_up",
        JSON.stringify({ requirement_id }),
        false,
        () => toolClient.traceUp(id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "trace_down",
    {
      description: "Get child requirements and linked tests",
      inputSchema: z.object({ ...projectField, requirement_id: z.string() }),
    },
    async ({ project_id, requirement_id }) => {
      const id = parseInt(requirement_id, 10);
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "trace_down",
        JSON.stringify({ requirement_id }),
        false,
        () => toolClient.traceDown(id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "coverage_report",
    {
      description:
        "Requirements without tests, tests without requirements, suspect links (scope: project)",
      inputSchema: z.object({ ...projectField, scope: z.literal("project").optional() }),
    },
    async ({ project_id }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "coverage_report",
        '{"scope":"project"}',
        false,
        () => toolClient.coverageReport()
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "dependency_matrix",
    {
      description:
        "Dependency structure matrix (scope: project): requirement × requirement links where a cell in row i, column j means requirement i depends on requirement j; dependency loops with a cycle path; and upstream_changed cells (target edited after the source was approved). link_types defaults to all but RELATES_TO; order is hierarchy (category blocks) or partition (dependencies first); scope with category_id or root_id (subtree).",
      inputSchema: z.object({
        ...projectField,
        link_types: z
          .array(z.enum(["DERIVES_FROM", "REFINES", "SATISFIES", "DEPENDS_ON", "RELATES_TO"]))
          .optional(),
        order: z.enum(["hierarchy", "partition"]).optional(),
        category_id: z.number().int().positive().optional(),
        root_id: z.number().int().positive().optional(),
      }),
    },
    async ({ project_id, link_types, order, category_id, root_id }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "dependency_matrix",
        JSON.stringify({ link_types, order, category_id, root_id }),
        false,
        () =>
          toolClient.dependencyMatrix({
            linkTypes: link_types,
            order,
            categoryId: category_id,
            rootId: root_id,
          })
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "get_baseline",
    {
      description: "Get baseline metadata, requirements snapshot, and traceability",
      inputSchema: z.object({ ...projectField, baseline_id: z.number() }),
    },
    async ({ project_id, baseline_id }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "get_baseline",
        JSON.stringify({ baseline_id }),
        false,
        () => toolClient.getBaseline(baseline_id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "diff_baselines",
    {
      description: "Compare two baselines (requirements and traceability diff)",
      inputSchema: z.object({
        ...projectField,
        baseline_a: z.number(),
        baseline_b: z.number(),
      }),
    },
    async ({ project_id, baseline_a, baseline_b }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "diff_baselines",
        JSON.stringify({ baseline_a, baseline_b }),
        false,
        () => toolClient.diffBaselines(baseline_a, baseline_b)
      );
      return { content: [jsonContent(out)] };
    }
  );

  // Use cases (issue #402): read tools in every mode.
  server.registerTool(
    "list_use_cases",
    {
      description:
        "List the project's use cases: code, title, primary actor, step and branch counts, approval state of the current version, whether a draft is being edited, and link and suspect-link counts.",
      inputSchema: z.object({
        ...projectField,
        q: z.string().optional().describe("Filter on code, title or actor"),
        approval_state: z.enum(["draft", "reviewed", "approved", "unpublished"]).optional(),
        has_suspect: z.boolean().optional().describe("Only use cases with suspect links"),
        ...paginationFields,
      }),
    },
    async ({ project_id, q, approval_state, has_suspect, limit, cursor }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(toolClient, "list_use_cases", JSON.stringify({ q, approval_state, has_suspect }), false, () =>
        toolClient.listUseCases({ q, approval_state, has_suspect })
      );
      return { content: [jsonContent(paginate(out, { limit, cursor }))] };
    }
  );

  server.registerTool(
    "get_use_case",
    {
      description:
        "Get a use case: its current version (or version_id) as a marreq.use-case.v1 document with computed labels (1, 2, A3, A3.1, E4), and the shared draft (document, labels, revision) when one exists. Element ids such as s_… and b_… are stable; labels are not.",
      inputSchema: z.object({
        ...projectField,
        use_case_id: z.number().int().positive(),
        version_id: z.number().int().positive().optional(),
      }),
    },
    async ({ project_id, use_case_id, version_id }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(toolClient, "get_use_case", JSON.stringify({ use_case_id, version_id }), false, async () => ({
        use_case: await toolClient.getUseCase(use_case_id, version_id),
        draft: await toolClient.getUseCaseDraft(use_case_id),
      }));
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "get_use_case_diff",
    {
      description:
        "Structural diff of a use case: elements added, removed, edited (with a word diff), moved or rebranched. Without versions, the draft against the version it started from; with from_version_id and to_version_id, one version against another.",
      inputSchema: z.object({
        ...projectField,
        use_case_id: z.number().int().positive(),
        from_version_id: z.number().int().positive().optional(),
        to_version_id: z.number().int().positive().optional(),
      }),
    },
    async ({ project_id, use_case_id, from_version_id, to_version_id }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(
        toolClient,
        "get_use_case_diff",
        JSON.stringify({ use_case_id, from_version_id, to_version_id }),
        false,
        () => toolClient.getUseCaseDiff(use_case_id, from_version_id, to_version_id)
      );
      return { content: [jsonContent(out)] };
    }
  );

  server.registerTool(
    "list_use_case_links",
    {
      description:
        "Requirements and verifications linked to a use case or to one of its steps, with suspect flags (a linked requirement changed since the link was made or cleared).",
      inputSchema: z.object({ ...projectField, use_case_id: z.number().int().positive(), ...paginationFields }),
    },
    async ({ project_id, use_case_id, limit, cursor }) => {
      const toolClient = forProject(project_id);
      const out = await withAudit(toolClient, "list_use_case_links", JSON.stringify({ use_case_id }), false, () =>
        toolClient.listUseCaseLinks(use_case_id)
      );
      return { content: [jsonContent(paginate(out, { limit, cursor }))] };
    }
  );

  // read_extended / draft_write: extra read tools (catalog, verifications, audit, matrix read, …)
  if (contextAllowsReadExtended(ctx)) {
    server.registerTool(
      "list_verifications",
      {
        description:
          "List verifications (tests) in the project. Requires MARREQ_MODE=read_extended or draft_write.",
        inputSchema: z.object({ ...projectField, ...paginationFields }),
      },
      async ({ project_id, limit, cursor }) => {
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "list_verifications",
          "{}",
          false,
          () => toolClient.listVerificationsByProject()
        );
        return { content: [jsonContent(paginate(out, { limit, cursor }))] };
      }
    );

    server.registerTool(
      "get_verification",
      {
        description:
          "Get one verification by id. The record must belong to MARREQ_PROJECT_ID. Requires read_extended or draft_write mode.",
        inputSchema: z.object({ ...projectField, verification_id: z.string() }),
      },
      async ({ project_id, verification_id }) => {
        const id = parseInt(verification_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "get_verification",
          JSON.stringify({ verification_id }),
          false,
          async () => {
            const row = (await toolClient.getVerificationById(id)) as {
              project_id?: number;
            };
            const expectedProject = project_id ?? ctx.projectId;
            if (row?.project_id != null && row.project_id !== expectedProject) {
              throw new Error(
                `Verification ${id} is not in project ${expectedProject}`
              );
            }
            return row;
          }
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "list_baselines",
      {
        description:
          "List baselines for the project (metadata only). Use get_baseline for full snapshot.",
        inputSchema: z.object({ ...projectField, ...paginationFields }),
      },
      async ({ project_id, limit, cursor }) => {
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "list_baselines",
          "{}",
          false,
          () => toolClient.listBaselinesByProject()
        );
        return { content: [jsonContent(paginate(out, { limit, cursor }))] };
      }
    );

    server.registerTool(
      "get_requirement_activity",
      {
        description:
          "Audit log entries for a requirement (create/update history with field summaries).",
        inputSchema: z.object({ ...projectField, requirement_id: z.string() }),
      },
      async ({ project_id, requirement_id }) => {
        const id = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "get_requirement_activity",
          JSON.stringify({ requirement_id }),
          false,
          () => toolClient.getRequirementActivity(id)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "get_verification_activity",
      {
        description: "Audit log entries for a verification (test).",
        inputSchema: z.object({ ...projectField, verification_id: z.string() }),
      },
      async ({ project_id, verification_id }) => {
        const id = parseInt(verification_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "get_verification_activity",
          JSON.stringify({ verification_id }),
          false,
          () => toolClient.getVerificationActivity(id)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "list_requirement_comments",
      {
        description:
          "List comments for a requirement. Optional requirement_version_id filters by version.",
        inputSchema: z.object({
          ...projectField,
          requirement_id: z.string(),
          requirement_version_id: z.number().optional(),
          ...paginationFields,
        }),
      },
      async ({ project_id, requirement_id, requirement_version_id, limit, cursor }) => {
        const id = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "list_requirement_comments",
          JSON.stringify({ requirement_id, requirement_version_id }),
          false,
          () =>
            toolClient.listRequirementComments(id, requirement_version_id ?? null)
        );
        return { content: [jsonContent(paginate(out, { limit, cursor }))] };
      }
    );

    server.registerTool(
      "get_verification_matrix",
      {
        description:
          "Requirement ids linked to a verification in the traceability matrix (read).",
        inputSchema: z.object({ ...projectField, verification_id: z.string() }),
      },
      async ({ project_id, verification_id }) => {
        const id = parseInt(verification_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "get_verification_matrix",
          JSON.stringify({ verification_id }),
          false,
          () => toolClient.getVerificationMatrix(id)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "list_project_catalog",
      {
        description:
          "Project-scoped catalog: categories, applicability, requirement/verification statuses, verification methods, custom field definitions.",
        inputSchema: z.object({ ...projectField }),
      },
      async ({ project_id }) => {
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "list_project_catalog",
          "{}",
          false,
          () => toolClient.listProjectCatalog()
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "diff_baseline_vs_current",
      {
        description:
          "Structured diff between a requirement as captured in a baseline and its current version.",
        inputSchema: z.object({
          ...projectField,
          baseline_id: z.number(),
          requirement_id: z.string(),
        }),
      },
      async ({ project_id, baseline_id, requirement_id }) => {
        const rid = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "diff_baseline_vs_current",
          JSON.stringify({ baseline_id, requirement_id }),
          false,
          () => toolClient.diffBaselineVsCurrent(baseline_id, rid)
        );
        return { content: [jsonContent(out)] };
      }
    );
  }

  // Phase 2: draft_write tools (only when MARREQ_MODE=draft_write)
  if (ctx.mode === "draft_write") {
    const catalogId = z.number().int().positive().max(2_147_483_647);
    const catalogProject = { project_id: ctx.remote ? catalogId : catalogId.optional() };
    const catalogText = (minBytes: number, maxBytes: number) =>
      z.string().trim().min(1).max(maxBytes).refine((value) => {
        const bytes = Buffer.byteLength(value, "utf8");
        return !value.includes("\0") && bytes >= minBytes && bytes <= maxBytes;
      }, `Use ${minBytes}–${maxBytes} UTF-8 bytes without null characters`);
    const catalogFields = {
      title: catalogText(2, 100),
      description: catalogText(1, 500),
      tag: z.string().trim().min(1).max(50).regex(/^[A-Za-z0-9_]+$/),
    };
    const catalogClient = (projectId?: number) => {
      if (!ctx.remote && projectId !== undefined && projectId !== ctx.projectId) {
        throw new Error("project_id must match MARREQ_PROJECT_ID in stdio mode");
      }
      return forProject(projectId);
    };
    for (const kind of ["category", "applicability"] as const) {
      const label = kind === "category" ? "category" : "applicability value";
      const createTool = `create_${kind}` as const;
      const updateTool = `update_${kind}` as const;
      server.registerTool(
        createTool,
        {
          description: `Create a project ${label} and return its numeric id for requirement assignment. Requires draft_write and manage_project_configuration; delegated OAuth requires configuration:write. Reuse the same idempotency_key and fields when retrying.`,
          inputSchema: z.strictObject({
            ...catalogProject,
            ...catalogFields,
            idempotency_key: z.string().min(1).max(200).regex(/^[A-Za-z0-9_.-]+$/),
          }),
          outputSchema: z.object({ status: z.literal("ok"), id: catalogId }),
          annotations: { idempotentHint: true },
        },
        async ({ project_id, idempotency_key, ...entry }) => {
          const toolClient = catalogClient(project_id);
          const out = await withAudit(toolClient, createTool, JSON.stringify({ tag: entry.tag }), true,
            () => kind === "category"
              ? toolClient.createCategory(entry, idempotency_key)
              : toolClient.createApplicability(entry, idempotency_key));
          return { content: [jsonContent(out)], structuredContent: out };
        }
      );
      server.registerTool(
        updateTool,
        {
          description: `Update supplied fields of an existing project ${label}. Returns its updated record and stable id. Requires draft_write and manage_project_configuration; delegated OAuth requires configuration:write.`,
          inputSchema: z.strictObject({
            ...catalogProject,
            id: catalogId,
            title: catalogFields.title.optional(),
            description: catalogFields.description.optional(),
            tag: catalogFields.tag.optional(),
          }).refine(({ title, description, tag }) => title !== undefined || description !== undefined || tag !== undefined,
            "At least one catalog field is required"),
          outputSchema: z.object({
            id: catalogId, project_id: catalogId, title: z.string(), description: z.string(), tag: z.string(),
          }),
        },
        async ({ project_id, id, ...patch }) => {
          const toolClient = catalogClient(project_id);
          const out = await withAudit(toolClient, updateTool, JSON.stringify({ id }), true,
            () => kind === "category"
              ? toolClient.updateCategory(id, patch)
              : toolClient.updateApplicability(id, patch));
          return { content: [jsonContent(out)], structuredContent: out };
        }
      );
    }

    server.registerTool(
      "create_requirement",
      {
        description:
          "Create a new draft requirement. reference_code is the persistent idempotency identity: retry with the same reference, title, and description returns the existing requirement; conflicting content is rejected.",
        inputSchema: z.object({
          ...projectField,
          idempotency_key: operationKey,
          title: z.string(),
          description: z.string().describe(STATEMENT_FORMAT),
          reference_code: z.string(),
          author_id: z.number(),
          reviewer_id: z.number(),
          category_id: z.number(),
          status_id: z.number(),
          applicability_id: z.number(),
          justification: z.string().nullable().optional(),
          verification_method_ids: z.array(z.number()),
          custom_fields: z
            .array(z.object({ field_id: z.number(), value: z.string() }))
            .optional(),
          parent_links: z.array(z.object({
            target_version_id: z.number().int().positive(),
            link_type: z.string().min(1),
            rationale: z.string().nullable().optional(),
          })).optional(),
        }),
      },
      async (args) => {
        const { idempotency_key, ...request } = args;
        const projectId = ctx.remote ? args.project_id : ctx.projectId;
        if (!projectId) throw new Error("project_id is required in remote mode");
        const toolClient = forProject(projectId);
        const payload = {
          ...request,
          project_id: projectId,
        };
        const out = await withAudit(
          toolClient,
          "create_requirement",
          JSON.stringify({ ...args, project_id: projectId }),
          true,
          () => toolClient.createRequirement(payload, idempotency_key ?? randomUUID())
        );
        return { content: [jsonContent(out)] };
      }
    );

    const verificationInput = z.object({
      reference_code: z.string(),
      name: z.string(),
      description: z.string().describe(DESCRIPTION_FORMAT),
      source: z.string(),
      status_id: z.number().int().positive(),
      parent_id: z.number().int().positive().nullable().optional(),
      verification_method_id: z.number().int().positive().nullable().optional(),
      author_id: z.number().int().positive(),
      reviewer_id: z.number().int().positive(),
    });

    server.registerTool(
      "create_verification",
      {
        description: "Create a project-scoped verification without exposing deletion.",
        inputSchema: z.object({ ...projectField, idempotency_key: operationKey, verification: verificationInput }),
      },
      async ({ project_id, idempotency_key, verification }) => {
        const toolClient = forProject(project_id);
        const payload = { ...verification, project_id: toolClient.projectId };
        const out = await withAudit(toolClient, "create_verification", JSON.stringify(payload), true,
          () => toolClient.createVerification(payload, idempotency_key ?? randomUUID()));
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "update_verification",
      {
        description: "Update a project-scoped verification; status changes retain reviewer enforcement.",
        inputSchema: z.object({ ...projectField, verification_id: z.number().int().positive(), verification: verificationInput }),
      },
      async ({ project_id, verification_id, verification }) => {
        const toolClient = forProject(project_id);
        const payload = { ...verification, id: verification_id, project_id: toolClient.projectId };
        const out = await withAudit(toolClient, "update_verification", JSON.stringify({ verification_id }), true,
          () => toolClient.updateVerification(verification_id, payload));
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "patch_requirement",
      {
        description:
          "Update a requirement (creates new version). Requires draft_write mode. Changing status_id requires the token user to be in the project's reviewer list (or admin). With the project's requirement workflow enabled, a text edit lands in the state the current state's edit outcome names; when there are several, pass change_kind (see list_requirement_transitions), and change_reason when the outcome asks for one. A status_id-only patch is a move; prefer transition_requirement for it.",
        inputSchema: z.object({
          ...projectField,
          requirement_id: z.string(),
          patch: z.object({
            expected_version_id: z.number().int().positive().optional()
              .describe("Current version ID from the requirement read. A stale ID is rejected."),
            expected_approval_state: z.enum(["draft", "reviewed", "approved"]).optional()
              .describe("Approval state from the requirement read. A change to this state is rejected."),

            title: z.string().optional(),
            description: z.string().describe(STATEMENT_FORMAT).optional(),
            status_id: z.number().optional(),
            verification_method_ids: z.array(z.number()).optional(),
            author_id: z.number().optional(),
            reviewer_id: z.number().optional(),
            category_id: z.number().optional(),
            applicability_id: z.number().optional(),
            justification: z.string().optional().describe("Why the requirement exists; an empty string clears it."),
            custom_fields: z
              .array(z.object({ field_id: z.number(), value: z.string() }))
              .optional(),
            change_kind: z.string().min(1).optional()
              .describe("Workflow change kind (edit outcome label) when the current state has several edit outcomes; ignored when the workflow is disabled."),
            change_reason: z.string().min(1).optional()
              .describe("Why the change is made, when the workflow transition asks for a reason."),
          }),
        }),
      },
      async ({ project_id, requirement_id, patch }) => {
        const id = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "patch_requirement",
          JSON.stringify({ requirement_id, patch }),
          true,
          () => toolClient.patchRequirement(id, patch)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "set_approval",
      {
        description:
          "Set requirement version approval state (reviewed or approved). Requires draft_write mode; the token user must be a designated project reviewer (or admin). With the project's requirement workflow enabled, this takes the unique move into a state carrying that approval and is refused (422) when there is none or several; then use list_requirement_transitions and transition_requirement.",
        inputSchema: z.object({
          ...projectField,
          requirement_id: z.string(),
          version_id: z.number(),
          state: z.enum(["reviewed", "approved"]),
        }),
      },
      async ({ project_id, requirement_id, version_id, state }) => {
        const reqId = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "set_approval",
          JSON.stringify({ requirement_id, version_id, state }),
          true,
          () => toolClient.setApproval(reqId, version_id, state)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "create_baseline",
      {
        description:
          "Create a new baseline snapshot for the project. Requires draft_write mode.",
        inputSchema: z.object({
          ...projectField,
          idempotency_key: operationKey,
          name: z.string(),
          description: z.string().nullable().optional(),
        }),
      },
      async (args) => {
        const toolClient = forProject(args.project_id);
        const payload = {
          name: args.name,
          description: args.description ?? null,
        };
        const out = await withAudit(
          toolClient,
          "create_baseline",
          JSON.stringify(args),
          true,
          () => toolClient.createBaseline(payload, args.idempotency_key ?? randomUUID())
        );
        return { content: [jsonContent(out)] };
      }
    );

    // Use cases (issue #402). Approval is deliberately not exposed to agents.
    server.registerTool(
      "create_use_case",
      {
        description:
          "Create a use case. It starts as a draft (no version); write the scenario with edit_use_case_draft, then publish_use_case_draft. Without reference_code the next UC-NNN is used. Requires draft_write mode.",
        inputSchema: z.object({
          ...projectField,
          idempotency_key: operationKey,
          title: z.string().min(3).max(255),
          primary_actor: z.string().optional(),
          reference_code: z.string().optional(),
          document: z
            .record(z.string(), z.unknown())
            .optional()
            .describe("A whole marreq.use-case.v1 document to start from"),
        }),
      },
      async (args) => {
        const toolClient = forProject(args.project_id);
        const out = await withAudit(toolClient, "create_use_case", JSON.stringify({ title: args.title, reference_code: args.reference_code }), true, () =>
          toolClient.createUseCase(
            {
              title: args.title,
              primary_actor: args.primary_actor,
              reference_code: args.reference_code,
              document: args.document,
            },
            args.idempotency_key ?? randomUUID()
          )
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "edit_use_case_draft",
      {
        description: [
          "Edit the shared draft of a use case, with operations (applied in order, all or nothing) or a whole document.",
          "base_revision is the draft revision you read (get_use_case → draft.revision), or null when there is no draft yet (the draft then starts from the current version).",
          "A stale revision fails with 409: read the use case again and retry. Operations (ids such as s_xxxx are stable; give your own ids so you can refer to new elements):",
          "set_header {title?, primary_actor?, secondary_actors?, summary?};",
          "add_element {list: 'preconditions'|'main'|'postconditions'|{branch: id}, after?: id|null (null = first, omitted = last), element: {id?, text}};",
          "update_text {id, text}; move_element {id, list?, after?};",
          "remove_element {id, dependents?: 'cascade'|{rebranch_to: stepId}} (required when branches start from or rejoin at the step);",
          "add_branch {branch: {id?, kind: 'alternative'|'exception', title, from_step, end: {type:'rejoin', step}|{type:'end', outcome:'success'|'failure'}, steps?}};",
          "update_branch {id, title?, kind?, from_step?, end?}; remove_branch {id}.",
          "Requires draft_write mode.",
        ].join(" "),
        inputSchema: z.object({
          ...projectField,
          use_case_id: z.number().int().positive(),
          base_revision: z.number().int().positive().nullable(),
          operations: z.array(z.object({ op: z.string() }).passthrough()).optional(),
          document: z.record(z.string(), z.unknown()).optional(),
        }),
      },
      async ({ project_id, use_case_id, base_revision, operations, document }) => {
        if ((operations == null) === (document == null)) {
          throw new Error("give either operations or document");
        }
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "edit_use_case_draft",
          JSON.stringify({ use_case_id, base_revision, operations: operations?.length, document: document != null }),
          true,
          () =>
            operations != null
              ? toolClient.applyUseCaseOperations(use_case_id, base_revision, operations)
              : toolClient.putUseCaseDraft(use_case_id, base_revision, document)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "publish_use_case_draft",
      {
        description:
          "Publish the draft at base_revision as the next immutable version, in the Draft approval state for reviewers. The main scenario needs at least one step. Links to steps the new version no longer has are removed and reported. Requires draft_write mode.",
        inputSchema: z.object({
          ...projectField,
          idempotency_key: operationKey,
          use_case_id: z.number().int().positive(),
          base_revision: z.number().int().positive(),
          change_note: z.string().optional(),
        }),
      },
      async (args) => {
        const toolClient = forProject(args.project_id);
        const out = await withAudit(
          toolClient,
          "publish_use_case_draft",
          JSON.stringify({ use_case_id: args.use_case_id, base_revision: args.base_revision }),
          true,
          () =>
            toolClient.publishUseCaseDraft(
              args.use_case_id,
              args.base_revision,
              args.change_note ?? null,
              args.idempotency_key ?? randomUUID()
            )
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "link_use_case_element",
      {
        description:
          "Link a use case, or one of its elements (element_id, a step or condition id), to one requirement or one verification of the project. Linking a verification does not mark the requirements verified. Requires draft_write mode.",
        inputSchema: z.object({
          ...projectField,
          use_case_id: z.number().int().positive(),
          element_id: z.string().optional(),
          requirement_id: z.number().int().positive().optional(),
          verification_id: z.number().int().positive().optional(),
          rationale: z.string().optional(),
        }),
      },
      async ({ project_id, use_case_id, element_id, requirement_id, verification_id, rationale }) => {
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "link_use_case_element",
          JSON.stringify({ use_case_id, element_id, requirement_id, verification_id }),
          true,
          () =>
            toolClient.linkUseCaseElement(use_case_id, {
              element_id: element_id ?? null,
              requirement_id,
              verification_id,
              rationale: rationale ?? null,
            })
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "create_requirement_comment",
      {
        description:
          "Add a comment on a requirement. Optional requirement_version_id ties the comment to a version. Mentioning a project member as @username in the body notifies them.",
        inputSchema: z.object({
          ...projectField,
          idempotency_key: operationKey,
          requirement_id: z.string(),
          body: z.string(),
          requirement_version_id: z.number().optional(),
        }),
      },
      async ({ project_id, idempotency_key, requirement_id, body, requirement_version_id }) => {
        const id = parseInt(requirement_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "create_requirement_comment",
          JSON.stringify({
            requirement_id,
            body_len: body.length,
            requirement_version_id,
          }),
          true,
          () =>
            toolClient.createRequirementComment(
              id,
              body,
              requirement_version_id ?? null,
              idempotency_key ?? randomUUID()
            )
        );
        return { content: [jsonContent(out)] };
      }
    );
  }

  if (ctx.traceWrite) {
    server.registerTool(
      "put_verification_matrix",
      {
        description:
          "Replace traceability links for a verification with the given requirement ids (full replace). Requires MARREQ_TRACE_WRITE=true and EditRequirements on the API.",
        inputSchema: z.object({
          ...projectField,
          verification_id: z.string(),
          requirement_ids: z.array(z.number()),
        }),
      },
      async ({ project_id, verification_id, requirement_ids }) => {
        const vid = parseInt(verification_id, 10);
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "put_verification_matrix",
          JSON.stringify({ verification_id, requirement_ids }),
          true,
          () => toolClient.putVerificationMatrix(vid, requirement_ids)
        );
        return { content: [jsonContent(out)] };
      }
    );

    server.registerTool(
      "clear_suspect",
      {
        description:
          "Clear the suspect flag on a requirement↔verification matrix link. Requires MARREQ_TRACE_WRITE=true.",
        inputSchema: z.object({
          ...projectField,
          req_id: z.number(),
          verification_id: z.number(),
        }),
      },
      async ({ project_id, req_id, verification_id }) => {
        const toolClient = forProject(project_id);
        const out = await withAudit(
          toolClient,
          "clear_suspect",
          JSON.stringify({ req_id, verification_id }),
          true,
          () => toolClient.clearSuspectLink(req_id, verification_id)
        );
        return { content: [jsonContent(out)] };
      }
    );
  }

  registerGapTools({
    server: server as unknown as { registerTool: (...args: unknown[]) => unknown },
    ctx,
    client,
    forProject,
    projectField,
    operationKey,
    withAudit,
    jsonContent,
  });
  registerWorkflowTools({
    server: server as unknown as { registerTool: (...args: unknown[]) => unknown },
    ctx,
    client,
    forProject,
    projectField,
    operationKey,
    withAudit,
    jsonContent,
  });
  registerResources(server, { ctx, client, withAudit });
  registerPrompts(server);

  return server;
}

async function main() {
  const transportConfig = loadTransportConfig();
  if (transportConfig.kind === "http") {
    const listener = await startRemoteServer(transportConfig, createMarreqServer);
    const shutdown = () => listener.close();
    process.once("SIGTERM", shutdown);
    process.once("SIGINT", shutdown);
    return;
  }

  const server = createMarreqServer(loadContext());
  await server.connect(new StdioServerTransport());
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(err instanceof Error ? err.message : "MCP server failed");
    process.exitCode = 1;
  });
}
