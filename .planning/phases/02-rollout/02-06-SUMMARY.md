---
phase: 02-rollout
plan: "06"
subsystem: testing
tags: [rust, rollout, recovery, fixtures, privacy]
requires:
  - phase: 02-rollout
    provides: active tail, archive replay, cursor recovery, and production writer
provides:
  - Isolated redacted recovery fixture matrix
  - Malformed/unknown/schema-drift/oversized continuation coverage
  - Replacement, truncate, rename, restart, partial-line, and overlap recovery evidence
affects: [02-07, 02-08, 02-09, 02-10]
tech-stack:
  added: []
  patterns: [redacted fixture matrix, production-sink recovery tests, fixed warning labels]
key-files:
  created: []
  modified:
    - backend/tests/rollout.rs
    - backend/tests/support/mod.rs
key-decisions:
  - "Recovery fixtures use temporary source/data trees and assert only counts, canonical revisions, booleans, and safe payload absence."
  - "Warning persistence and health projection remain owned by 02-07; this plan supplies the shared labels and privacy-safe fixture boundary."
requirements-completed: [SRC-02, ANLY-06, HIST-02]
coverage:
  - id: D1
    description: "Malformed, unknown, schema-drift, and oversized lines do not block later safe complete lines"
    requirement: SRC-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_fixture_matrix_invalid_lines_continue"
        status: pass
    human_judgment: false
  - id: D2
    description: "Partial append waits for completion and never advances the committed cursor early"
    requirement: SRC-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_fixture_matrix_invalid_lines_continue"
        status: pass
    human_judgment: false
  - id: D3
    description: "Replacement, truncate, rename, restart, and archive overlap remain deduplicated"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_fixture_matrix_recovery"
        status: pass
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_archive_overlap"
        status: pass
    human_judgment: false
  - id: D4
    description: "Recovery fixtures keep prompt canaries out of persisted safe payloads"
    requirement: ANLY-06
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_fixture_matrix_invalid_lines_continue"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 6: Recovery Fixture Matrix Summary

**Redacted rollout lifecycle fixtures for parser continuation, cursor recovery, and privacy boundaries**

## Performance

- **Duration:** 5 min
- **Started:** 2026-07-15T01:59:00+08:00
- **Completed:** 2026-07-15T02:04:17+08:00
- **Tasks:** 1
- **Files modified:** 2

## Accomplishments

- Added isolated temporary fixtures for malformed, unknown, schema-drift, oversized, valid, and partial JSONL lines.
- Added production-writer tests proving invalid lines do not block safe events and partial data waits for its newline.
- Added recovery coverage for rename, replacement, truncate, restart, and canonical fact deduplication.
- Added fixed warning identifier/label fixtures and kept canaries, paths, cursors, and raw payloads out of assertions and persisted metadata.

## Task Commits

1. **Task 1: 固化恢复与兼容告警 fixture matrix** - `be01381` (test)

## Files Created/Modified

- `backend/tests/support/mod.rs` - Adds isolated recovery fixture helpers, safe session lines, and fixed warning labels.
- `backend/tests/rollout.rs` - Adds invalid-line continuation and filesystem lifecycle recovery contracts.

## Decisions Made

- Kept health/warning persistence out of this fixture-only plan; 02-07 owns structured warning counters, lag, and API projection.
- Reused the real `JsonlRolloutTailer` and `StoreHandleRolloutWriter` in recovery tests so cursor and dedup behavior are exercised at the production seam.

## Deviations from Plan

None - plan executed as written.

## Issues Encountered

- One concurrent full-suite run had a pre-existing walking-skeleton snapshot race; the affected test passed when rerun alone and in a sequential full-suite rerun.

## User Setup Required

None - all fixtures are temporary and local.

## Next Phase Readiness

Ready for 02-07 to add source-health persistence, structured warning counters, lag semantics, partial/offline states, and privacy API coverage.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
