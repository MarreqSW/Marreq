import type { BuildInfo } from '@/api/types';
import { isBuildCompatible, type FrontendBuild } from '@/utils/semverRange';

export const UNAVAILABLE = 'Unavailable';

/** "2026-12-02T23:05:36Z" → "2026-12-02 23:05 UTC"; `null` when missing or not a date. */
export function formatBuildDate(value: string | null | undefined): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return `${date.toISOString().slice(0, 16).replace('T', ' ')} UTC`;
}

/** A recorded commit SHA, or `null` when the build did not record one. */
export function knownSha(sha: string | null | undefined): string | null {
  return sha && sha !== 'unknown' ? sha : null;
}

export function deploymentLabel(mode: BuildInfo['deployment_mode'] | undefined): string | null {
  if (mode === 'cloud') return 'Cloud';
  if (mode === 'server') return 'Self-hosted';
  return null;
}

/**
 * Text for "Copy diagnostic information". Every field is listed here on
 * purpose: people paste this into public issues, so never spread the API
 * response or add URLs, users, projects or configuration.
 */
export function buildDiagnostics(ui: FrontendBuild, build: BuildInfo | null): string {
  const fields: [string, string | null | undefined][] = [
    ['Web UI version', ui.version],
    ['Web UI commit', knownSha(ui.gitSha)],
    ['Web UI build date', formatBuildDate(ui.buildDate)],
    ['API version', build?.backend_version],
    ['API commit', knownSha(build?.backend_git_sha)],
    ['API build date', formatBuildDate(build?.build_date)],
    ['Deployment', deploymentLabel(build?.deployment_mode)],
    ['UI/API compatible', build ? (isBuildCompatible(ui, build) ? 'Yes' : 'No') : null],
  ];
  return [
    'Marreq diagnostic information',
    ...fields.map(([label, value]) => `${label}: ${value || UNAVAILABLE}`),
  ].join('\n');
}
