# Cloud changelog

## [Unreleased]

### Added
- Report the optional UTC `build_date` in `GET /api/meta/build` (#461).

### Changed
- Limit the contents of an imported spreadsheet (50,000 rows, 256 columns, 1,000,000 cells, 64 MiB decompressed), read at most two at a time, and stop accepting the old `.xls` format.
- Keep simultaneous spreadsheet imports from using the same temporary file, which made them fail or read each other's file.
- Wait out the login delay after failed attempts without blocking other requests, check passwords outside the repository lock, and count parallel login attempts against the same lockout.
- Reserve `settings` as a system route, so new users, groups and projects cannot use it as their URL name. Existing ones keep it, and a user whose username is reserved can still update their profile (#461).

### Fixed
- Send and show project notifications only to users who can read the project, require that access to subscribe to them, and end the subscription when a member is removed.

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
