/**
 * Normalise pathname for SPA routing (trailing slash, index.html).
 * @param {string} pathname
 * @returns {string}
 */
export function normalizeSpaPathname(pathname) {
  if (pathname == null || pathname === '') {
    return '/';
  }
  if (pathname === '/index.html') {
    return '/';
  }
  let p = pathname;
  if (p.length > 1 && p.endsWith('/')) {
    p = p.replace(/\/+$/, '');
    if (p === '') {
      return '/';
    }
  }
  return p;
}

/** First URL segment cannot be a project slug (matches backend `RESERVED_NAMESPACE_SEGMENTS`). */
export const SPA_RESERVED_FIRST_SEGMENTS = new Set([
  'admin',
  'api',
  'cache',
  'change_password',
  'change-password',
  'cleanup_logs',
  'error',
  'export_logs',
  'forgot-password',
  'groups',
  'log_analytics',
  'login',
  'logout',
  'logs',
  'new_project',
  'profile',
  'projects',
  'register',
  'reset-password',
  'static',
  'status',
  'user',
  'verify-email',
]);

const WORKSPACE_TABS = new Set(['requirements', 'verifications', 'matrix']);

/**
 * True for `/{slug}/…` project workspace paths (not reserved top-level routes).
 * @param {string} pathname
 */
export function isProjectWorkspacePath(pathname) {
  const p = normalizeSpaPathname(pathname);
  const parts = p.split('/').filter(Boolean);
  if (parts.length < 1) {
    return false;
  }
  return !SPA_RESERVED_FIRST_SEGMENTS.has(parts[0].toLowerCase());
}

/**
 * Parse project workspace URLs: `/{slug}`, `/{slug}/requirements`, etc.
 * Legacy `/{namespace}/{slug}` and `/{namespace}/{slug}/{tab}` are still accepted.
 * @returns {{ namespace: string, projectSlug: string, routeSlug: string, view: string } | null}
 */
export function parseProjectWorkspaceUrl(pathname) {
  const p = normalizeSpaPathname(pathname);
  const parts = p.split('/').filter(Boolean);
  if (parts.length < 1 || SPA_RESERVED_FIRST_SEGMENTS.has(parts[0].toLowerCase())) {
    return null;
  }

  if (parts.length >= 2 && !WORKSPACE_TABS.has(parts[1])) {
    const namespace = parts[0];
    const projectSlug = parts[1];
    const routeSlug = projectSlug;
    if (parts.length === 2) {
      return { namespace, projectSlug, routeSlug, view: 'home' };
    }
    if (parts.length === 3 && WORKSPACE_TABS.has(parts[2])) {
      return { namespace, projectSlug, routeSlug, view: parts[2] };
    }
    return null;
  }

  const projectSlug = parts[0];
  const routeSlug = projectSlug;
  if (parts.length === 1) {
    return { namespace: '', projectSlug, routeSlug, view: 'home' };
  }
  if (parts.length === 2 && WORKSPACE_TABS.has(parts[1])) {
    return { namespace: '', projectSlug, routeSlug, view: parts[1] };
  }
  return null;
}

/** Match the slug alphabet used by the backend, including historical truncated slugs. */
export function isProjectSlug(slug) {
  return typeof slug === 'string' &&
    /^[a-z0-9][a-z0-9-]{0,254}$/.test(slug) &&
    !SPA_RESERVED_FIRST_SEGMENTS.has(slug);
}

/** Resource and project API IDs are positive PostgreSQL integers. */
export function isResourceId(id) {
  return (typeof id === 'string' || typeof id === 'number') &&
    /^[1-9][0-9]{0,9}$/.test(String(id)) &&
    Number(id) <= 2147483647;
}

export function projectResourcePath(project, resource, id, action = 'show') {
  const slug = typeof project === 'number' ? String(project) : project;
  if (!isProjectSlug(slug) || !isResourceId(id)) return null;
  if (typeof project === 'number' && !isResourceId(project)) return null;
  if (resource !== 'requirements' && resource !== 'verifications') return null;

  const prefix = `/${encodeURIComponent(slug)}/${resource}`;
  const resourceId = Number(id);
  if (action === 'edit') return `${prefix}/${resourceId}/edit`;
  if (action === 'delete') return `${prefix}/delete/${resourceId}`;
  if (action !== 'show') return null;
  return resource === 'requirements'
    ? `${prefix}/show/${resourceId}`
    : `${prefix}/${resourceId}`;
}

/** Preserve a query or fragment only when the path equals a trusted route. */
export function matchingRoute(value, expectedPath) {
  if (typeof value !== 'string' || !expectedPath || /[\u0000-\u0020\u007f\\]/.test(value)) {
    return null;
  }
  return value.split(/[?#]/, 1)[0] === expectedPath ? value : null;
}
