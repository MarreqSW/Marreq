import { describe, expect, it } from 'vitest';
import type { BuildInfo } from '@/api/types';
import type { FrontendBuild } from '@/utils/semverRange';
import { buildDiagnostics, deploymentLabel, formatBuildDate, knownSha } from '../diagnostics';

const ui: FrontendBuild = {
  version: '0.2.6',
  gitSha: 'a'.repeat(40),
  buildDate: '2026-12-02T23:05:36Z',
  requiresBackendMin: '0.1.0',
  requiresBackendMax: '0.2.99',
};
const build: BuildInfo = {
  backend_version: '0.2.5',
  backend_git_sha: 'b'.repeat(40),
  build_date: '2026-12-01T08:00:00Z',
  deployment_mode: 'server',
  frontend_compatibility: { min_version: '0.1.0', max_version: '0.2.99' },
};

describe('buildDiagnostics', () => {
  it('lists the approved fields only, even when the API sends more', () => {
    const noisy = {
      ...build,
      database_url: 'postgres://secret',
      host: 'db.internal',
      user: 'alice',
    } as BuildInfo;
    expect(buildDiagnostics(ui, noisy)).toBe(
      [
        'Marreq diagnostic information',
        'Web UI version: 0.2.6',
        `Web UI commit: ${'a'.repeat(40)}`,
        'Web UI build date: 2026-12-02 23:05 UTC',
        'API version: 0.2.5',
        `API commit: ${'b'.repeat(40)}`,
        'API build date: 2026-12-01 08:00 UTC',
        'Deployment: Self-hosted',
        'UI/API compatible: Yes',
      ].join('\n'),
    );
  });

  it('marks everything the API would have provided as unavailable', () => {
    const text = buildDiagnostics({ ...ui, gitSha: 'unknown', buildDate: null }, null);
    expect(text).toContain('Web UI version: 0.2.6');
    for (const label of [
      'Web UI commit',
      'Web UI build date',
      'API version',
      'API commit',
      'API build date',
      'Deployment',
      'UI/API compatible',
    ]) {
      expect(text).toContain(`${label}: Unavailable`);
    }
  });

  it('reports incompatible versions', () => {
    expect(buildDiagnostics(ui, { ...build, backend_version: '9.0.0' })).toContain('UI/API compatible: No');
  });
});

describe('field formatting', () => {
  it('formats build dates in UTC and rejects anything else', () => {
    expect(formatBuildDate('2026-12-02T23:05:36Z')).toBe('2026-12-02 23:05 UTC');
    for (const missing of ['not a date', '', null, undefined]) expect(formatBuildDate(missing)).toBeNull();
  });

  it('treats "unknown" as a missing commit', () => {
    expect(knownSha('unknown')).toBeNull();
    expect(knownSha('abc')).toBe('abc');
  });

  it('names both deployment types', () => {
    expect(deploymentLabel('cloud')).toBe('Cloud');
    expect(deploymentLabel('server')).toBe('Self-hosted');
    expect(deploymentLabel(undefined)).toBeNull();
  });
});
