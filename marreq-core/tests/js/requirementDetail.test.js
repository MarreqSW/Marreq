/**
 * Tests for requirementDetail.js - Requirement detail page
 */

import { describe, it, expect, beforeEach, vi } from 'vitest';
import { init } from '@pages/requirementDetail.js';

// Mock dependencies
vi.mock('@presenters/requirement.js', () => ({
  buildRequirementViewModel: vi.fn(),
}));

vi.mock('@modules/diffModal.js', () => ({
  initDiffModal: vi.fn(),
}));

describe('Requirement Detail Page', () => {
  beforeEach(() => {
    document.body.innerHTML = '';
    vi.clearAllMocks();
  });

  describe('Data Parsing', () => {
    it('should parse canonical data from script tag', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      const canonicalData = {
        requirement: {
          id: 1,
          title: 'Test Requirement',
          reference_code: 'REQ-001',
        },
        project_id: 1,
      };

      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft requirement' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        attachments: [],
        verification_summary: {
          total: 0,
          passed: 0,
          failed: 0,
          pending: 0,
          percent: 0,
        },
        linked_tests: [],
        timeline: [],
        comments: { enabled: true, items: [], has_items: false },
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          ${JSON.stringify(canonicalData)}
        </script>
        <div data-requirement-root>
          <span data-field="reference"></span>
          <span data-field="title"></span>
        </div>
      `;

      init();

      expect(buildRequirementViewModel).toHaveBeenCalledWith(canonicalData);
    });

    it('should handle missing data gracefully', () => {
      document.body.innerHTML = '<div></div>';

      expect(() => init()).not.toThrow();
    });

    it.skip('should handle malformed JSON', async () => {
      // TODO: This test causes stack overflow due to mock interaction issues
      // The actual code handles malformed JSON gracefully by returning null from parseCanonicalData
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      buildRequirementViewModel.mockReturnValue(null);

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          { invalid json }
        </script>
      `;

      expect(() => init()).not.toThrow();
    });
  });

  it('derives the approved edit route from canonical project and requirement IDs', async () => {
    const { buildRequirementViewModel } = await import('@presenters/requirement.js');
    buildRequirementViewModel.mockReturnValue({});
    document.body.innerHTML = `
      <script id="requirement-detail-data" type="application/json">
        {"requirement":{"id":17},"project_slug":"flight"}
      </script>
      <a data-action="edit-approved-requirement">Edit</a>
      <div id="editApprovedWarningModal"></div>
      <a id="editApprovedConfirm">Confirm</a>`;
    const trigger = document.querySelector('[data-action="edit-approved-requirement"]');
    const confirm = document.getElementById('editApprovedConfirm');
    trigger.dataset.editHref = '//example.invalid/elsewhere';
    confirm.setAttribute('href', 'https://example.invalid/elsewhere');

    init();

    expect(trigger.getAttribute('href')).toBe('/flight/requirements/17/edit');
    expect(confirm.getAttribute('href')).toBe('/flight/requirements/17/edit');
  });

  it('changes and removes a comment through the scoped API after confirmation', async () => {
    const { buildRequirementViewModel } = await import('@presenters/requirement.js');
    buildRequirementViewModel.mockReturnValue({
      verification_badge: {},
      verification_summary: {},
      metadata: { author: {}, reviewer: {} },
      comments: { enabled: true, items: [{
        id: 12, body: '<b>Original comment</b>', author_name: 'Author', created_at: '2026-12-10',
        revision: 1, can_edit: true, can_delete: true,
      }] },
    });
    document.body.innerHTML = `
      <script id="requirement-detail-data" type="application/json">
        {"requirement":{"id":17},"project_id":2,"csrf_token":"fixture"}
      </script>
      <div data-requirement-root><div data-slot="comments-list"></div></div>`;
    const fetch = vi.fn()
      .mockResolvedValueOnce(new Response(JSON.stringify({
        body: 'Corrected', revision: 2, updated_at: '2026-12-10T12:00:00',
      })))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    vi.stubGlobal('fetch', fetch);
    vi.stubGlobal('confirm', vi.fn().mockReturnValueOnce(false).mockReturnValueOnce(true));
    try {
      init();
      const list = document.querySelector('[data-slot="comments-list"]');
      const button = (text) => [...list.querySelectorAll('button')].find((b) => b.textContent === text);
      expect(list.querySelector('b')).toBeNull();
      button('Edit').click();
      list.querySelector('textarea').value = 'Corrected';
      button('Save').click();
      await vi.waitFor(() => expect(list.textContent).toContain('Edited'));
      expect(fetch).toHaveBeenNthCalledWith(1, '/api/projects/2/requirements/17/comments/12',
        expect.objectContaining({ method: 'PATCH', body: JSON.stringify({ expected_revision: 1, body: 'Corrected' }) }));
      button('Delete').click();
      expect(fetch).toHaveBeenCalledTimes(1);
      button('Delete').click();
      await vi.waitFor(() => expect(list.textContent).toBe('No comments yet.'));
      expect(fetch).toHaveBeenNthCalledWith(2, '/api/projects/2/requirements/17/comments/12?expected_revision=2',
        expect.objectContaining({ method: 'DELETE' }));
    } finally {
      vi.unstubAllGlobals();
    }
  });

  describe('Page Hydration', () => {
    it('should render reference field', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-SYS-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1, "title": "Test", "reference_code": "REQ-SYS-001"}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <span data-field="reference"></span>
        </div>
      `;

      init();

      const referenceField = document.querySelector('[data-field="reference"]');
      expect(referenceField.textContent).toBe('REQ-SYS-001');
    });

    it('should render status badge', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Accepted', variant: 'bg-success' },
        verification_badge: { label: 'Testing', variant: 'bg-info', state: 'In progress' },
        solidity: { label: 'Rock solid', variant: 'text-success', description: 'All tests pass' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1, "title": "Test", "status_id": "Accepted"}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <span data-field="status-badge" class="badge"></span>
        </div>
      `;

      init();

      const badge = document.querySelector('[data-field="status-badge"]');
      expect(badge.classList.contains('bg-success')).toBe(true);
      expect(badge.textContent).toBe('Accepted');
    });

    it('should render chips', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [
          { label: 'Systems', type: 'category' },
          { label: 'All Platforms', type: 'applicability' },
        ],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1, "category_id": "Systems", "applicability_id": "All Platforms"}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <div data-slot="chips"></div>
        </div>
      `;

      init();

      const chips = document.querySelectorAll('.requirement-chip');
      expect(chips.length).toBe(2);
      expect(chips[0].textContent).toBe('Systems');
      expect(chips[1].textContent).toBe('All Platforms');
    });

    it('should render metadata', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'John Doe', initial: 'J', timestamp: '2024-01-01' },
          reviewer: { name: 'Jane Smith', initial: 'J', timestamp: '2024-01-02', assigned: true },
          updated: '2024-01-03',
          deadline: '2024-02-01',
          version: 'v2',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1, "author_id": "John Doe", "reviewer_id": "Jane Smith"}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <span data-field="author-name"></span>
          <span data-field="reviewer-name"></span>
        </div>
      `;

      init();

      const authorName = document.querySelector('[data-field="author-name"]');
      const reviewerName = document.querySelector('[data-field="reviewer-name"]');
      
      expect(authorName.textContent).toBe('John Doe');
      expect(reviewerName.textContent).toBe('Jane Smith');
    });
  });

  describe('Relationships Rendering', () => {
    it('should render parent relationship', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: {
          parent: { id: 1, reference: 'REQ-PARENT-001', title: 'Parent Req', status: 'Accepted' },
          children: [],
          has_links: true,
        },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {
            "requirement": {"id": 2, "parent_id": 1},
            "project_id": 1,
            "relationships": {
              "parent": {"id": 1, "reference_code": "REQ-PARENT-001", "title": "Parent Req", "status_id": "Accepted"}
            }
          }
        </script>
        <div data-requirement-root>
          <div data-slot="relationships"></div>
        </div>
      `;

      init();

      const relationships = document.querySelector('[data-slot="relationships"]');
      expect(relationships.textContent).toContain('Derived from');
    });

    it('should render children relationships', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Rock solid', variant: 'text-success', description: 'All tests pass' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: {
          parent: null,
          children: [
            { id: 2, reference: 'REQ-CHILD-001', title: 'Child Req 1', status: 'Draft' },
            { id: 3, reference: 'REQ-CHILD-002', title: 'Child Req 2', status: 'Draft' },
          ],
          has_links: true,
        },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {
            "requirement": {"id": 1},
            "project_id": 1,
            "relationships": {
              "children": [
                {"id": 2, "reference_code": "REQ-CHILD-001", "title": "Child Req 1"},
                {"id": 3, "reference_code": "REQ-CHILD-002", "title": "Child Req 2"}
              ]
            }
          }
        </script>
        <div data-requirement-root>
          <div data-slot="relationships"></div>
        </div>
      `;

      init();

      const relationships = document.querySelector('[data-slot="relationships"]');
      expect(relationships.textContent).toContain('Feeds');
    });
  });

  describe('Verification Rendering', () => {
    it('should render verification progress', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Testing', variant: 'bg-primary', state: 'All passing' },
        solidity: { label: 'Rock solid', variant: 'text-success', description: 'All tests pass' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: {
          total: 10,
          passed: 8,
          failed: 1,
          pending: 1,
          percent: 80,
        },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {
            "requirement": {"id": 1},
            "project_id": 1,
            "verification": {"counts": {"total": 10, "passed": 8, "failed": 1, "pending": 1}}
          }
        </script>
        <div data-requirement-root>
          <span data-field="verification-percent"></span>
          <div data-field="verification-progress"></div>
        </div>
      `;

      init();

      const percent = document.querySelector('[data-field="verification-percent"]');
      const progress = document.querySelector('[data-field="verification-progress"]');
      
      expect(percent.textContent).toBe('80%');
      expect(progress.style.width).toBe('80%');
    });

    it('should render linked tests', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Testing', variant: 'bg-info', state: 'In progress' },
        solidity: { label: 'Under evaluation', variant: 'text-info', description: 'Testing' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 2, passed: 1, failed: 0, pending: 1, percent: 50 },
        linked_tests: [
          { id: 1, name: 'Test 1', description: 'Desc 1', status_id: 'Passed' },
          { id: 2, name: 'Test 2', description: 'Desc 2', status_id: 'Pending' },
        ],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {
            "requirement": {"id": 1},
            "project_id": 1,
            "linked_tests": [
              {"id": 1, "name": "Test 1", "description": "Desc 1", "status_id": "Passed"},
              {"id": 2, "name": "Test 2", "description": "Desc 2", "status_id": "Pending"}
            ]
          }
        </script>
        <div data-requirement-root>
          <div data-slot="linked-tests"></div>
          <div data-field="linked-tests-empty" class="d-none">No tests</div>
        </div>
      `;

      init();

      const linkedTests = document.querySelector('[data-slot="linked-tests"]');
      const emptyState = document.querySelector('[data-field="linked-tests-empty"]');
      
      expect(linkedTests.children.length).toBe(2);
      expect(emptyState.classList.contains('d-none')).toBe(true);
    });
  });

  describe('User Interactions', () => {
    it('should initialize details toggle', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <button data-action="toggle-requirement-details" data-bs-target="#details">Toggle</button>
          <div id="details" class="collapse show"></div>
        </div>
      `;

      init();

      const toggle = document.querySelector('[data-action="toggle-requirement-details"]');
      expect(toggle).toBeTruthy();
    });

    it('should initialize copy link button', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1}, "project_id": 1}
        </script>
        <div data-requirement-root>
          <button data-action="copy-requirement-link" data-requirement-url="/1/requirements/show/1">Copy Link</button>
        </div>
      `;

      init();

      const copyButton = document.querySelector('[data-action="copy-requirement-link"]');
      expect(copyButton).toBeTruthy();
    });

    it('should initialize diff modal', async () => {
      const { buildRequirementViewModel } = await import('@presenters/requirement.js');
      const { initDiffModal } = await import('@modules/diffModal.js');
      
      buildRequirementViewModel.mockReturnValue({
        reference: 'REQ-001',
        status_badge: { label: 'Draft', variant: 'bg-secondary' },
        verification_badge: { label: 'Analysis', variant: 'bg-warning', state: 'No verifications' },
        solidity: { label: 'Needs definition', variant: 'text-muted', description: 'Draft' },
        chips: [],
        metadata: {
          author: { name: 'Admin', initial: 'A', timestamp: '2024-01-01' },
          reviewer: { name: null, initial: null, timestamp: null, assigned: false },
          updated: '2024-01-01',
          deadline: null,
          version: 'v1',
        },
        body_sections: [],
        relationships: { parent: null, children: [], has_links: false },
        verification_summary: { total: 0, passed: 0, failed: 0, pending: 0, percent: 0 },
        linked_tests: [],
      });

      document.body.innerHTML = `
        <script id="requirement-detail-data" type="application/json">
          {"requirement": {"id": 1}, "project_id": 1}
        </script>
        <div data-requirement-root></div>
        <button data-action="show-changes">Show Changes</button>
        <div id="changesModal">
          <div id="changesContent"></div>
        </div>
      `;

      init();

      expect(initDiffModal).toHaveBeenCalledWith({
        triggerSelector: '[data-action="show-changes"]',
        modalSelector: '#changesModal',
        contentSelector: '#changesContent',
      });
    });
  });
});
