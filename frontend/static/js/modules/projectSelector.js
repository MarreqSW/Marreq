import { isProjectSlug, isResourceId, SPA_RESERVED_FIRST_SEGMENTS } from '../core/paths.js';

const COOKIE_NAME = 'selected_project_id';
const PROJECT_CHILD_SEGMENTS = new Set([
  'admin',
  'baselines',
  'catalog',
  'dashboard',
  'help',
  'matrix',
  'members',
  'reports',
  'requirements',
  'settings',
  'traceability',
  'use-cases',
  'verifications',
]);

function setCookie(name, value) {
  document.cookie = `${name}=${value}; path=/; max-age=86400`;
}

function getWorkspacePath(pathname) {
  const segments = pathname.slice(1).replace(/\/+$/, '').split('/');
  const [first, second] = segments;
  if (!pathname.startsWith('/') || SPA_RESERVED_FIRST_SEGMENTS.has(first) ||
      !segments.every((part) => /^[A-Za-z0-9_-]+$/.test(part))) {
    return null;
  }

  const slugIndex = second && !PROJECT_CHILD_SEGMENTS.has(second) ? 1 : 0;
  const slug = segments[slugIndex];
  const rest = segments.slice(slugIndex + 1);
  if (!isProjectSlug(slug) || (rest.length && !PROJECT_CHILD_SEGMENTS.has(rest[0]))) {
    return null;
  }
  return { slug, rest };
}

function resolveProjectId() {
  const cookie = document.cookie
    .split(';')
    .map((part) => part.trim())
    .find((part) => part.startsWith(`${COOKIE_NAME}=`));

  if (cookie) {
    return cookie.split('=')[1];
  }

  return null;
}

function projectSlugForId(selector, projectId) {
  const option = Array.from(selector?.options || []).find((item) => item.value === projectId);
  return option?.dataset?.projectSlug || projectId;
}

/** Workspace URLs carry the project slug alone, so drop any legacy group prefix. */
function workspaceSlug(value) {
  const parts = (value || '').split('/');
  if (parts.length > 2 || (parts.length === 2 && !/^[A-Za-z0-9_-]+$/.test(parts[0]))) {
    return null;
  }
  const slug = parts.at(-1);
  return isProjectSlug(slug) ? slug : null;
}

function resolveProjectIdFromCurrentPath(selector) {
  const currentPathSegment = getWorkspacePath(window.location.pathname)?.slug;
  if (!currentPathSegment) {
    return null;
  }

  const options = Array.from(selector?.options || []);

  const bySlug = options.find(
    (item) => workspaceSlug(item.dataset?.projectSlug) === currentPathSegment,
  );
  if (bySlug?.value) {
    return bySlug.value;
  }

  return null;
}

function navigateToProject(projectId, selector) {
  if (!isResourceId(projectId)) return;
  const nextSlug = workspaceSlug(projectSlugForId(selector, projectId));
  if (!nextSlug) return;

  setCookie(COOKIE_NAME, projectId);
  const workspace = getWorkspacePath(window.location.pathname);
  if (!workspace) {
    window.location.reload();
    return;
  }

  const newPath = `/${[nextSlug, ...workspace.rest].join('/')}`;
  const suffix = window.location.search + window.location.hash;
  window.location.assign(`${newPath}${suffix}`);
}

export function initProjectSelector() {
  const selector = document.getElementById('project-selector');
  if (!selector) {
    return;
  }

  selector.addEventListener('change', () => {
    const projectId = selector.value;
    if (!projectId) {
      return;
    }
    navigateToProject(projectId, selector);
  });

  const hasCookie = document.cookie
    .split(';')
    .map((cookie) => cookie.trim())
    .some((cookie) => cookie.startsWith(`${COOKIE_NAME}=`));

  if (!hasCookie) {
    const firstOption = Array.from(selector.options).find((o) => o.value);
    if (firstOption) {
      selector.value = firstOption.value;
      navigateToProject(firstOption.value, selector);
    }
  } else {
    const activeProject = resolveProjectIdFromCurrentPath(selector) || resolveProjectId();
    if (activeProject) {
      selector.value = activeProject;
    }
  }
}
