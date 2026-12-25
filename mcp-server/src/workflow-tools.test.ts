/**
 * Requirement workflow tools: client routes and bodies, mode gating, hints,
 * delegated scopes, audit summaries and surfacing of backend refusals.
 */

import { afterEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { MarreqClient } from "./client.js";
import { createMarreqServer } from "./index.js";
import type { SessionContext } from "./context.js";

const ctx: SessionContext = {
  baseUrl: "http://localhost:8000",
  apiToken: "test-token",
  projectId: 1,
  mode: "draft_write",
  traceWrite: false,
};
const API = "http://localhost:8000/api/projects/1";

const workflow = {
  enabled: true,
  states: [
    { key: "3", status_id: 3, title: "Draft", tag: "DRAFT", approval_level: "draft", is_initial: true },
    { key: "new:Approved", title: "Approved", tag: "APPROVED", approval_level: "approved", is_final: true },
  ],
  transitions: [
    { from_key: "3", to_key: "new:Approved", kind: "move", reviewers_only: true },
    { from_key: "3", to_key: "3", kind: "edit", label: "Editorial" },
  ],
};
const document = { ...workflow, project_id: 1, issues: [], updated_at: null, updated_by: null };

const READS = [
  "get_requirement_workflow",
  "get_requirement_workflow_template",
  "validate_requirement_workflow",
  "list_requirement_transitions",
];
const WRITES = ["update_requirement_workflow", "transition_requirement"];

const json = (body: unknown, status = 200, headers?: HeadersInit) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", ...headers } });

function respond(body: unknown, status = 200) {
  return vi.spyOn(globalThis, "fetch").mockImplementation(async () => json(body, status));
}

/** Answers the audit route with ok and every other route with the given response. */
function backend(body: unknown, status = 200) {
  return vi.spyOn(globalThis, "fetch").mockImplementation(async (url) =>
    String(url).endsWith("/api/mcp/audit") ? json({ status: "ok" }) : json(body, status)
  );
}

function calls(spy: ReturnType<typeof respond>) {
  return spy.mock.calls.map(([url, init]) => ({
    url: String(url),
    method: (init as RequestInit | undefined)?.method ?? "GET",
    body: (init as RequestInit | undefined)?.body ? JSON.parse(String((init as RequestInit).body)) : undefined,
  }));
}

async function connect(options: Partial<SessionContext> = {}) {
  const server = createMarreqServer({ ...ctx, ...options });
  const [clientTransport, serverTransport] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: "workflow-test", version: "1.0.0" });
  await Promise.all([server.connect(serverTransport), client.connect(clientTransport)]);
  return client;
}

const text = (result: Awaited<ReturnType<Client["callTool"]>>) =>
  (result.content as Array<{ text: string }>).map((c) => c.text).join("\n");

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
});

describe("workflow client methods", () => {
  it("calls the project-scoped workflow and transition routes", async () => {
    const spy = respond({});
    const client = new MarreqClient(ctx);
    await client.getRequirementWorkflow();
    await client.getRequirementWorkflowTemplate();
    await client.validateRequirementWorkflow(workflow as never);
    await client.updateRequirementWorkflow(workflow as never);
    await client.listRequirementTransitions(42);
    await client.transitionRequirement(42, { to_status_id: 5, reason: "Ready", expected_version_id: 77 });
    await client.patchRequirement(42, { title: "T", change_kind: "Editorial", change_reason: "Typo" });
    expect(calls(spy)).toEqual([
      { url: `${API}/requirement-workflow`, method: "GET", body: undefined },
      { url: `${API}/requirement-workflow/template`, method: "GET", body: undefined },
      { url: `${API}/requirement-workflow/validate`, method: "POST", body: workflow },
      { url: `${API}/requirement-workflow`, method: "PUT", body: workflow },
      { url: `${API}/requirements/42/transitions`, method: "GET", body: undefined },
      { url: `${API}/requirements/42/transition`, method: "POST", body: { to_status_id: 5, reason: "Ready", expected_version_id: 77 } },
      { url: `${API}/requirements/42`, method: "PATCH", body: { title: "T", change_kind: "Editorial", change_reason: "Typo" } },
    ]);
  });
});

