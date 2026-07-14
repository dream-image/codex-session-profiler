---
phase: 02-rollout
plan: "03"
subsystem: source
tags: [rust, jsonl, tailing, cursor, sqlite, privacy]
requires:
  - phase: 02-rollout
    provides: durable rollout revision, cursor, and writer contract
provides:
  - Complete-line active JSONL tailer with bounded input
  - Physical identity and truncate/replacement cursor recovery
  - Production rollout tail-to-store connection with periodic reconcile
affects: [02-04, 02-05, 02-06, 02-07]
tech-stack:
  added: []
  patterns: [bounded complete-line reader, physical cursor resume, managed rollout adapter]
key-files:
  created:
    - backend/src/source/file_cursor.rs
    - backend/src/source/rollout_tail.rs
  modified:
    - backend/src/source/rollout_contract.rs
    - backend/src/source/codex_catalog.rs
    - backend/src/source/mod.rs
    - backend/src/store/writer.rs
    - backend/src/app.rs
    - backend/tests/rollout.rs
key-decisions:
  - "Only newline-terminated lines can yield a batch; a partial EOF fragment leaves the durable cursor unchanged."
  - "Physical identity and file size determine whether a stored cursor resumes or rebuilds from logical line zero."
  - "Production Codex startup uses the rollout tail path while the existing generic SourceAdapter path remains available for injected Phase 1 tests."
requirements-completed: [SRC-02, HIST-02]
coverage:
  - id: D1
    description: "Real active JSONL tailer commits one allowlisted session observation through StoreHandle"
    requirement: SRC-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_real_tail_writer_connection"
        status: pass
    human_judgment: false
  - id: D2
    description: "Partial final line does not advance the durable byte cursor"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_real_tail_writer_connection"
        status: pass
    human_judgment: false
  - id: D3
    description: "Active tail remains bounded and clippy-clean"
    verification:
      - kind: other
        ref: "cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 3: Active rollout tail Summary

**Bounded active JSONL tailing with physical cursor recovery and committed catalog handoff**

## Performance

- **Duration:** 12 min
- **Started:** 2026-07-15T01:45:00+08:00
- **Completed:** 2026-07-15T01:58:00+08:00
- **Tasks:** 1
- **Files modified:** 8

## Accomplishments

- Added `JsonlRolloutTailer` and a bounded complete-line reader that preserves partial EOF fragments.
- Added path-independent physical identity checks for append, replacement, and truncate cursor decisions.
- Connected production `CodexCatalogAdapter` active files to `StoreHandleRolloutWriter` and enabled two-second reconcile polling.
- Added a real tail-to-writer integration test covering committed visibility, partial cursor stability, and canary redaction.

## Task Commits

1. **Task 1: 接通 active JSONL tail 与 committed polling** - `8e73fc5` (feat)

## Files Created/Modified

- `backend/src/source/rollout_tail.rs` - Reads complete active lines from the durable cursor.
- `backend/src/source/file_cursor.rs` - Computes private physical identity and resume/rebuild decisions.
- `backend/src/source/rollout_contract.rs` - Adds the real StoreHandle commit sink and enriched cursor metadata.
- `backend/src/source/codex_catalog.rs` - Provides the managed active rollout scan path.
- `backend/src/source/mod.rs` - Adds rollout-capable managed source scanning.
- `backend/src/app.rs` - Schedules periodic reconcile requests.
- `backend/src/store/writer.rs` - Persists cursor progress even for duplicate complete facts.
- `backend/tests/rollout.rs` - Adds real tail/writer coverage.

## Decisions Made

- Unknown or malformed lines are skipped without cursor advancement until a later accepted line provides a safe commit boundary; structured warning accounting remains in the health plan.
- The active tail emits one complete-line event per cycle so its cursor and fact commit remain one atomic writer operation.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 02-04 to add notify wake-up, coalescing, and lifecycle reconciliation over the active tail.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
