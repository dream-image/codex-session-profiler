---
phase: 07-otlp
plan: "01"
subsystem: otlp-projection
tags: [rust, sqlite, otlp, websocket]
requires:
  - phase: 06-otlp
    provides: loopback OTLP receiver, deterministic correlation, exact-stage projection
provides:
  - lossless OTLP event-constraint expansion for current WebSocket telemetry
  - strict boolean and lowercase-string success normalization
  - completion-timestamp exact interval projection
affects: [07-02, otlp-health, analysis]
tech-stack:
  added: []
  patterns: [three-layer event allowlist, completion-minus-duration intervals, lossless SQLite table replacement]
key-files:
  created:
    - backend/migrations/0009_expand_otlp_events.sql
  modified:
    - backend/src/otlp.rs
    - backend/src/store/writer.rs
    - backend/src/analysis.rs
key-decisions:
  - "Preserve historical OTLP evidence while widening the decoder, writer, and SQLite event contract together."
  - "Treat occurred_at_ms as the upstream completion timestamp and derive exact starts with checked subtraction."
  - "Accept only booleans and exact lowercase true/false strings for success normalization."
patterns-established:
  - "OTLP event additions update decoder, writer validation, and SQLite CHECK in lockstep."
  - "Duration evidence is stored at its completion point and projected backward without rewriting persisted timestamps."
requirements-completed: [SRC-03, SRC-05, ANLY-02, ANLY-03, LIVE-04, PRIV-01, PRIV-02]
coverage:
  - id: D1
    description: Historical OTLP evidence survives the expanded current-event constraint and strict success values normalize safely
    requirement: SRC-05
    verification:
      - kind: integration
        ref: "temporary SQLite migrations 0001-0009 with pre/post row, NULL status, and schema checks"
        status: pass
      - kind: unit
        ref: "cargo test --locked --manifest-path backend/Cargo.toml otlp"
        status: pass
    human_judgment: false
  - id: D2
    description: Exact OTLP intervals end at occurrence time, begin one duration earlier, and remain mutually exclusive
    requirement: ANLY-03
    verification:
      - kind: unit
        ref: "backend/src/analysis.rs#exact_overlapping_intervals_are_exclusive"
        status: pass
      - kind: other
        ref: "cargo check --locked --manifest-path backend/Cargo.toml --all-targets"
        status: pass
    human_judgment: false
  - id: D3
    description: Current Codex WebSocket requests can cross all three allowlist layers and project as exact API evidence
    requirement: SRC-03
    verification:
      - kind: other
        ref: "cargo clippy --locked --manifest-path backend/Cargo.toml --all-targets -- -D warnings"
        status: pass
    human_judgment: true
    rationale: "A live Codex Desktop exporter turn is required to confirm current WebSocket evidence is received and uniquely matched at runtime."
duration: 3min
completed: 2026-07-15
status: complete
---

# Phase 7 Plan 1: OTLP protocol and interval repair summary

**Current WebSocket request telemetry now passes a lossless OTLP contract and projects exact API/tool intervals backward from completion timestamps.**

## Performance

- **Duration:** 3 min
- **Started:** 2026-07-15T07:54:09Z
- **Completed:** 2026-07-15T07:56:46Z
- **Tasks:** 2
- **Files modified:** 4

## Accomplishments

- Expanded the OTLP evidence constraint without deleting historical rows or rewriting NULL status values.
- Accepted current `codex.websocket_request` evidence at decoder, writer, and analysis boundaries.
- Corrected exact interval placement to `[occurred_at_ms - duration_ms, occurred_at_ms]` with checked arithmetic.

## Task Commits

1. **Task 1: Expand the current OTLP event contract without data loss** - `231244f` (fix)
2. **Task 2: Project exact duration backward from the completion timestamp** - `d1045e1` (fix)

## Files Created/Modified

- `backend/migrations/0009_expand_otlp_events.sql` - Preserves all evidence while expanding the event constraint.
- `backend/src/otlp.rs` - Accepts WebSocket requests and strict lowercase string success values.
- `backend/src/store/writer.rs` - Keeps persistence validation aligned with the receiver.
- `backend/src/analysis.rs` - Projects completion-based exact intervals and classifies WebSocket requests as API work.

## Decisions Made

- Kept persisted occurrence timestamps unchanged and derived exact starts only in analysis projection.
- Preserved source-session-first unique correlation and the existing privacy allowlist.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 07-02 compatibility health accounting, UI visibility, and live exporter acceptance.

## Self-Check: PASSED

---
*Phase: 07-otlp*
*Completed: 2026-07-15*
