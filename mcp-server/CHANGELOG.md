# MCP changelog

## [Unreleased]

## [0.2.5] - 2027-01-01

### Added
- Tools to manage categories and applicability (#475).
- Requirement workflow tools: `get_requirement_workflow`, `get_requirement_workflow_template`, `validate_requirement_workflow`, `update_requirement_workflow`, `list_requirement_transitions` and `transition_requirement`.
- `patch_requirement` accepts `change_kind` and `change_reason` for workflow edit outcomes.

### Changed
- `set_approval` describes how an enabled requirement workflow maps it onto a move.

### Fixed
- Shorten long parameters and results before sending an audit entry, so that the backend does not refuse it.

## [0.2.4] - 2026-12-02

### Changed
- Rebuild the MCP image through the updated coordinated publication workflow.

## [0.2.3] - 2026-12-02

### Fixed
- Update locked Hono, `@hono/node-server`, and `cross-spawn` dependencies to address security advisories.

## [0.2.2] - 2026-11-26

### Changed
- Rebuild the MCP image for the updated coordinated release workflow, which now deploys published images by digest (#450, #451).

## [0.2.1] - 2026-11-24

### Added
- The MCP handshake advertises the packaged release version, and HTTP mode reports build identity at `/build-info` (#423).
- Added a retained MCP HTTP contract and backend compatibility range for checks against Server and Cloud (#424).

### Changed
- Aligned the MCP client's API types and HTTP behavior with the verified backend contract (#424).
- Updated locked npm dependencies, including security fixes.

## [0.2.0] - Bootstrap

- Adopt the version floor from the existing `marreq-mcp-v0.2.0` tag and GHCR image.
  The image lacks source revision metadata.
