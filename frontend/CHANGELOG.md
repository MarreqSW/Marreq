# Frontend changelog

## [Unreleased]

## [0.2.7] - 2027-01-01

### Added
- Edit the requirement workflow of a project, and move requirements through it with **Move to…** (#509).
- Choose in Project settings that authors cannot approve their own versions.
- Edit and delete discussion comments (#483), and generate requirement and use case reports separately (#484).
- Collapse branches in the use case flow view (#493) and preview saved working drafts.
- Add `MARREQ_TRUSTED_PROXIES` to take the client address from the `X-Forwarded-For` of an outer reverse proxy. `docker-compose.prod.yml` trusts the Docker gateway by default, so login limits and the audit log no longer see every user at one address.
- Add **About Marreq** (`/settings/about`) with the UI and API versions, commits and build dates, deployment type, support links and a copyable diagnostic summary (#461).

### Changed
- Reorganize the requirement page (#481) and use one toolbar for the Table, List and Graph views (#465).
- Edit requirements in the table only in **Edit mode** (#464), and mark only the requirements that are not approved.
- Send a Content-Security-Policy, `Strict-Transport-Security` and `X-Content-Type-Options: nosniff` with the web UI. Scripts can only come from its own origin.
- Use the official Marreq logo in the sidebar, start screen and Administration, and remove version numbers from the sidebar and Help (#461).
- Mark formula-like cells as text in the verifications CSV export too.
- Disable the **Owner** field in Project settings for users who cannot change it.

### Fixed
- Keep the page open when the server cannot be reached for a moment, instead of signing the user out or showing a blank page after saving.
- Include complete Description and Rationale in requirements CSV exports and neutralize formula-like cells (#479).
- Keep the unsaved draft of each requirement when following a link from one editor to another, or switching project on the new requirement page.
- Preserve the Requirements page across browser reloads and fall back to the last available page when results shrink (#477).
- Do not let the project reviewer list be replaced when it could not be loaded.
- Open each page afresh when switching project, and each requirement or verification when following a link, so a page never shows or saves the previous one's data.

## [0.2.6] - 2026-12-02

### Changed
- Rebuild the Frontend image through the updated coordinated publication workflow.

## [0.2.5] - 2026-12-02

### Fixed
- Update locked React Router packages to address security advisories.

## [0.2.4] - 2026-11-26

### Changed
- Rebuild the Frontend image for the updated coordinated release workflow, which now deploys published images by digest (#450, #451).

## [0.2.3] - 2026-11-24

### Added
- Added a cache administration page for inspecting cache statistics and evicting cached entries (#250).
- Added build identity at `/build-info.json` and retained the Frontend HTTP contract for compatibility checks against Server and Cloud (#423).

### Changed
- The SPA can start when optional MCP is down, with MCP routing available when the upstream recovers (#436).
- Aligned API client types and compatibility checks with the shared HTTP contract (#424).
- Updated locked npm dependencies.

## [0.2.2] - Bootstrap

- Adopt the version floor from the existing `marreq-frontend-v0.2.2` tag and GHCR image.
