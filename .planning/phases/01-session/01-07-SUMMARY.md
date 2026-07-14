---
phase: 01-session
plan: "07"
subsystem: frontend
tags: [react, typescript, vite, catalog, smoke]

requires:
  - phase: 01-session/01-06
    provides: Atomic catalog and delete API
provides:
  - DTO-only catalog client and session directory UI
  - Title and short-ID delete confirmation flow
  - Separate-asset local runner and executable end-to-end smoke
affects: [01-10, 01-11, frontend, scripts]

tech-stack:
  added: []
  patterns: [same-origin relative API, in-memory mutation token, external frontend assets]

key-files:
  created: [frontend/src/model/catalog.ts, frontend/src/api/client.ts, frontend/src/components/SessionList.tsx, frontend/src/components/SessionCard.tsx, frontend/src/components/DeleteSessionDialog.tsx, scripts/run-local]
  modified: [frontend/src/App.tsx, scripts/smoke-e2e]

key-decisions:
  - "Keep the mutation token only inside CatalogClient memory and refresh the full atomic envelope after committed deletion."
  - "Build frontend/dist before starting the locked Cargo binary and pass it as an absolute external static root."

patterns-established:
  - "React consumes only the public catalog DTO and preserves backend ordering and identity decisions."
  - "Delete uses recordId for mutation while the dialog displays displayTitle and shortId for confirmation."

requirements-completed: [SRC-01, HIST-03, PRIV-01, PRIV-02]

coverage:
  - id: D1
    description: "The frontend consumes one atomic safe catalog and deletes only by local record identity"
    requirement: PRIV-01
    verification:
      - kind: other
        ref: "npm --prefix frontend run lint"
        status: pass
      - kind: other
        ref: "npm --prefix frontend run build"
        status: pass
    human_judgment: false
  - id: D2
    description: "The built SPA executes catalog read, delete, refresh, SQLite mutation, and source immutability"
    requirement: SRC-01
    verification:
      - kind: integration
        ref: "scripts/smoke-e2e walking-skeleton"
        status: pass
    human_judgment: false

duration: 14 min
completed: 2026-07-14
status: complete
---

# Phase 01 Plan 07: Catalog UI Walking Skeleton Summary

**The built React app now reads the atomic catalog, confirms safe deletion, refreshes committed state, and passes the real local smoke flow.**

## Performance

- **Duration:** 14 min
- **Completed:** 2026-07-14
- **Tasks:** 3
- **Files modified:** 8

## Accomplishments

- Added allowlist catalog types, same-origin API client, ordered session cards, and title plus short-ID deletion confirmation.
- Added the separate-asset local runner and converted the walking-skeleton script from RED to GREEN.
- Verified SPA assets, API redaction, SQLite deletion, and source path/mtime/byte immutability.

## Task Commits

1. **Tasks 1-3: catalog UI and local smoke flow** - `0a80c62` (feat)

## Decisions Made

- Kept runtime mutation credentials inside the client instance and never persisted them.
- Refetched the complete catalog only after the delete commit returned success.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Connected the configured external static root**
- **Found during:** Task 3 smoke verification
- **Issue:** The backend accepted `CODEX_PROFILER_STATIC_ROOT` but did not serve it, so the real SPA request failed.
- **Fix:** Plan 01-08 composed `ServeDir` at the existing application root while preserving API route ownership.
- **Verification:** `scripts/smoke-e2e walking-skeleton` passes.
- **Committed in:** `bd7a26a`

## Issues Encountered

None.

## Known Stubs

- Scan-state presentation and full visual states remain assigned to plan 01-10.

## User Setup Required

None.

## Next Phase Readiness

- Plan 01-10 can extend the stable catalog UI with complete scan and empty/error states.

## Self-Check: PASSED

- Passed frontend lint/build and the named end-to-end smoke.

---
*Phase: 01-session*
*Completed: 2026-07-14*
