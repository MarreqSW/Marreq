import assert from "node:assert/strict";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

// Load the built entry point as its own module. Bundling it into the smoke
// executable would make its CLI startup guard see the smoke entry point.
const { createMarreqServer } = await import(pathToFileURL(resolve("mcp-server/dist/index.js")).href);

async function connectCatalogClient(baseUrl, token) {
  const server = createMarreqServer({
    baseUrl,
    apiToken: token,
    projectId: 0,
    mode: "draft_write",
    traceWrite: false,
    remote: true,
    mcpPublicUrl: "http://localhost:8080/mcp",
  });
  const [frontend, backend] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: "catalog-smoke", version: "1.0.0" });
  await Promise.all([server.connect(backend), client.connect(frontend)]);
  return client;
}

// The protocol runs in memory. Tool REST calls reach the live, isolated Rocket
// process supplied by the contract smoke harness.
export async function smokeCatalog(baseUrl, mode) {
  const client = await connectCatalogClient(baseUrl, "catalog-write");
  const limited = await connectCatalogClient(baseUrl, "req-write");
  const request = (name, args = {}) => ({ name, arguments: { project_id: 1, ...args } });
  const call = async (name, args) => {
    const result = await client.callTool(request(name, args));
    assert.ok(!result.isError, JSON.stringify(result.content));
    return result.structuredContent ?? JSON.parse(result.content[0].text);
  };

  try {
    const tag = `NETWORK_${mode.toUpperCase()}`;
    const entry = {
      title: "Network catalog entry",
      description: "Exercises project-scoped catalog writes",
      tag,
    };
    const create = { ...entry, idempotency_key: `network-catalog-475-${mode}` };
    const before = await call("list_project_catalog");
    assert.ok(!before.categories.some((row) => row.tag === tag));
    const category = await call("create_category", create);
    assert.deepEqual(await call("create_category", create), category);
    const applicability = await call("create_applicability", create);
    const after = await call("list_project_catalog");
    assert.ok(after.categories.some((row) => row.id === category.id && row.tag === tag));
    assert.ok(after.applicability.some((row) => row.id === applicability.id && row.tag === tag));

    const fields = { category_id: category.id, applicability_id: applicability.id };
    const requirement = await call("create_requirement", {
      ...fields,
      title: "Network catalog workflow",
      description: "Assigns project catalog identifiers",
      reference_code: `CAT-${mode.toUpperCase()}`,
      author_id: 1,
      reviewer_id: 1,
      status_id: 1,
      verification_method_ids: [1],
      idempotency_key: `network-catalog-requirement-475-${mode}`,
    });
    const newTitle = "Updated network catalog entry";
    for (const [tool, id] of [
      ["update_category", category.id],
      ["update_applicability", applicability.id],
    ]) {
      assert.deepEqual(await call(tool, { id, title: newTitle }), {
        ...entry, id, project_id: 1, title: newTitle,
      });
    }
    const requirementId = String(requirement.id);
    await call("patch_requirement", { requirement_id: requirementId, patch: { ...fields, title: "Updated network workflow" } });
    const assigned = await call("get_requirement", { requirement_id: requirementId });
    assert.equal(assigned.category_id, category.id);
    assert.equal(assigned.applicability_id, applicability.id);
    const denied = await limited.callTool(request("create_category", create));
    assert.equal(denied.isError, true);
    assert.match(denied._meta["mcp/www_authenticate"], /scope="configuration:write"/);
  } finally {
    await Promise.all([client.close(), limited.close()]);
  }
}
