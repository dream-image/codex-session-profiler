---
phase: 01-session
plan: "12"
subsystem: management
tags: [delete, clear, restore, concurrency]
requires:
  - phase: 01-session/01-11
    provides: Protected loopback mutation routes and privacy boundaries
provides:
  - Race-safe delete, clear, and restore management commands
  - Quiescence and next-generation scan completion semantics
  - Deterministic stale-ingest and source-immutability proofs
affects: [01-13, backend, frontend]
tech-stack:
  added: []
  patterns: [quiescence lease, generation fence, post-commit acknowledgement]
key-files:
  created: [backend/tests/record_management.rs]
  modified: [backend/src/source/mod.rs, backend/src/store/writer.rs, backend/src/api/dto.rs, backend/src/api/handlers.rs, backend/src/api/mod.rs]
key-decisions:
  - "Clear holds a quiescence write lease and validates the latest revision/count instead of silently retrying."
  - "Restore acknowledges only after the next full generation commits and the atomic snapshot is reread."
patterns-established:
  - "Management commands use local IDs and frozen typed store contracts; source files remain read-only."
requirements-completed: [HIST-03, PRIV-01, PRIV-02]
coverage:
  - id: D8
    description: "Delete and clear cannot be undone by stale ingest after their commit."
    requirement: HIST-03
    verification: stale_ingest_delete_does_not_recreate_session, stale_ingest_clear_does_not_recreate_sessions
    status: pass
  - id: D9
    description: "Restore during an active scan waits for the next generation and preserves source bytes."
    requirement: HIST-03
    verification: mid_scan_restore_waits_for_next_generation, source_immutable_across_management
    status: pass
---

# Phase 01 Plan 12: Race-Safe Record Management

## Performance

- **Duration:** 20 min
- **Tasks:** 3
- **Files modified:** 6

## Accomplishments

- Added quiescence leases, atomic clear/delete/restore commits, and writer-side stale-ingest fences.
- Added clear revision/count conflicts and restore completion after the next full scan generation.
- Added four deterministic management tests covering stale ingest, active restore, security routing, and source immutability.

## Verification

- Backend full suite: 32 tests passed.
- Clippy `-D warnings`, formatting, diff checks, and exact-name gates passed.

## Task Commits

1. **Tasks 1-3: race-safe record management** - `b3251cc`

## Next Phase Readiness

- Plan 01-13 can connect the protected management API to dialogs, ignored-session controls, and final smoke coverage.
