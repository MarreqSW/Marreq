// Real HTTP producer/consumer smoke test. Run only through test-api-contracts.sh:
// it provides an isolated fixture DB and loopback-only Rocket process.
import assert from 'node:assert/strict';
import { appendFileSync } from 'node:fs';
import { smokeCatalog } from '../mcp-server/scripts/smoke-catalog.mjs';
import { MarreqClient } from '../mcp-server/dist/client.js';
import { fetchJson } from '../frontend/src/api/transport.ts';
import { getCsrfToken, loginJson, getMe, logoutJson, getConnectedIdentities,
  getConnectedApplications, updateMyProfile, changePassword } from '../frontend/src/api/auth.ts';
import { createRequirementComment, listRequirementComments } from '../frontend/src/api/requirements.ts';
import { deleteComment, updateComment } from '../frontend/src/api/discussions.ts';
import { requestPasswordReset } from '../frontend/src/api/publicAuth.ts';

const base = process.env.MARREQ_CONTRACT_BACKEND_URL;
assert.match(base ?? '', /^http:\/\/127\.0\.0\.1:\d+$/);
assert.ok(process.env.MARREQ_CONTRACT_TRANSCRIPT);
const mode = process.env.MARREQ_CONTRACT_VARIANT ?? 'server';
const cookies = new Map();
const networkFetch = globalThis.fetch;
globalThis.fetch = async (input, init = {}) => {
  const url = new URL(input, base);
  assert.equal(url.origin, base, 'contract smoke must stay on the isolated backend');
  const headers = new Headers(init.headers);
  headers.set('Origin', base);
  if (cookies.size) headers.set('Cookie', [...cookies].map(([k,v]) => `${k}=${v}`).join('; '));
  const response = await networkFetch(url, {...init, headers});
  for (const value of response.headers.getSetCookie()) {
    const cookie = value.split(';')[0]; const equal = cookie.indexOf('=');
    cookies.set(cookie.slice(0,equal), cookie.slice(equal+1));
  }
  const text = await response.clone().text();
  let body = null;
  try { body = JSON.parse(text); } catch { /* Empty guard and 204 bodies are valid. */ }
  // Authorization headers/cookies are never retained in the transcript.
  appendFileSync(process.env.MARREQ_CONTRACT_TRANSCRIPT, JSON.stringify({
    variant: mode, method: init.method ?? 'GET', path: url.pathname + url.search,
    status: response.status,
    request: url.pathname === '/api/auth/login' ? {username:'[test-user]',password:'[redacted]'} : typeof init.body === 'string' ? JSON.parse(init.body) : null,
    response: body,
  }) + '\n');
  return response;
};

// Execute the actual frontend transport against the running Rocket binary.
const build = await fetchJson('/api/meta/build');
assert.equal(build.deployment_mode, mode);
const capabilities = await fetchJson('/api/meta/deployment');
assert.equal(capabilities.allows_self_registration, mode === 'cloud');
assert.equal(capabilities.allows_database_backup, mode === 'server');
assert.equal(capabilities.allows_self_administered_user_creation, mode === 'server');
const discovery = await fetchJson('/.well-known/oauth-authorization-server');
assert.ok(discovery.scopes_supported.includes('use_cases:write'));
assert.deepEqual(discovery.token_endpoint_auth_methods_supported, ['none']);
const csrf = await getCsrfToken();
await loginJson('manager', 'Contract-only-fixture-58!z', csrf);
assert.equal((await getMe()).username, 'manager');
assert.equal(typeof (await getConnectedIdentities()).password_configured, 'boolean');
assert.ok(Array.isArray(await getConnectedApplications()));
const user = await getMe();
const sessionCsrf = await getCsrfToken();
assert.equal((await updateMyProfile({name:user.name, email:user.email}, sessionCsrf)).id, user.id);
await assert.rejects(() => changePassword({current_password:'wrong',new_password:'new',confirm_password:'different'}, sessionCsrf), (error) => error.status === 400);
// The real session is a project manager, not an instance administrator.
await assert.rejects(() => fetchJson('/api/cache/stats'), (error) => error.status === 403);
const discussion = { projectId: 1, parentId: 1, resource: 'requirements' };
const comment = await createRequirementComment(1, { body: 'Network discussion fixture' }, sessionCsrf);
await assert.rejects(
  () => updateComment(discussion, comment.id, comment.revision, 'Rejected without CSRF', ''),
  (error) => error.status === 403,
);
const revisedComment = await updateComment(discussion, comment.id, comment.revision, 'Network discussion revised', sessionCsrf);
assert.equal(revisedComment.revision, comment.revision + 1);
assert.ok(revisedComment.updated_at);
const history = await fetchJson(`/api/projects/1/requirements/1/comments/${comment.id}/history`);
assert.deepEqual(history.map((revision) => revision.body), [comment.body, revisedComment.body]);
await deleteComment(discussion, comment.id, revisedComment.revision, sessionCsrf);
assert.ok(!(await listRequirementComments(1)).some((item) => item.id === comment.id));
await logoutJson(await getCsrfToken());
await assert.rejects(() => getMe(), (error) => error.status === 401);
if (mode === 'cloud') await requestPasswordReset({email:'absent-contract-user@example.test'});

