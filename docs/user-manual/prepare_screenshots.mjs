#!/usr/bin/env node
/**
 * Prepare the demo data for `capture_screenshots.mjs`: project reviewers, the
 * default requirement workflow, a few workflow moves, a published use case with
 * links, and two baselines. It uses the same MARREQ_URL, MARREQ_USER and
 * MARREQ_PASS variables.
 *
 * It WRITES to the project. Run it once, on a throwaway instance only.
 */

const BASE_URL = (process.env.MARREQ_URL || 'http://localhost:5173').replace(/\/$/, '');
const USER = process.env.MARREQ_USER || 'alice';
const PASS = process.env.MARREQ_PASS || 'ChangeMe123!';
const SLUG = 'space-project';

if (!['localhost', '127.0.0.1', '[::1]'].includes(new URL(BASE_URL).hostname)) {
  throw new Error(`Refusing to write demo data to ${BASE_URL}: use a local throwaway instance.`);
}

const cookies = new Map();
let csrf = '';

async function api(method, route, body) {
  const res = await fetch(`${BASE_URL}/api${route}`, {
    method,
    headers: {
      Cookie: [...cookies].map(([k, v]) => `${k}=${v}`).join('; '),
      'X-CSRF-Token': csrf,
      ...(body ? { 'Content-Type': 'application/json' } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  for (const line of res.headers.getSetCookie()) {
    const [pair] = line.split(';');
    const at = pair.indexOf('=');
    cookies.set(pair.slice(0, at), pair.slice(at + 1));
  }
  const text = await res.text();
  if (!res.ok) throw new Error(`${method} ${route}: ${res.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

const refreshCsrf = async () => {
  csrf = (await api('GET', '/auth/csrf')).csrf_token;
};

const USE_CASE = {
  schema: 'marreq.use-case.v1',
  title: 'Enter safe mode',
  primary_actor: 'Flight operator',
  secondary_actors: ['On-board computer'],
  summary: 'The operator puts the satellite in safe mode after an anomaly.',
  preconditions: [{ id: 'p_link', text: 'The satellite is in contact with a ground station.' }],
  main: [
    { id: 's_cmnd', text: 'The operator sends the safe mode command.' },
    { id: 's_chck', text: 'The on-board computer checks the command.' },
    { id: 's_load', text: 'The on-board computer switches off the payload.' },
    { id: 's_sunp', text: 'The satellite points its solar panels at the sun.' },
    { id: 's_telm', text: 'The operator confirms safe mode in the telemetry.' },
  ],
  branches: [
    {
      id: 'b_rtry',
      kind: 'alternative',
      title: 'The command is rejected',
      from_step: 's_chck',
      steps: [{ id: 's_rjct', text: 'The on-board computer reports why it rejected the command.' }],
      end: { type: 'rejoin', step: 's_cmnd' },
    },
    {
      id: 'b_lost',
      kind: 'exception',
      title: 'Contact is lost',
      from_step: 's_sunp',
      steps: [{ id: 's_wait', text: 'The operator waits for the next ground station pass.' }],
      end: { type: 'end', outcome: 'failure' },
    },
  ],
  postconditions: [{ id: 'q_safe', text: 'The satellite is power-positive and waits for commands.' }],
};

await refreshCsrf();
await api('POST', '/auth/login', { username: USER, password: PASS });
await refreshCsrf();

const project = await api('GET', `/project-from-path/${SLUG}`);
const at = `/projects/${project.id}`;
const users = await api('GET', '/users');
const id = (name) => users.find((u) => u.username === name).id;

await api('PUT', `${at}/members/${id('alice')}`, { role: 1 });
await api('PUT', `${at}/reviewers`, { user_ids: [id('alice'), id('dr_smith')] });

const requirements = (await api('GET', `${at}/requirements`)).sort((a, b) => a.id - b.id);
const verifications = (await api('GET', `${at}/verifications`)).sort((a, b) => a.id - b.id);

const template = await api('GET', `${at}/requirement-workflow/template`);
await api('PUT', `${at}/requirement-workflow`, { ...template, enabled: true });

// Move some requirements on, so that the lists show several states and approvals.
const move = async (requirement, label) => {
  const { transitions, moves } = await api('GET', `${at}/requirements/${requirement.id}/transitions`);
  const found = (moves ?? transitions).find((m) => m.transition.label === label && m.allowed);
  if (found) {
    await api('POST', `${at}/requirements/${requirement.id}/transition`, {
      to_status_id: found.to_state.status_id,
      ...(found.transition.requires_reason ? { reason: 'Demo data' } : {}),
    });
  }
};
for (const [i, requirement] of requirements.slice(0, 48).entries()) {
  if (i % 4 === 1) continue;
  await move(requirement, 'Submit');
  if (i % 4 !== 3) await move(requirement, 'Approve');
}

const useCase = await api('POST', `${at}/use-cases`, { document: USE_CASE });
const ref = `${at}/use-cases/${useCase.id}`;
const { version } = await api('POST', `${ref}/draft/publish`, {
  base_revision: useCase.draft.revision,
  change_note: 'First version',
});
await api('POST', `${ref}/links`, { element_id: 's_sunp', requirement_id: requirements[0].id });
await api('POST', `${ref}/links`, { element_id: 's_telm', verification_id: verifications[0].id });
await api('PUT', `${ref}/versions/${version.id}/approval`, { state: 'reviewed' });

await api('POST', `${at}/baselines`, { name: 'System Requirements Review', description: 'Requirements agreed at SRR' });
await api('POST', `${at}/baselines`, { name: 'Preliminary Design Review', description: 'Requirements agreed at PDR' });
console.log(`Demo data ready in ${BASE_URL}/${SLUG}`);