describe("workflow tool registration", () => {
  it("registers reads from read_extended and writes in draft_write only", async () => {
    const names = async (mode: SessionContext["mode"]) => {
      const client = await connect({ mode });
      const list = (await client.listTools()).tools.map((t) => t.name);
      await client.close();
      return list;
    };
    const readOnly = await names("read_only");
    const extended = await names("read_extended");
    const drafting = await names("draft_write");
    for (const name of [...READS, ...WRITES]) expect(readOnly).not.toContain(name);
    for (const name of READS) {
      expect(extended).toContain(name);
      expect(drafting).toContain(name);
    }
    for (const name of WRITES) {
      expect(extended).not.toContain(name);
      expect(drafting).toContain(name);
    }
  });

  it("marks reads, the full replace and the move with the right hints", async () => {
    const client = await connect();
    const byName = Object.fromEntries((await client.listTools()).tools.map((t) => [t.name, t]));
    await client.close();
    for (const name of READS) expect(byName[name].annotations).toMatchObject({ readOnlyHint: true, destructiveHint: false });
    expect(byName.update_requirement_workflow.annotations).toMatchObject({ readOnlyHint: false, destructiveHint: true, idempotentHint: false });
    expect(byName.transition_requirement.annotations).toMatchObject({ readOnlyHint: false, destructiveHint: false });
    expect(byName.update_requirement_workflow.description).toMatch(/full replace/);
    expect(byName.update_requirement_workflow.description).toMatch(/DELETED/);
    expect(byName.update_requirement_workflow.description).toMatch(/validate_requirement_workflow/);
    const patch = byName.patch_requirement.inputSchema as { properties: { patch: { properties: Record<string, unknown> } } };
    expect(Object.keys(patch.properties.patch.properties)).toEqual(expect.arrayContaining(["change_kind", "change_reason"]));
    expect(byName.set_approval.description).toMatch(/transition_requirement/);
  });

  it("advertises delegated scopes in remote mode", async () => {
    const client = await connect({ remote: true, mcpPublicUrl: "http://localhost:3000/mcp" });
    const { tools } = await client.request(
      { method: "tools/list" },
      z.object({ tools: z.array(z.looseObject({ name: z.string() })) }),
    );
    await client.close();
    const schemes = (name: string) => tools.find((tool) => tool.name === name)?.securitySchemes;
    for (const name of READS) expect(schemes(name), name).toEqual([{ type: "oauth2", scopes: ["requirements:read"] }]);
    expect(schemes("update_requirement_workflow")).toEqual([{ type: "oauth2", scopes: ["configuration:write"] }]);
    expect(schemes("transition_requirement")).toEqual([{ type: "oauth2", scopes: ["requirements:write"] }]);
  });
});

