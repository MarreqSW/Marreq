import { projectResourcePath } from '../core/paths.js';

/** Legacy triggers use the SPA editor. The server has no HTML fragment endpoint. */
export function initEditPanelFallback(panelId, resource, idKey) {
  const panel = document.getElementById(panelId);
  if (!panel) return;

  function closePanel() {
    panel.hidden = true;
    panel.setAttribute('aria-hidden', 'true');
    panel.replaceChildren();
  }

  document.addEventListener('click', (event) => {
    const trigger = event.target.closest('[data-action="open-edit-panel"]');
    if (trigger) {
      event.preventDefault();
      const page = document.querySelector('.marreq-requirements-page[data-project-slug]');
      const slug = trigger.dataset.projectSlug || page?.dataset.projectSlug.trim();
      const path = projectResourcePath(slug, resource, trigger.dataset[idKey], 'edit');
      const message = document.createElement('p');
      message.className = 'marreq-requirements-edit-panel__loading';
      message.textContent = 'The edit panel is unavailable.';
      if (path) {
        const link = document.createElement('a');
        link.href = path;
        link.textContent = 'Open full edit page';
        message.append(' ', link, '.');
      }
      panel.replaceChildren(message);
      panel.hidden = false;
      panel.setAttribute('aria-hidden', 'false');
      message.querySelector('a')?.focus();
    }
    if (event.target.closest('[data-action="close-edit-panel"]')) closePanel();
  });

  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && !panel.hidden) closePanel();
  });
}
