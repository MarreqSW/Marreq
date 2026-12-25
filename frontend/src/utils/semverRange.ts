import type { BuildInfo } from '@/api/types';

/** Inclusive min/max semver check (major.minor.patch only; no prerelease). */

function parseSemverTuple(version: string): [number, number, number] | null {
  const m = /^(\d+)\.(\d+)\.(\d+)$/.exec(version.trim());
  if (!m) return null;
  return [Number(m[1]), Number(m[2]), Number(m[3])];
}

function compareTuples(a: [number, number, number], b: [number, number, number]): number {
  for (let i = 0; i < 3; i++) {
    if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  }
  return 0;
}

/** True when `version` is within `[min, max]` inclusive (semver major.minor.patch). */
export function isVersionInInclusiveRange(
  version: string,
  min: string,
  max: string,
): boolean {
  const v = parseSemverTuple(version);
  const lo = parseSemverTuple(min);
  const hi = parseSemverTuple(max);
  if (!v || !lo || !hi) return false;
  return compareTuples(v, lo) >= 0 && compareTuples(v, hi) <= 0;
}

export function getFrontendBuildConstants() {
  return {
    /** UTC build time (ISO 8601), or `null` when the build did not record one. */
    buildDate: __FRONTEND_BUILD_DATE__ || null,
    version: __FRONTEND_VERSION__,
    requiresBackendMin: __REQUIRES_BACKEND_MIN__,
    requiresBackendMax: __REQUIRES_BACKEND_MAX__,
    gitSha: __FRONTEND_GIT_SHA__,
  };
}

export type FrontendBuild = ReturnType<typeof getFrontendBuildConstants>;

/** True when the UI and the API each accept the other's version. */
export function isBuildCompatible(ui: FrontendBuild, build: BuildInfo): boolean {
  return (
    isVersionInInclusiveRange(
      ui.version,
      build.frontend_compatibility.min_version,
      build.frontend_compatibility.max_version,
    ) &&
    isVersionInInclusiveRange(build.backend_version, ui.requiresBackendMin, ui.requiresBackendMax)
  );
}

/** First 7 characters of a git SHA, or `null` when unknown/empty. */
export function shortSha(sha: string | null | undefined): string | null {
  if (!sha || sha === 'unknown') return null;
  return sha.slice(0, 7);
}
