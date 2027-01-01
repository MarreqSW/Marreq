# Cloud changelog

## [Unreleased]

## [0.1.5] - 2027-01-01

### Added
- Add a configurable requirement workflow per project: states, moves, edit outcomes and approval. New projects use it; existing ones keep the previous rules until they adopt it. Needs a database migration (#509).
- Edit and delete discussion comments, with restricted history. Needs a database migration (#483).
- Generate requirement and use case reports separately. Needs a database migration (#484).
- Report the optional UTC `build_date` in `GET /api/meta/build` (#461).
- Add a project setting, off by default, that keeps authors from approving their own requirement and use case versions. Needs a database migration.
- Limit registration and password reset requests per client address (20 per hour, then 429) and reset emails per account (3 per hour). Registration now answers 201 also for an email that already has an account, and emails are sent in the background.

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
- Make an existing account with the address in `MARREQ_SITE_ADMIN_EMAIL` site administrator only if it verified that address, or with the bootstrap password in place of its own, and refuse to register that address.
- Keep semantic search from blocking the whole server when something is saved at the same time.
- Shorten long text without cutting an accented character in half, which made requirement activity, ReqIF import and semantic search fail.
- Save an edited verification and its requirement links together or not at all, refuse the save (409) if someone else changed them meanwhile, and keep the suspect mark of the links that stay.
- Send and show project notifications only to users who can read the project, require that access to subscribe to them, and end the subscription when a member is removed.
- Reject a category, status, applicability, verification method or parent verification of another project when creating or updating requirements and verifications.
- Let the OAuth consent page return to the application: browsers that apply `form-action` to redirects, such as Chrome, blocked it after **Allow** or **Deny**.
- Sign the user out everywhere and invalidate their other reset links when they reset their password by email, and change a password and end its sessions in one transaction.
- Keep the first reviewer or approver of a requirement version when two people decide at the same time, and record the decision and its suspect links together.
- Record every MCP operation in the audit log: accept any tool, including the use case ones, and shorten long parameters instead of refusing the entry.

## [0.1.4] - 2026-12-02

### Changed
- Update locked Rust dependencies (#454).

## [0.1.3] - 2026-12-02

### Fixed
- Update the locked `curve25519-dalek` dependency to 5.1.0 to address RUSTSEC-2026-0620.

## [0.1.2] - 2026-11-26

### Changed
- Update the bundled PostgreSQL migration runner to `diesel_migrations` 2.4.0 and Diesel 2.4.0 (#446).

## [0.1.1] - 2026-11-24

### Added
- First coordinated image for the hosted backend, which supports self-registration, email verification, and an initial site administrator.
- Added Cloud-specific build metadata and retained HTTP contract evidence for the Frontend and MCP deployment checks (#423).
- Added explicit, serialized database migrations with a production backup and isolated restore rehearsal before schema changes (#435).

### Changed
- Cloud startup validates the prepared schema. Operators apply migrations explicitly, and container startup defaults to no demo seeding (#435).
- Isolated the Cloud image build from Server sources and updated locked Rust dependencies (#440).

## [0.1.0] - Bootstrap

- Register the existing Cargo package version as a development baseline.
  Cloud publication could not be verified.
