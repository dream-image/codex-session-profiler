---
phase: 06-otlp
plan: "02"
subsystem: otlp-projection
tags: [rust, otlp, sqlite, correlation]
requires:
  - phase: 06-01
    provides: reachable loopback OTLP endpoint
provides:
  - current Codex OTLP event and attribute allowlist
  - exact API/tool duration projection
  - current-only OTLP evidence schema
affects: [06-03]
tech-stack:
  added: []
  patterns: [current-event allowlist, explicit identity correlation]
key-files:
  created:
    - backend/migrations/0006_current_otlp_events.sql
  modified:
    - backend/src/otlp.rs
    - backend/src/store/writer.rs
    - backend/src/analysis.rs
key-decisions:
  - "Only codex.api_request, codex.sse_event, and codex.tool_result are accepted from the current exporter."
  - "Only API request and tool result durations become exact analysis segments."
patterns-established:
  - "Boolean success is normalized to fixed success/failure values before persistence."
requirements-completed: [SRC-05, PRIV-02]
coverage:
  - id: D1
    description: Current Codex event fields decode without retaining telemetry bodies
    requirement: PRIV-02
    verification:
      - kind: unit
        ref: "backend/src/otlp.rs#decode_keeps_allowlisted_metadata_only"
        status: pass
    human_judgment: false
  - id: D2
    description: API and tool durations become matched exact analysis segments
    requirement: SRC-05
    verification:
      - kind: integration
        ref: "manual OTLP JSON: 42 ms API and 84 ms tool segments returned as exact/otlp"
        status: pass
    human_judgment: false
  - id: D3
    description: Cross-session OTLP remains unmatched and does not change the target analysis
    requirement: SRC-05
    verification:
      - kind: integration
        ref: "manual OTLP JSON: alternate conversation UUID increased unmatched and preserved segment count"
        status: pass
    human_judgment: false
duration: 5min
completed: 2026-07-15
status: complete
---

# Phase 6 Plan 2: Current Codex OTLP events summary

**Current Codex API, SSE, and tool-result logs now project safe metadata into correctly matched exact analysis intervals.**

## Performance

- **Duration:** 5 min
- **Started:** 2026-07-15T02:38:21Z
- **Completed:** 2026-07-15T02:43:32Z
- **Tasks:** 4
- **Files modified:** 4

## Accomplishments

- Replaced legacy OTLP event/attribute aliases with the current Codex exporter contract.
- Added safe `tool_name`, `call_id`, `duration_ms`, and boolean `success` projection.
- Rebuilt OTLP evidence storage around current event names and removed historical OTLP evidence.
- Verified exact duration matching and cross-session isolation through the running HTTP service.

## Task Commits

1. **Ingest current Codex OTLP events** - `e6d77b8`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] Rebuilt the OTLP event constraint**
- **Found during:** Event allowlist update
- **Issue:** The existing SQLite CHECK constraint rejected `codex.sse_event` and retained legacy event names.
- **Fix:** Added a migration that drops historical OTLP evidence and recreates the table with the current event set.
- **Verification:** Full backend suite and real JSON ingestion passed.
- **Committed in:** `e6d77b8`

## Issues Encountered

None.

## User Setup Required

None beyond the configuration shown by the panel.

## Next Phase Readiness

Ready for 06-03 UI status and end-to-end visibility closure.

## Self-Check: PASSED
