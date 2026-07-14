---
phase: 02-rollout
plan: "05"
subsystem: source
tags: [rust, zstd, archive-replay, deduplication, provenance]
requires:
  - phase: 02-rollout
    provides: active rollout tail, durable cursor, watcher/reconcile path
provides:
  - Sequential zstd archive replay through the shared normalized parser
  - Active/archive logical identity reuse with monotonic archived upgrades
  - Production-sink overlap coverage for one logical fact across source files
affects: [02-06, 02-07, 02-08]
tech-stack:
  added: []
  patterns: [sequential archive replay, path-independent identity, monotonic provenance upgrade]
key-files:
  created: []
  modified:
    - backend/src/source/codex_catalog.rs
    - backend/src/store/writer.rs
    - backend/src/projection/session_catalog.rs
    - backend/tests/rollout.rs
    - backend/tests/support/mod.rs
key-decisions:
  - "Compressed archives replay from logical zero and never treat compressed byte offsets as JSONL cursors."
  - "Duplicate archive observations upgrade archived provenance in the fact, cursor, and session projection without creating a second fact."
requirements-completed: [HIST-02]
coverage:
  - id: D1
    description: "Cold .jsonl.zst replay uses the same bounded parser and canonical line identity as active JSONL"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_archive_overlap"
        status: pass
    human_judgment: false
  - id: D2
    description: "Overlapping active/archive observations remain one fact and monotonically upgrade archived state"
    requirement: HIST-02
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_archive_overlap"
        status: pass
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_schema_constraints"
        status: pass
    human_judgment: false
  - id: D3
    description: "Archive replay, targeted regressions, full backend tests, check, and clippy pass"
    verification:
      - kind: other
        ref: "cargo test --manifest-path backend/Cargo.toml --all-targets"
        status: pass
      - kind: other
        ref: "cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings"
        status: pass
    human_judgment: false
---

# Phase 2 Plan 5: Archive replay Summary

**Sequential zstd archive replay with path-independent active/archive deduplication**

## Performance

- **Duration:** 8 min
- **Started:** 2026-07-15T01:51:00+08:00
- **Completed:** 2026-07-15T01:59:31+08:00
- **Tasks:** 1
- **Files modified:** 5

## Accomplishments

- Added a stateful sequential zstd replayer implementing the rollout source contract and preserving the shared complete-line ordinal.
- Included archived candidates in the managed rollout scan while keeping active files on the durable JSONL tailer.
- Made duplicate archive observations upgrade fact, cursor, and catalog archived provenance without duplicating the logical fact.
- Added a real active/archive `.jsonl` plus `.jsonl.zst` fixture using the production store writer.

## Task Commits

1. **Task 1: 实现归档顺序读取与 active/archive 幂等升级** - `6a6b83c` (feat)

## Files Created/Modified

- `backend/src/source/codex_catalog.rs` - Adds sequential zstd replay and managed archive ingestion.
- `backend/src/store/writer.rs` - Adds transactional archived-state upgrade and sticky cursor provenance.
- `backend/src/projection/session_catalog.rs` - Keeps archived projection state monotonic.
- `backend/tests/rollout.rs` - Adds the production-sink archive overlap contract.
- `backend/tests/support/mod.rs` - Adds the compressed overlap fixture.

## Decisions Made

- Kept compressed archive replay independent from the durable JSONL byte cursor; its cursor byte offset remains zero while the logical ordinal advances.
- Reused source session plus event kind plus canonical revision for deduplication across active and archive paths.

## Deviations from Plan

None - plan executed as written.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 02-06 source health and compatibility warnings on the unified active/archive reconcile path.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
