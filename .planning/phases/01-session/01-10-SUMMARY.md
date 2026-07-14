---
phase: 01-session
plan: "10"
subsystem: frontend
tags: [react, polling, catalog, privacy]
requires:
  - phase: 01-session/01-09
    provides: Atomic catalog envelope with server instance and revision
provides:
  - Single-envelope catalog polling lifecycle
  - Progress, partial, and terminal empty-state UI
  - Deterministic frontend behavior and SSR composition smoke
affects: [01-12, frontend, catalog]
tech-stack:
  added: []
  patterns: [500ms non-terminal polling, immutable snapshot identity]
key-files:
  created: [frontend/src/hooks/catalogPolling.ts, frontend/src/hooks/useSessionCatalog.ts, frontend/src/components/CatalogStatus.tsx, frontend/src/components/CatalogEmptyState.tsx, frontend/src/model/catalogPresentation.ts]
  modified: [frontend/src/App.tsx, frontend/src/App.css, frontend/src/api/client.ts, scripts/smoke-e2e]
key-decisions:
  - "Use (serverInstanceId, revision) as the only client snapshot identity."
  - "Stop polling on terminal state, stop, or abort and retain committed partial sessions."
patterns-established:
  - "React adapts a framework-free controller; it does not join revisions or sort sessions."
requirements-completed: [SRC-01, PRIV-01]
coverage:
  - id: D4
    description: "Non-terminal progress and partial sessions are rendered from one atomic envelope."
    requirement: SRC-01
    verification: frontend-behavior
    status: pass
  - id: D5
    description: "All four terminal empty states and mutation token replacement are covered."
    requirement: PRIV-01
    verification: frontend-behavior
    status: pass
---

# Phase 01 Plan 10: Atomic Catalog Polling UI

## Performance

- **Duration:** 10 min
- **Tasks:** 3
- **Files modified:** 12

## Accomplishments

- Added atomic catalog polling with fixed 500ms non-terminal cadence and cleanup.
- Added progress, partial-session, safe card, and four terminal-state presentation components.
- Added `frontend-behavior` smoke covering controller lifecycle, request contract, and Vite/React composition.

## Verification

- Frontend lint and build passed.
- `scripts/smoke-e2e frontend-behavior` passed.
- `git diff --check` and shell syntax checks passed.

## Task Commits

1. **Tasks 1-3: atomic catalog polling UI** - `d62f135`

## Next Phase Readiness

- Plan 01-12 can add destructive management on the stable atomic catalog and security boundaries.
