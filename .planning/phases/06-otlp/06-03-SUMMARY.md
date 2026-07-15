---
phase: 06-otlp
plan: "03"
subsystem: otlp-ui
tags: [react, otlp, polling, timeline]
requires:
  - phase: 06-02
    provides: current Codex OTLP evidence and exact analysis segments
provides:
  - visible OTLP receiver and correlation health
  - exact OTLP evidence summary in selected Session analysis
  - automatic analysis refresh after late OTLP evidence
affects: []
tech-stack:
  added: []
  patterns: [continuous catalog revision polling, selected-card analysis placement]
key-files:
  created: []
  modified:
    - frontend/src/components/CatalogStatus.tsx
    - frontend/src/components/SessionAnalysisPanel.tsx
    - frontend/src/components/SessionList.tsx
    - frontend/src/hooks/catalogPolling.ts
    - frontend/src/hooks/useSessionCatalog.ts
    - scripts/browser-smoke.mjs
    - scripts/smoke-e2e
key-decisions:
  - "Catalog revision polling continues after rollout reaches a terminal state so late OTLP evidence refreshes the selected analysis."
  - "The browser receives only aggregate OTLP health and projected exact segments, never raw telemetry attributes."
patterns-established:
  - "Selected Session analysis is rendered directly below its card."
requirements-completed: [SRC-03, SRC-05, LIVE-01]
coverage:
  - id: D1
    description: OTLP endpoint, counters, rejection state, and recent receipt are visible
    requirement: SRC-03
    verification:
      - kind: browser
        ref: "node scripts/browser-smoke.mjs"
        status: pass
    human_judgment: false
  - id: D2
    description: Selected Session displays exact OTLP segment count and duration
    requirement: SRC-05
    verification:
      - kind: browser
        ref: "node scripts/browser-smoke.mjs"
        status: pass
    human_judgment: false
  - id: D3
    description: Late OTLP revisions continue refreshing after terminal rollout state
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "scripts/smoke-e2e all"
        status: pass
    human_judgment: false
duration: 5min
completed: 2026-07-15
status: complete
---

# Phase 6 Plan 3: OTLP visible closure summary

**OTLP receiver health and exact matched evidence are now visible inside the selected Session flow and refresh without a page reload.**

## Performance

- **Duration:** 5 min
- **Started:** 2026-07-15T02:47:10Z
- **Completed:** 2026-07-15T02:48:01Z
- **Tasks:** 4
- **Files modified:** 8

## Accomplishments

- Displayed receiver counters, rejected batches, endpoint, last receipt, and batch lag.
- Rendered exact OTLP segment count and duration directly below the selected Session card.
- Kept catalog revisions and selected analysis live after rollout scanning completes.
- Extended browser and end-to-end smoke coverage for the OTLP closure.

## Task Commits

1. **Keep selected analysis live** - `498117e`
2. **Expose exact OTLP evidence status** - `0ad2bba`
3. **Cover OTLP visibility** - `155fc3f`
4. **Keep terminal polling contract live** - `6159915`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Updated the terminal polling smoke contract**
- **Found during:** Full quality gate
- **Issue:** The old smoke expected polling to stop after rollout completion, preventing late OTLP evidence refresh.
- **Fix:** Kept one scheduled catalog poll after terminal rollout state and updated the assertion.
- **Verification:** `scripts/smoke-e2e all` passed.
- **Committed in:** `6159915`

## Issues Encountered

None.

## User Setup Required

Use the `~/.codex/config.toml` block shown in the panel and restart Codex Desktop.

## Next Phase Readiness

Phase 6 implementation and automated verification are complete.

## Self-Check: PASSED