describe("workflow tool calls", () => {
  it("sends only the editable part of a read document and audits a summary", async () => {
    const spy = backend(document);
    const client = await connect();
    const out = await client.callTool({ name: "update_requirement_workflow", arguments: { workflow: document } });
    await client.close();
    expect(out.isError).toBeFalsy();
    const [put, audit] = calls(spy);
    expect(put).toEqual({ url: `${API}/requirement-workflow`, method: "PUT", body: workflow });
    expect(audit.body).toMatchObject({
      tool_name: "update_requirement_workflow",
      is_write: true,
      params_summary: JSON.stringify({ enabled: true, states: 2, transitions: 2 }),
    });
  });

  it("validates without writing", async () => {
    const spy = backend({ can_save: true, can_enable: false, issues: [{ severity: "error", code: "no_initial", message: "No initial state" }] });
    const client = await connect({ mode: "read_extended" });
    const out = await client.callTool({ name: "validate_requirement_workflow", arguments: { workflow } });
    await client.close();
    expect(JSON.parse(text(out))).toMatchObject({ can_enable: false });
    const [validate, audit] = calls(spy);
    expect(validate).toMatchObject({ url: `${API}/requirement-workflow/validate`, method: "POST", body: workflow });
    expect(audit.body).toMatchObject({ tool_name: "validate_requirement_workflow", is_write: false });
  });

  it("refuses a malformed document before calling Marreq", async () => {
    const spy = backend({});
    const client = await connect();
    for (const bad of [
      { states: [], transitions: [] },
      { ...workflow, transitions: [{ from_key: "3", to_key: "4", kind: "jump" }] },
      { ...workflow, states: [{ key: "3", title: "Draft" }] },
    ]) {
      expect((await client.callTool({ name: "update_requirement_workflow", arguments: { workflow: bad } })).isError).toBe(true);
    }
    expect((await client.callTool({ name: "update_requirement_workflow", arguments: { workflow, project_id: 2 } })).isError).toBe(true);
    await client.close();
    expect(spy).not.toHaveBeenCalled();
  });

  it("surfaces the backend's 422 message for a refused workflow", async () => {
    backend({ message: "Status \"In review\" is used by 4 requirements and cannot be deleted" }, 422);
    const client = await connect();
    const out = await client.callTool({ name: "update_requirement_workflow", arguments: { workflow } });
    await client.close();
    expect(out.isError).toBe(true);
    expect(text(out)).toContain("Marreq API 422");
    expect(text(out)).toContain("is used by 4 requirements and cannot be deleted");
  });

  it("moves a requirement and surfaces the rule that refuses a move", async () => {
    let spy = backend({ success: true, requirement: { id: 42, status_id: 5 } });
    let client = await connect();
    const ok = await client.callTool({
      name: "transition_requirement",
      arguments: { requirement_id: 42, to_status_id: 5, reason: "Reviewed in meeting", expected_version_id: 77 },
    });
    expect(ok.isError).toBeFalsy();
    const [move, audit] = calls(spy);
    expect(move).toEqual({
      url: `${API}/requirements/42/transition`,
      method: "POST",
      body: { to_status_id: 5, reason: "Reviewed in meeting", expected_version_id: 77 },
    });
    expect(audit.body).toMatchObject({ tool_name: "transition_requirement", is_write: true });
    expect(audit.body.params_summary).not.toContain("Reviewed in meeting");
    await client.close();

    vi.restoreAllMocks();
    spy = backend({ message: "Moving from Draft to Approved is not in the workflow; allowed: In review" }, 422);
    client = await connect();
    const refused = await client.callTool({ name: "transition_requirement", arguments: { requirement_id: 42, to_status_id: 9 } });
    await client.close();
    expect(refused.isError).toBe(true);
    expect(text(refused)).toContain("allowed: In review");
    expect(calls(spy)[0].body).toEqual({ to_status_id: 9 });
  });

  it("lists a requirement's transitions", async () => {
    const spy = backend({ requirement_id: 42, status_id: 3, workflow_enabled: true, moves: [], edit_outcomes: [] });
    const client = await connect({ mode: "read_extended" });
    const out = await client.callTool({ name: "list_requirement_transitions", arguments: { requirement_id: 42 } });
    await client.close();
    expect(JSON.parse(text(out))).toMatchObject({ workflow_enabled: true });
    expect(calls(spy)[0]).toMatchObject({ url: `${API}/requirements/42/transitions`, method: "GET" });
  });

  it("passes change_kind and change_reason through patch_requirement and surfaces missing-kind refusals", async () => {
    const spy = backend({ message: "This state has several edit outcomes; pass change_kind: Editorial, Technical" }, 422);
    const client = await connect();
    const out = await client.callTool({
      name: "patch_requirement",
      arguments: { requirement_id: "42", patch: { description: "New text", change_kind: "Technical", change_reason: "Spec update" } },
    });
    await client.close();
    expect(out.isError).toBe(true);
    expect(text(out)).toContain("pass change_kind: Editorial, Technical");
    expect(calls(spy)[0]).toMatchObject({
      method: "PATCH",
      body: { description: "New text", change_kind: "Technical", change_reason: "Spec update" },
    });
  });
});
