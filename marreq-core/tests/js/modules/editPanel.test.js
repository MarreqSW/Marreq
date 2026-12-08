import { expect, it, vi } from 'vitest';
import { initEditPanelFallback } from '@modules/editPanel.js';

it.each([
  ['requirement-edit-panel', 'requirements', 'requirementId'],
  ['test-edit-panel', 'verifications', 'testId'],
])('offers the full editor for %s without fetching HTML', (panelId, resource, idKey) => {
  document.body.innerHTML = `
    <div class="marreq-requirements-page" data-project-slug="flight"></div>
    <button data-action="open-edit-panel">Edit</button>
    <aside id="${panelId}" hidden aria-hidden="true"></aside>`;
  const trigger = document.querySelector('button');
  const panel = document.getElementById(panelId);
  const fetchSpy = vi.spyOn(globalThis, 'fetch');
  try {
    initEditPanelFallback(panelId, resource, idKey);
    trigger.dataset[idKey] = '%2f37';
    trigger.click();
    expect(panel.textContent).toBe('The edit panel is unavailable.');
    expect(panel.querySelector('a')).toBeNull();

    trigger.dataset[idKey] = '37';
    trigger.click();
    expect(panel.querySelector('a').getAttribute('href')).toBe(`/flight/${resource}/37/edit`);
    expect(panel.getAttribute('aria-hidden')).toBe('false');
    expect(fetchSpy).not.toHaveBeenCalled();

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(panel.hidden).toBe(true);
    expect(panel.childElementCount).toBe(0);
  } finally {
    fetchSpy.mockRestore();
  }
});
