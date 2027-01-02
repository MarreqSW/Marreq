import { afterEach, describe, expect, it, vi } from 'vitest';
import { listUsersIfAdmin, listUsersOptional } from '../users';

function respond(status: number, body: unknown) {
  vi.stubGlobal(
    'fetch',
    vi.fn().mockImplementation(async () => new Response(JSON.stringify(body), { status })),
  );
}

afterEach(() => vi.unstubAllGlobals());

describe('listUsersIfAdmin', () => {
  it('is null only when the server refuses', async () => {
    for (const status of [401, 403]) {
      respond(status, { message: 'no' });
      await expect(listUsersIfAdmin()).resolves.toBeNull();
    }
    respond(500, { message: 'server down' });
    await expect(listUsersIfAdmin()).rejects.toThrow('server down');
    // Pages that work without the list still do.
    await expect(listUsersOptional()).resolves.toBeNull();
  });
});
