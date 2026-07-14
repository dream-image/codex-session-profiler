---
phase: 02-rollout
plan: "02"
subsystem: database
tags: [rust, sqlite, sqlx, rollout, idempotency]
requires:
  - phase: 02-rollout
    provides: redacted rollout source and commit contract
provides:
  - Durable TEXT canonical source revisions and lifecycle fact schema
  - Atomic rollout fact, cursor, projection, and revision writes
  - SQLite constraints for path-independent deduplication and warning/cursor metadata
affects: [02-03, 02-04, 02-05, 02-06, 02-07]
tech-stack:
  added: []
  patterns: [SQLite migration rebuild, canonical revision validation, fault-injected transaction tests]
key-files:
  created:
    - backend/migrations/0002_rollout.sql
  modified:
    - backend/src/domain/normalized_event.rs
    - backend/src/store/mod.rs
    - backend/src/store/writer.rs
    - backend/src/projection/session_catalog.rs
    - backend/tests/rollout.rs
    - backend/tests/support/mod.rs
    - backend/src/source/codex_catalog.rs
    - backend/src/api/mod.rs
    - backend/src/store/queries.rs
    - backend/tests/catalog_discovery.rs
    - backend/tests/catalog_snapshot.rs
    - backend/tests/privacy_boundary.rs
    - backend/tests/record_management.rs
key-decisions:
  - "Canonical source revisions are bounded TEXT values using o1:<positive-decimal-ordinal> or l1:<positive-decimal-ordinal>; path and physical cursor metadata stay separate."
  - "Rollout ingestion has a dedicated StoreHandle command so cursor advancement joins fact, projection, and revision in the same transaction."
  - "The writer's idempotency key uses the full source session identity, event kind, and canonical revision."
requirements-completed: [SRC-02, HIST-02]
coverage:
  - id: D1
    description: "TEXT canonical source revision schema with strict format and uniqueness constraints"
    requirement: SRC-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_schema_constraints"
        status: pass
    human_judgment: false
  - id: D2
    description: "Path-independent active/archive deduplication for one logical rollout fact"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_schema_constraints"
        status: pass
    human_judgment: false
  - id: D3
    description: "Atomic rollback and retry for fact, cursor, projection, and revision"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_writer_atomicity"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 2: Durable rollout contract Summary

**SQLite-backed lifecycle facts with canonical TEXT revisions and atomic cursor/projection commits**

## Performance

- **Duration:** 7 min
- **Started:** 2026-07-15T01:37:00+08:00
- **Completed:** 2026-07-15T01:44:44+08:00
- **Tasks:** 1
- **Files modified:** 14

## Accomplishments

- Added migration `0002_rollout.sql` with lifecycle facts, TEXT revision checks, cursors, warning indexes, and uniqueness constraints.
- Extended normalized events with session/turn/item lifecycle metadata while retaining a redacted allowlist boundary.
- Added dedicated rollout ingestion with transactional cursor persistence and one-shot `WriterFault::AfterFactInsert` rollback coverage.
- Updated existing event fixtures and adapters to use canonical revisions without changing their privacy behavior.

## Task Commits

1. **Task 1: 固化 path-independent 生命周期事实与 canonical source_revision** - `b395549` (feat)

## Files Created/Modified

- `backend/migrations/0002_rollout.sql` - Rebuilds Phase 1 source-revision tables and adds rollout cursor/warning storage.
- `backend/src/domain/normalized_event.rs` - Adds lifecycle allowlist metadata and canonical revision validation.
- `backend/src/store/mod.rs` - Adds the rollout ingest command and handle method.
- `backend/src/store/writer.rs` - Commits facts, cursor, projection, and revision atomically.
- `backend/src/projection/session_catalog.rs` - Projects TEXT canonical revisions.
- `backend/tests/rollout.rs` - Adds schema, deduplication, RED-contract GREEN, and atomicity coverage.

## Decisions Made

- Kept physical cursor identity separate from logical source revision and kept the idempotency key path-independent.
- Used a dedicated rollout ingest command so existing Phase 1 scanner calls remain compatible while rollout callers can submit a cursor.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 02-03 to implement active JSONL complete-line tailing against the durable rollout command and cursor boundary.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