// These delegated fixture credentials exist only in the ephemeral DB.
const context = { baseUrl: base, apiToken: 'uc-write', projectId: 1, mode: 'draft_write', traceWrite: false };
const writer = new MarreqClient(context);
const reader = new MarreqClient({ ...context, apiToken: 'uc-read' });
assert.equal((await reader.getPrincipal()).authentication_type, 'delegated_oauth');
assert.ok(Array.isArray(await reader.listUseCases()));
const created = await writer.createUseCase({ title: 'Network contract use case', primary_actor: 'Tester' }, `network-contract-create-key-${mode}`);
assert.equal(typeof created.id, 'number');
const document = { schema: 'marreq.use-case.v1', title: 'Network contract use case', main: [{ id: 's_net01', text: 'Exercise the real client against Rocket' }] };
const saved = await writer.putUseCaseDraft(created.id, created.draft.revision, document);
assert.equal(saved.document.main[0].id, 's_net01');
const detail = await reader.getUseCase(created.id);
assert.equal(detail.id, created.id);
await assert.rejects(() => reader.createUseCase({ title: 'Denied write' }, `network-contract-denied-key-${mode}`), (error) => error.status === 403 && error.challenge?.includes('use_cases:write'));
await assert.rejects(() => reader.withProject(2).listUseCases(), (error) => error.status === 403 || /403/.test(error.message));
const useCaseCommentKey = `network-discussion-create-${mode}`;
const useCaseCommentBody = { body: 'Network MCP discussion fixture', element_id: 's_net01' };
const useCaseComment = await writer.createUseCaseComment(created.id, useCaseCommentBody, useCaseCommentKey);
assert.ok((await reader.listUseCaseComments(created.id)).some((item) => item.id === useCaseComment.id));
const deleted = await fetch(`/api/projects/1/use-cases/${created.id}/comments/${useCaseComment.id}?expected_revision=${useCaseComment.revision}`, {
  method: 'DELETE', headers: { Authorization: 'Bearer uc-write' },
});
assert.equal(deleted.status, 204);
assert.ok(!(await reader.listUseCaseComments(created.id)).some((item) => item.id === useCaseComment.id));
await assert.rejects(
  () => writer.createUseCaseComment(created.id, useCaseCommentBody, useCaseCommentKey),
  (error) => /^Marreq API 404:/.test(error.message),
);
console.log('Real frontend transport and MCP HTTP read/write/scope/project-boundary checks passed.');

const protectedResource = await fetchJson('/.well-known/oauth-protected-resource/mcp');
assert.ok(discovery.scopes_supported.includes('configuration:write'));
assert.ok(protectedResource.scopes_supported.includes('configuration:write'));
await smokeCatalog(base, mode);
console.log('Real MCP catalog discovery, assignment, update, replay and OAuth checks passed.');
