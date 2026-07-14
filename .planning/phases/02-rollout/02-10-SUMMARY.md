---
phase: 02-rollout
plan: "10"
subsystem: smoke
tags: [browser, cdp, smoke, privacy, rollout]
requires:
  - phase: 02-rollout
    provides: health UI, stable recordId selection, and polling retention
provides:
  - Real Chromium CDP browser smoke
  - Safe health fixture coverage for selection and recovery
  - Updated backend/frontend smoke contracts for health DTOs
affects: [phase-02-complete, phase-03]
tech-stack:
  added: []
  patterns: [built-in Node CDP client, isolated safe DTO fixture]
key-files:
  created:
    - scripts/browser-smoke.mjs
  modified:
    - scripts/smoke-e2e
requirements-completed: [LIVE-01, SRC-04, ANLY-06]
coverage:
  - id: S1
    description: "A real browser executes click, Enter, and Space selection events through the React callback chain."
    requirement: LIVE-01
    verification:
      - kind: browser
        ref: "scripts/browser-smoke.mjs"
        status: pass
  - id: S2
    description: "The browser retains selected recordId through collecting, active, idle, completed, partial, offline, polling failure, and recovery fixtures."
    requirement: LIVE-01
    verification:
      - kind: browser
        ref: "scripts/browser-smoke.mjs"
        status: pass
  - id: S3
    description: "Loopback backend smoke and browser DOM smoke reject source internals and preserve exact local-only/privacy copy."
    requirement: ANLY-06
    verification:
      - kind: smoke
        ref: "scripts/smoke-e2e all"
        status: pass
---

# Phase 2 Plan 10: Browser Smoke Summary

## Accomplishments

- Added a Node 20.20.2 built-in-module CDP client that loads the Vite preview in real Chrome.
- Added safe DTO fixture polling for click, Enter, Space, recordId retention, failure alert, and recovery.
- Covered all six health states and the three exact unknown-lag messages.
- Updated existing smoke fixtures and backend response allowlists for rollout/session health.
- Kept backend loopback and privacy assertions in the existing smoke dispatcher.

## Task Commits

1. **Task 1: realtime selection and failure-retention smoke** - `2245746` (test)

## Verification

- `npm --prefix frontend run lint`
- `npm --prefix frontend run build`
- Node 20.20.2 built-in module preflight
- `node scripts/browser-smoke.mjs`
- `scripts/smoke-e2e all`

Browser output:

- `click: PASS`
- `Enter: PASS`
- `Space: PASS`
- `recordId retention: PASS`
- `recovery: PASS`

## Deviations

None.

## Next Phase Readiness

Phase 2 implementation and smoke coverage are complete. The project is ready for a Phase 2 full gate and milestone audit before Phase 3 planning.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
