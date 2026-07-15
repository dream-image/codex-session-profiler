---
phase: 07-otlp
plan: "02"
subsystem: otlp-health
tags: [rust, react, otlp, loopback]
requires:
  - phase: 07-01
    provides: current WebSocket event support and completion-based exact intervals
provides:
  - independent OTLP transport and compatibility health
  - safe aggregate compatibility metrics in the API and UI
  - startup auto-enable when Codex already targets the bound local receiver
  - live current-exporter acceptance evidence
affects: [otlp-startup, otlp-health, local-runtime]
tech-stack:
  added: []
  patterns: [transport-and-compatibility axes, exact local config match, evidence-driven activation]
key-files:
  created: []
  modified:
    - backend/src/otlp.rs
    - backend/src/api/handlers.rs
    - backend/src/api/dto.rs
    - backend/src/otlp_config.rs
    - backend/src/app.rs
    - frontend/src/model/catalog.ts
    - frontend/src/components/CatalogStatus.tsx
key-decisions:
  - "Auto-enable OTLP only when the resolved Codex config targets the actual bound loopback endpoint and does not explicitly enable prompt logging."
  - "A matching config yields ready/waiting only; active/compatible still requires real received batches and compatible evidence."
patterns-established:
  - "Transport receipt and exact-evidence compatibility remain independent health facts."
  - "Startup configuration detection never rewrites Codex config unless the existing explicit enable path is used."
requirements-completed: [SRC-03, SRC-04, SRC-05, ANLY-06, LIVE-04, PRIV-01, PRIV-02]
coverage:
  - id: D1
    description: Valid unsupported records update transport health without entering SQLite or claiming compatible evidence
    requirement: SRC-04
    verification:
      - kind: unit
        ref: "cargo test --locked --manifest-path backend/Cargo.toml --all-targets"
        status: pass
      - kind: integration
        ref: "isolated 48768 HTTP unknown and compatible batch smoke"
        status: pass
    human_judgment: false
  - id: D2
    description: Browser renders transport and compatibility as separate backend-driven facts
    requirement: ANLY-06
    verification:
      - kind: automated_ui
        ref: "node scripts/browser-smoke.mjs with Node 20.20.2"
        status: pass
      - kind: other
        ref: "npm --prefix frontend run lint && npm --prefix frontend run build"
        status: pass
    human_judgment: false
  - id: D3
    description: Startup automatically enables a safely configured current loopback receiver without mutating mismatched configs
    requirement: SRC-03
    verification:
      - kind: integration
        ref: "isolated ports 48768-48771 config, privacy, override and HTTP batch checks"
        status: pass
    human_judgment: false
  - id: D4
    description: Current Codex exporter reaches active/compatible health and matched exact OTLP analysis without cross-session contamination
    requirement: SRC-05
    verification:
      - kind: manual_procedural
        ref: "user-provided live profiler screenshot on 2026-07-15"
        status: pass
    human_judgment: false
duration: 35min
completed: 2026-07-15
status: complete
---

# Phase 7 Plan 2: OTLP health and automatic startup summary

**OTLP transport and compatibility are now independent facts, with safe startup auto-enable for an already configured local Codex exporter.**

## Performance

- **Duration:** 35 min
- **Started:** 2026-07-15T08:02:14Z
- **Completed:** 2026-07-15T08:37:00Z
- **Tasks:** 3
- **Files modified:** 7

## Accomplishments

- Split valid OTLP transport accounting from compatible exact-evidence health.
- Exposed total, compatible, unsupported, match and compatibility aggregates without event bodies or arbitrary attributes.
- Auto-enabled the receiver at startup only when the resolved Codex config safely matched the actual bound loopback endpoint.
- Accepted the live UI evidence showing active transport, compatible evidence and matched exact OTLP analysis.

## Task Commits

1. **Task 1: Separate OTLP transport accounting from compatibility health** - `f9c974b` (fix)
2. **Task 2: Render compatibility independently from transport health** - `dbcc8e4` (feat)
3. **Task 3: Confirm the current Desktop exporter end to end** - verified from the user-provided live UI evidence

Additional in-scope startup behavior: `1be6857` (feat)

## Files Created/Modified

- `backend/src/otlp.rs` - Maintains independent health axes and auto-enables an already configured safe receiver.
- `backend/src/api/handlers.rs` - Accounts for valid unsupported batches without dispatching empty evidence.
- `backend/src/api/dto.rs` - Exposes only aggregate OTLP health values.
- `backend/src/otlp_config.rs` - Reads the resolved Codex config and matches the actual local endpoint without mutation.
- `backend/src/app.rs` - Runs configuration detection after binding and before serving ingestion.
- `frontend/src/model/catalog.ts` - Defines the compatibility union and aggregate fields.
- `frontend/src/components/CatalogStatus.tsx` - Renders transport and compatibility separately.

## Decisions Made

- Required exact endpoint equality with the actual listener address; stale, remote or port-shifted endpoints remain disabled.
- Explicit `log_user_prompt = true` prevents automatic enable; manual or environment enable continues to rewrite it safely to false.
- Configuration presence only enables reception and waiting state; received batches and compatible evidence alone advance runtime health.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] Auto-enable a receiver already configured in Codex**
- **Found during:** Task 3 live exporter verification
- **Issue:** A matching Codex exporter could not send the first accepted batch while the receiver still required a manual enable, creating a startup deadlock.
- **Fix:** Inspected the resolved config after binding the actual endpoint and enabled reception only for a safe exact match.
- **Files modified:** `backend/src/otlp_config.rs`, `backend/src/otlp.rs`, `backend/src/app.rs`
- **Verification:** Isolated matching, mismatched, prompt-logging, explicit-override and real HTTP batch runs on ports 48768-48771.
- **Committed in:** `1be6857`

---

**Total deviations:** 1 auto-fixed missing critical startup behavior.
**Impact on plan:** The change removes the first-batch deadlock without weakening loopback, privacy, Host or manual toggle boundaries.

## Issues Encountered

- The default Node 26 runtime did not meet the browser smoke's pinned Node 20.20.2 contract; the browser gate passed with the installed required runtime.
- `scripts/smoke-e2e management` has a pre-existing unrelated assertion for `清空全部（3）`; production UI was changed to `清空全部` by `639bd13`. Walking-skeleton and frontend-behavior smoke passed; the unrelated UI and test were left unchanged and recorded in `deferred-items.md`.

## User Setup Required

None - an existing safe Codex exporter configuration is detected automatically; the manual enable path remains available.

## Next Phase Readiness

Phase 7 is complete. OTLP can wait safely at startup, distinguish incompatible traffic, and activate only from real evidence.

## Self-Check: PASSED

---
*Phase: 07-otlp*
*Completed: 2026-07-15*
