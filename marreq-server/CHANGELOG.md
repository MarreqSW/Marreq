# Server changelog

## [Unreleased]

## [0.2.6] - 2027-01-01

### Added
- Add a configurable requirement workflow per project: states, moves, edit outcomes and approval. New projects use it; existing ones keep the previous rules until they adopt it. Needs a database migration (#509).
- Edit and delete discussion comments, with restricted history. Needs a database migration (#483).
- Generate requirement and use case reports separately. Needs a database migration (#484).
- Report the optional UTC `build_date` in `GET /api/meta/build` (#461).
- Add a project setting, off by default, that keeps authors from approving their own requirement and use case versions. Needs a database migration.

### Changed
- Limit the contents of an imported spreadsheet (50,000 rows, 256 columns, 1,000,000 cells, 64 MiB decompressed), read at most two at a time, and stop accepting the old `.xls` format.
- Let only the project owner or an instance administrator change the owner, and do not make whoever edits a project without owner its owner.
- Keep simultaneous spreadsheet imports from using the same temporary file, which made them fail or read each other's file.
- Wait out the login delay after failed attempts without blocking other requests, check passwords outside the repository lock, and count parallel login attempts against the same lockout.
- Import ReqIF requirements in the draft status, with a warning, when the file asks for another status and the user is not a project reviewer.
- Show on the OAuth consent page which host receives the access, and explain an invalid request on a page instead of redirecting to the application.
- Reserve `settings` as a system route, so new users, groups and projects cannot use it as their URL name. Existing ones keep it, and a user whose username is reserved can still update their profile (#461).
- Refuse API tokens limited to a project (403) on group routes, project creation and project bundle import.
- Mark cells that a spreadsheet could run as a formula as text in the traceability matrix CSV.

### Fixed
- Include verification descriptions in PDF verification reports (#488).
- Keep semantic search from blocking the whole server when something is saved at the same time.
- Shorten long text without cutting an accented character in half, which made requirement activity, ReqIF import and semantic search fail.
- Save an edited verification and its requirement links together or not at all, refuse the save (409) if someone else changed them meanwhile, and keep the suspect mark of the links that stay.
- Send and show project notifications only to users who can read the project, require that access to subscribe to them, and end the subscription when a member is removed.
- Reject a category, status, applicability, verification method or parent verification of another project when creating or updating requirements and verifications.
- Let the OAuth consent page return to the application: browsers that apply `form-action` to redirects, such as Chrome, blocked it after **Allow** or **Deny**.
- Change a password and end its sessions in one transaction, and report an error when an administrator sets a password but the user's sessions could not be ended.
- Keep the first reviewer or approver of a requirement version when two people decide at the same time, and record the decision and its suspect links together.
- Record every MCP operation in the audit log: accept any tool, including the use case ones, and shorten long parameters instead of refusing the entry.

## [0.2.5] - 2026-12-02

### Changed
- Update locked Rust dependencies (#454).

## [0.2.4] - 2026-12-02

### Fixed
- Update the locked `curve25519-dalek` dependency to 5.1.0 to address RUSTSEC-2026-0620.

## [0.2.3] - 2026-11-26

### Changed
- Update the bundled PostgreSQL migration runner to `diesel_migrations` 2.4.0 and Diesel 2.4.0 (#446).

## [0.2.2] - 2026-11-24

### Added
- Added exact version, source revision, and API contract identity to coordinated Server images. Build metadata identifies the self-hosted deployment variant (#423).
- Added a serialized migration command and a one-shot Compose migration job, with backup and restore-rehearsal gates for production migrations (#435).

### Changed
- Server startup validates the prepared database schema. Operators apply migrations explicitly, and container startup defaults to no demo seeding (#435).
- Isolated Server and Cloud image build inputs so the self-hosted build excludes Cloud sources (#440).
- Updated locked Rust dependencies, including security fixes.

### Fixed
- Cache statistics now reflect entries actually present in the shared cache.

## [0.2.1] - Bootstrap

- Adopt the version floor from the existing `marreq-server-v0.2.1` tag and GHCR image.
