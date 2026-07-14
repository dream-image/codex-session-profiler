---
phase: 02-rollout
plan: "01"
subsystem: testing
tags: [rust, tdd, rollout, privacy]
requires:
  - phase: 01-session
    provides: normalized event, store, and isolated fixture boundaries
provides:
  - Redacted rollout source and commit sink contract
  - Wave 0 active-tail and restart RED tests
affects: [02-02, 02-03, 02-05, rollout ingestion]
tech-stack:
  added: []
  patterns: [allowlisted rollout metadata, bounded source-to-writer seam, redacted fixtures]
key-files:
  created:
    - backend/src/source/rollout_contract.rs
    - backend/tests/rollout.rs
  modified:
    - backend/src/source/mod.rs
    - backend/tests/support/mod.rs
key-decisions:
  - "Wave 0 owns the shared ports and intentional RED contract; dependent implementation plans turn the same behavior tests GREEN."
  - "Test fixtures retain only safe scalar observations and use sensitive canaries only as in-memory privacy probes."
requirements-completed: [SRC-02, HIST-02]
coverage:
  - id: D1
    description: "Shared rollout source, batch, commit sink, and cycle handoff contract"
    requirement: SRC-02
    verification:
      - kind: other
        ref: "cargo test --manifest-path backend/Cargo.toml rollout_tail_complete_line -- --exact"
        status: pass
    human_judgment: false
  - id: D2
    description: "Redacted restart and deduplication behavior contract"
    requirement: HIST-02
    verification:
      - kind: other
        ref: "cargo test --manifest-path backend/Cargo.toml rollout_restart_dedup -- --exact"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 1: Wave 0 rollout contract Summary

**Redacted rollout ports and intentional RED tests for active-tail, partial-line, restart, and privacy boundaries**

## Performance

- **Duration:** 5 min
- **Started:** 2026-07-15T00:00:00Z
- **Completed:** 2026-07-15
- **Tasks:** 1
- **Files modified:** 4

## Accomplishments

- Added shared `RolloutEventSource`, `RolloutCommitSink`, batch, cursor, receipt, and cycle contracts.
- Added isolated rollout fixtures and named RED tests for complete-line and restart/dedup behavior.
- Kept fixture assertions and failure output free of rollout payload, paths, physical identity, and cursor values.

## Task Commits

1. **Task 1: Wave 0 建立活跃 rollout 红测契约** - `5799ed6` (test)

## Files Created/Modified

- `backend/src/source/rollout_contract.rs` - Shared rollout source and commit boundary.
- `backend/src/source/mod.rs` - Exports the rollout contract module.
- `backend/tests/rollout.rs` - Named redacted RED contracts.
- `backend/tests/support/mod.rs` - Rollout fixture, tailer, and commit sink fakes.

## Decisions Made

- Wave 0 intentionally stops at the RED contract; implementation belongs to Plans 02-02, 02-03, and 02-05.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Corrected Cargo exact-test argument syntax**

- **Found during:** Task 1 verification
- **Issue:** The plan commands placed `--exact` before Cargo's test-binary argument separator.
- **Fix:** Updated Phase 2 plan and validation commands to use `-- --exact`.
- **Files modified:** `.planning/phases/02-rollout/02-01-PLAN.md`, `.planning/phases/02-rollout/02-02-PLAN.md`, `.planning/phases/02-rollout/02-03-PLAN.md`, `.planning/phases/02-rollout/02-04-PLAN.md`, `.planning/phases/02-rollout/02-05-PLAN.md`, `.planning/phases/02-rollout/02-06-PLAN.md`, `.planning/phases/02-rollout/02-07-PLAN.md`, `.planning/phases/02-rollout/02-VALIDATION.md`
- **Verification:** Both exact RED commands matched one expected failed test, marker, assertion, and panic without compile errors or sensitive output.
- **Committed in:** Pending plan metadata commit.

**2. [Rule 1 - TDD Boundary] Preserved the intentional Wave 0 RED state**

- **Found during:** Task 1 completion
- **Issue:** The generic TDD loop expects GREEN in one plan, while this Wave 0 plan explicitly delegates implementation to dependent plans.
- **Fix:** Kept the deliberate failure markers and recorded the boundary for the dependent plans.
- **Files modified:** None beyond Task 1.
- **Verification:** The plan's red-gate command passed with the expected test failures.
- **Committed in:** `5799ed6`.

**Total deviations:** 2 auto-fixed (2 Rule 1 boundary/correctness adjustments). **Impact:** No scope expansion; the shared contract remains ready for the planned GREEN implementations.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 02-02 to add the durable normalized-event schema and writer contract while preserving the redacted source boundary.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
