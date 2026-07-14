---
phase: 01-session
plan: "11"
subsystem: security
tags: [loopback, csrf, privacy, sqlite]
requires:
  - phase: 01-session/01-09
    provides: Atomic catalog API and runtime security state
provides:
  - Retained IPv4 loopback listener and external static-root startup
  - Exact Host/Origin/token/JSON/body mutation gates
  - Multi-sink privacy canary and local permission proofs
affects: [01-12, backend, startup]
tech-stack:
  added: []
  patterns: [retained listener authority, post-delete WAL truncate]
key-files:
  created: [backend/tests/privacy_boundary.rs, backend/tests/loopback_server.rs]
  modified: [backend/src/api/mod.rs, backend/src/api/security.rs, backend/src/app.rs, backend/src/config.rs, backend/src/store/writer.rs]
key-decisions:
  - "Derive request authority, browser URL, and opener URL from the retained listener."
  - "Keep security and privacy boundaries typed and reject mutations before writer dispatch."
patterns-established:
  - "Local startup uses external frontend assets and nonfatal browser opening."
requirements-completed: [PRIV-01, PRIV-02]
coverage:
  - id: D6
    description: "Privacy canaries never cross queue, logs, database, WAL, or API boundaries."
    requirement: PRIV-01
    verification: privacy_boundary.rs
    status: pass
  - id: D7
    description: "Only retained IPv4 loopback listener and exact mutation request gates are accepted."
    requirement: PRIV-02
    verification: loopback_server.rs
    status: pass
---

# Phase 01 Plan 11: Loopback and Privacy Boundary Hardening

## Performance

- **Duration:** 15 min
- **Tasks:** 3
- **Files modified:** 8

## Accomplishments

- Added exact Host, Origin, runtime token, JSON, and bounded-body enforcement without CORS.
- Added 0700 application data, 0600 database, required SQLite settings, and post-delete WAL truncation.
- Added retained next-free-port loopback startup, external static root, fixed browser opener, and multi-sink privacy tests.

## Verification

- Privacy and loopback exact test suites passed.
- Catalog snapshot and walking-skeleton regressions passed.
- Clippy `-D warnings`, formatting, and diff checks passed.

## Task Commits

1. **Tasks 1-3: loopback and privacy boundary hardening** - `c9d41d7`

## Deviations

- `scripts/run-local` already satisfied the required external-assets command contract.
- `backend/tests/catalog_snapshot.rs` only adapted its router setup to the explicit security state.

## Next Phase Readiness

- Plan 01-12 can implement destructive clear/delete/restore management on the protected API.
