---
phase: 01-session
plan: "13"
subsystem: frontend-management
tags: [react, management, dialogs, smoke]
requires:
  - phase: 01-session/01-12
    provides: Race-safe delete, clear, and restore API semantics
provides:
  - Delete, clear, ignored-session, and restore UI flows
  - Conflict-aware management hook and DTO-only client methods
  - Final management smoke and all-scenarios dispatcher
affects: [phase-01-complete, frontend]
tech-stack:
  added: []
  patterns: [committed refresh after mutation, exact confirmation phrase]
key-files:
  created: [frontend/src/components/ClearSessionsDialog.tsx, frontend/src/components/IgnoredSessionsPanel.tsx]
  modified: [frontend/src/api/client.ts, frontend/src/hooks/useSessionCatalog.ts, frontend/src/App.tsx, frontend/src/App.css, scripts/smoke-e2e]
key-decisions:
  - "Management success refreshes one committed catalog envelope; the UI never reconstructs optimistic records."
  - "Clear requires the exact 清空 phrase and current revision/count, while conflicts clear input and require re-confirmation."
patterns-established:
  - "Ignored records expose only safe short ID/time and restore by local ignoredId."
requirements-completed: [SRC-01, HIST-03, PRIV-01, PRIV-02]
coverage:
  - id: D10
    description: "Delete, clear, and restore interactions use safe local IDs and committed refreshes."
    requirement: HIST-03
    verification: management smoke
    status: pass
  - id: D11
    description: "Final CatalogView renders management controls without unsafe source fields."
    requirement: PRIV-01
    verification: management smoke SSR
    status: pass
---

# Phase 01 Plan 13: Management UI and Final Smoke

## Performance

- **Duration:** 15 min
- **Tasks:** 3
- **Files modified:** 8

## Accomplishments

- Connected delete, clear, and restore client methods to single-flight hook state and committed refreshes.
- Added exact-phrase clear confirmation, delete dialog, ignored-session panel, and safe restore controls.
- Added management SSR/smoke coverage and the literal `all` dispatcher.

## Verification

- Phase final gate passed: backend full suite, frontend lint/build, `scripts/smoke-e2e all`, and diff checks.
- Backend final suite: 32 tests passed; all three smoke scenarios passed.

## Task Commits

1. **Tasks 1-3: management catalog UI** - `e40eaaf`

## Next Phase Readiness

- Phase 1 is complete. The atomic catalog, privacy, loopback, and management boundaries are ready for later rollout and timing analysis phases.
