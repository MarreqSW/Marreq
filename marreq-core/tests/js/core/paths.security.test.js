import { describe, expect, it } from 'vitest';
import { matchingRoute, projectResourcePath } from '@core/paths.js';

describe('Project resource routes', () => {
  it.each([
    '//example.invalid', 'https://example.invalid', 'javascript:', 'api', '',
    'alpha/flight', 'flight%2Fops', 'flight%252fops', 'flight\\ops', '..', 'flight\n',
  ])('rejects invalid project route %j', (slug) => {
    expect(projectResourcePath(slug, 'requirements', 1)).toBeNull();
  });

  it.each(['../5', '%2e%2e', '%35', '01', '1e2', '1\n', 0, -1, 2147483648])(
    'rejects invalid resource ID %j',
    (id) => expect(projectResourcePath('flight', 'verifications', id, 'edit')).toBeNull(),
  );

  it('bounds numeric project IDs while supporting numeric text slugs', () => {
    expect(projectResourcePath(2147483648, 'requirements', 1)).toBeNull();
    expect(projectResourcePath('2147483648', 'requirements', 1)).toBe('/2147483648/requirements/show/1');
  });

  it('builds current workspace routes and retains search and fragment', () => {
    const path = projectResourcePath('flight-ops', 'requirements', '23', 'edit');
    expect(path).toBe('/flight-ops/requirements/23/edit');
    expect(matchingRoute(`${path}?tab=review&label=a%2Fb#notes`, path))
      .toBe('/flight-ops/requirements/23/edit?tab=review&label=a%2Fb#notes');
    expect(projectResourcePath('flight-ops', 'verifications', 24)).toBe('/flight-ops/verifications/24');
  });

  it.each([
    'https://example.invalid/flight/requirements/1/edit',
    '//example.invalid/flight/requirements/1/edit',
    'javascript:', '/other/requirements/1/edit', '/flight/requirements/2/edit',
    '/flight/requirements/%31/edit', '/flight/requirements/../requirements/1/edit',
    ' /flight/requirements/1/edit',
  ])('rejects unexpected destination %j', (destination) => {
    expect(matchingRoute(destination, '/flight/requirements/1/edit')).toBeNull();
  });
});
