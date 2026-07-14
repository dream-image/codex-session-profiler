---
phase: 02-rollout
plan: "04"
subsystem: source
tags: [rust, notify, fsevents, reconcile, watcher]
requires:
  - phase: 02-rollout
    provides: active rollout tail and periodic reconcile path
provides:
  - Exact notify 8.2.0 dependency and lockfile integration
  - Bounded coalesced filesystem wake-up callback
  - Watcher-owned runtime lifecycle with periodic authoritative reconcile
affects: [02-05, 02-06, 02-07]
tech-stack:
  added: [notify 8.2.0]
  patterns: [callback-only wake-up, bounded coalescing, periodic reconcile authority]
key-files:
  created:
    - backend/src/source/watcher.rs
    - backend/tests/rollout_watcher.rs
  modified:
    - backend/Cargo.toml
    - backend/Cargo.lock
    - backend/src/source/mod.rs
    - backend/src/app.rs
key-decisions:
  - "notify callbacks send only a unit wake-up into a capacity-one channel; parsing, filesystem reconciliation, and SQLite remain outside the callback."
  - "The watcher is optional when the sessions directory is absent, while the two-second periodic reconcile remains active as the source of truth."
requirements-completed: [SRC-02, HIST-02]
coverage:
  - id: D1
    description: "Notify callback wake-up is bounded, coalesced, and payload-free"
    requirement: SRC-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout_watcher.rs#rollout_watcher_callback_wake_only"
        status: pass
    human_judgment: false
  - id: D2
    description: "Append, truncate, rename, remove, and watcher restart converge through reconcile"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout_watcher.rs#rollout_watcher_reconcile_lifecycle"
        status: pass
    human_judgment: false
  - id: D3
    description: "Exact notify dependency, build, and lint gates pass"
    verification:
      - kind: other
        ref: "cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 4: Rollout watcher Summary

**Notify-backed coalesced wake-ups with periodic filesystem reconciliation and managed shutdown**

## Performance

- **Duration:** 8 min
- **Started:** 2026-07-15T02:00:00+08:00
- **Completed:** 2026-07-15T02:08:00+08:00
- **Tasks:** 1
- **Files modified:** 6

## Accomplishments

- Added exact `notify = 8.2.0` dependency and lockfile resolution.
- Added a capacity-one callback wake-up channel that does not carry paths or parse payloads.
- Retained two-second periodic reconcile and attached watcher lifetime to `AppRuntime` shutdown.
- Added lifecycle integration coverage for append, truncate, rename, remove, duplicate notifications, missed notifications, and watcher restart.

## Task Commits

1. **Task 1: 接入 notify 唤醒与权威 reconcile** - `a87d94f` (feat)

## Files Created/Modified

- `backend/src/source/watcher.rs` - Registers recursive notify watching and sends coalesced unit wakes.
- `backend/tests/rollout_watcher.rs` - Verifies callback and lifecycle behavior.
- `backend/src/app.rs` - Owns watcher and selects watcher wakes alongside periodic reconcile.
- `backend/Cargo.toml` - Pins notify 8.2.0.
- `backend/Cargo.lock` - Locks notify and its platform dependencies.

## Decisions Made

- Kept periodic reconcile independent from watcher delivery so dropped or coalesced notifications cannot block convergence.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 02-05 to add archive replay, compressed input, and active/archive logical identity upgrades on the same watcher/reconcile path.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
