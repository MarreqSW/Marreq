import { afterEach, describe, expect, it, vi } from "vitest";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { createMarreqServer } from "./index.js";
import { z } from "zod";
import type { SessionContext } from "./context.js";

const context: SessionContext = {
  baseUrl: "http://localhost:8000",
  apiToken: "fixture-token",
  projectId: 7,
  mode: "draft_write",
  traceWrite: false,
};
const tools = ["create_category", "update_category", "create_applicability", "update_applicability"];
const fields = { title: "Flight control", description: "Primary flight system", tag: "FCC" };
const args = { ...fields, idempotency_key: "catalog-operation-123" };

async function connect(ctx: SessionContext) {
  const server = createMarreqServer(ctx);
  const [frontend, backend] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: "catalog-test", version: "1.0.0" });
  await Promise.all([server.connect(backend), client.connect(frontend)]);
  return client;
}

const json = (body: unknown, status = 200, headers?: HeadersInit) =>
  new Response(JSON.stringify(body), { status, headers });

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
});

describe("catalog MCP tools", () => {
  it.each(["read_only", "read_extended"] as const)("cannot list or invoke catalog mutations in %s", async (mode) => {
    const fetch = vi.spyOn(globalThis, "fetch");
    const client = await connect({ ...context, mode });
    try {
      const names = (await client.listTools()).tools.map((tool) => tool.name);
      for (const name of tools) {
        expect(names).not.toContain(name);
        const result = await client.callTool({ name, arguments: args });
        expect(result.isError).toBe(true);
      }
      expect(fetch).not.toHaveBeenCalled();
    } finally {
      await client.close();
    }
  });

  it("uses the configured stdio project, validates input and audits semantic REST calls", async () => {
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url, init) => {
      if (String(url).endsWith("/api/mcp/audit")) return json({ status: "ok" });
      if (init?.method === "POST") return json({ status: "ok", id: 12 }, 201);
      return json({ ...fields, title: "é", id: 12, project_id: 7 });
    });
    const client = await connect(context);
    try {
      const listed = (await client.listTools()).tools;
      expect(listed.map((tool) => tool.name)).toEqual(expect.arrayContaining([...tools, "list_project_catalog", "patch_requirement"]));
      expect(listed.some((tool) => tool.name === "delete_category" || tool.name === "delete_applicability")).toBe(false);
      for (const [name, invalid] of [
        ["create_category", fields],
        ["create_category", { ...args, tag: "invalid tag" }],
        ["create_category", { ...args, title: "é".repeat(51) }],
        ["create_category", { ...args, project_id: 8 }],
        ["update_category", { id: 1 }],
        ["update_applicability", { id: 0, tag: "NEW" }],
        ["update_applicability", { id: 1, description: null }],
      ] as const) {
        expect((await client.callTool({ name, arguments: invalid })).isError).toBe(true);
      }
      expect(fetch).not.toHaveBeenCalled();
      const create = await client.callTool({ name: "create_category", arguments: args });
      expect(create.content).toEqual([{ type: "text", text: JSON.stringify({ status: "ok", id: 12 }, null, 2) }]);
      expect(create.structuredContent).toEqual({ status: "ok", id: 12 });
      const updated = await client.callTool({ name: "update_applicability", arguments: { id: 12, title: "é" } });
      expect(updated.isError).toBeUndefined();
      expect(fetch).toHaveBeenNthCalledWith(1, "http://localhost:8000/api/projects/7/categories", expect.objectContaining({
        method: "POST",
        headers: expect.objectContaining({ Authorization: "Bearer fixture-token", "Idempotency-Key": args.idempotency_key }),
        body: JSON.stringify(fields),
      }));
      expect(fetch).toHaveBeenNthCalledWith(2, "http://localhost:8000/api/mcp/audit", expect.objectContaining({
        body: expect.stringContaining('"tool_name":"create_category"'),
      }));
      expect(fetch).toHaveBeenNthCalledWith(3, "http://localhost:8000/api/projects/7/applicability/12", expect.objectContaining({
        method: "PATCH", body: '{"title":"é"}',
      }));
    } finally {
      await client.close();
    }
  });

  it("passes requirement version and approval preconditions to the project-scoped REST route", async () => {
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) =>
      String(url).endsWith("/api/mcp/audit")
        ? json({ status: "ok" })
        : json({ message: "The requirement version or approval state changed." }, 409)
    );
    const client = await connect(context);
    try {
      const patch = { title: "Flight control", expected_version_id: 21, expected_approval_state: "draft" };
      const result = await client.callTool({ name: "patch_requirement", arguments: { requirement_id: "12", patch } });
      expect(result.isError).toBe(true);
      expect(JSON.stringify(result.content)).toContain("The requirement version or approval state changed.");
      expect(fetch).toHaveBeenNthCalledWith(1, "http://localhost:8000/api/projects/7/requirements/12", expect.objectContaining({
        method: "PATCH",
        headers: expect.objectContaining({ Authorization: "Bearer fixture-token" }),
        body: JSON.stringify({ expected_version_id: 21, expected_approval_state: "draft", title: "Flight control" }),
      }));
    } finally {
      await client.close();
    }
  });

  it("advertises delegated scopes and surfaces the backend's insufficient-scope challenge", async () => {
    vi.stubEnv("MARREQ_MCP_AUDIT_SECRET", "fixture-audit-secret-long-enough-123");
    const challenge = 'Bearer error="insufficient_scope", scope="configuration:write"';
    const fetch = vi.spyOn(globalThis, "fetch").mockImplementation(async (url) =>
      String(url).endsWith("/api/mcp/internal/audit")
        ? json({ status: "ok" })
        : json({}, 403, { "WWW-Authenticate": challenge })
    );
    const client = await connect({ ...context, remote: true, mcpPublicUrl: "http://localhost:3000/mcp" });
    try {
      const { tools: listed } = await client.request(
        { method: "tools/list" },
        z.object({ tools: z.array(z.looseObject({ name: z.string() })) }),
      );
      for (const name of tools) {
        expect(listed.find((tool) => tool.name === name)).toMatchObject({
          inputSchema: { required: expect.arrayContaining(["project_id", name.startsWith("create") ? "idempotency_key" : "id"]) },
          annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: name.startsWith("create") },
          securitySchemes: [{ type: "oauth2", scopes: ["configuration:write"] }],
        });
      }
      expect((await client.callTool({ name: "create_applicability", arguments: args })).isError).toBe(true);
      expect(fetch).not.toHaveBeenCalled();
      const denied = await client.callTool({ name: "create_applicability", arguments: { ...args, project_id: 9 } });
      expect(denied).toMatchObject({ isError: true, _meta: { "mcp/www_authenticate": challenge } });
      expect(fetch).toHaveBeenNthCalledWith(1, "http://localhost:8000/api/projects/9/applicability", expect.objectContaining({ method: "POST" }));
    } finally {
      await client.close();
    }
  });
});
