---
phase: 01-session
plan: "03"
subsystem: testing
tags: [rust, integration-testing, sqlite, privacy, bash]

requires:
  - phase: 01-session/01-01
    provides: Cargo-generated backend and locked Rust graph
  - phase: 01-session/01-02
    provides: Audited React/Vite scaffold and product shell
provides:
  - Runtime-only synthetic Codex source and app-data fixtures
  - Black-box source-to-SQLite-to-atomic-API RED contracts
  - Executable local UI/API/management smoke RED scenario
affects: [01-04, 01-05, 01-06, 01-07, 01-13]

tech-stack:
  added: []
  patterns: [black-box binary contract, runtime synthetic canaries, marker-validated intentional RED]

key-files:
  created: [backend/tests/support/mod.rs, backend/tests/walking_skeleton.rs, scripts/smoke-e2e]
  modified: []

key-decisions:
  - "Use only regular runtime-generated source files; startup ordering remains owned by the injected-adapter app test in 01-06."
  - "Derive mutation Host and Origin from the runtime listener URL and require token, JSON content type, and exact empty-object body."
  - "Compare resolved CODEX_HOME against the canonical physical fixture root so macOS path aliases cannot create a false GREEN failure."

patterns-established:
  - "Synthetic fixture boundary: source identity, explicit title, and short prompt canary are generated only under isolated temporary roots."
  - "Intentional RED boundary: missing product behavior is accepted only when the executable contract emits EXPECTED_MISSING_PHASE1_ROUTE."

requirements-completed: [SRC-01, HIST-03, PRIV-01, PRIV-02]

coverage:
  - id: D1
    description: "Runtime synthetic fixture harness with privacy canary and path, mtime, and byte immutability snapshots"
    requirement: PRIV-01
    verification:
      - kind: integration
        ref: "cargo test --manifest-path backend/Cargo.toml --test walking_skeleton -- --list plus exact RED marker gate"
        status: pass
    human_judgment: false
  - id: D2
    description: "Black-box source-to-SQLite-to-atomic-catalog executable RED contract"
    requirement: SRC-01
    verification:
      - kind: integration
        ref: "cargo test --manifest-path backend/Cargo.toml --test walking_skeleton catalog_api_source_to_sqlite_snapshot_is_safe -- --exact --test-threads=1 wrapped by the expected-RED gate"
        status: pass
    human_judgment: false
  - id: D3
    description: "Executable local UI, catalog, DELETE, SQLite, and source-immutability smoke RED scenario"
    requirement: HIST-03
    verification:
      - kind: e2e
        ref: "scripts/smoke-e2e list and scripts/smoke-e2e walking-skeleton wrapped by the expected-RED gate"
        status: pass
    human_judgment: false
  - id: D4
    description: "Loopback-derived mutation authority with runtime token, JSON content type, and exact empty-object body"
    requirement: PRIV-02
    verification:
      - kind: integration
        ref: "static contract checks for Host, Origin, X-Codex-Profiler-Token, Content-Type, and exact {} body"
        status: pass
    human_judgment: false

duration: 14 min
completed: 2026-07-14
status: complete
---

# Phase 01 Plan 03: Walking-Skeleton RED Contracts Summary

**Executable Rust and shell contracts now pin the safe source-to-SQLite-to-API path while failing solely on the intentionally absent Phase 1 route**

## Performance

- **Duration:** 14 min
- **Started:** 2026-07-14T12:06:28Z
- **Completed:** 2026-07-14T12:20:21Z
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments

- Added runtime-only synthetic CODEX_HOME and app-data fixtures with explicit-title provenance, a sub-120-character prompt canary, full internal source identity, and source-tree immutability snapshots.
- Added exact black-box Rust contracts for atomic catalog safety, real SQLite fact/projection reads, committed DELETE behavior, redacted public/diagnostic sinks, and immutable Codex source files.
- Added an executable `walking-skeleton` smoke dispatcher with isolated roots, bounded readiness, no-op browser opening, exact loopback mutation headers/body, process cleanup, database assertions, and a single intentional RED marker.

## Task Commits

1. **Task 1: 固定 source→SQLite→atomic API RED contract** - `abebf65` (test)
2. **Task 2: 固定 local UI 与 management RED smoke** - `edee627` (test)

Additional corrective commit: `c41082c` (fix)

## Files Created/Modified

- `backend/tests/support/mod.rs` - Synthetic source/data fixtures, immutable source snapshots, binary process harness, and minimal HTTP client.
- `backend/tests/walking_skeleton.rs` - Exact catalog and DELETE black-box contracts with API, SQLite, privacy, and source-integrity assertions.
- `scripts/smoke-e2e` - Executable scenario dispatcher and isolated local UI/API/management smoke contract.

## Decisions Made

- Kept startup ordering out of filesystem tricks; plan 01-06 owns the product-level injected adapter barrier.
- Made the listener-derived URL the sole authority for mutation Host and Origin values.
- Canonicalized the expected existing CODEX_HOME root before comparing it with the public resolved path.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Canonicalized synthetic source-root expectations**
- **Found during:** Plan-wide verification
- **Issue:** On macOS, a temporary root may be addressed through `/var` while filesystem canonicalization resolves it through `/private/var`, which would make the future GREEN contract fail despite referring to the same directory.
- **Fix:** Compare the Rust and smoke API contracts against the physical canonical fixture root while still launching the binary with the isolated original CODEX_HOME value.
- **Files modified:** `backend/tests/walking_skeleton.rs`, `scripts/smoke-e2e`
- **Verification:** Both expected-RED gates still complete in under 30 seconds with only `EXPECTED_MISSING_PHASE1_ROUTE` as the contract failure marker.
- **Committed in:** `c41082c`

**2. [Rule 3 - Blocking] Corrected sequential progress after the state updater no-op**
- **Found during:** Plan close-out
- **Issue:** The progress updater reported 23% but left the rendered progress at 15% and regenerated the frontmatter percentage as 0%.
- **Fix:** Set both stored progress representations to the updater's computed 3/13 value while preserving the SDK-updated completed-plan count.
- **Files modified:** `.planning/STATE.md`
- **Verification:** STATE now records three completed plans and 23% in both frontmatter and rendered progress.
- **Committed in:** Final plan metadata commit

---

**Total deviations:** 2 auto-fixed (1 bug, 1 blocking issue)
**Impact on plan:** Both corrections preserve the intended RED behavior and accurate sequential planning state without changing product scope.

## Issues Encountered

None.

## Known Stubs

- The generated backend still lacks `/api/v1/catalog`, so both executable contracts intentionally fail with `EXPECTED_MISSING_PHASE1_ROUTE`; plan 01-06 supplies the GREEN product route and source-to-SQLite pipeline.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Plans 01-04 and 01-05 can implement the typed privacy/source and store/projection boundaries against fixed executable contracts.
- Plan 01-06 owns the transition from the intentional missing-route RED state to real source-to-SQLite-to-API GREEN behavior.

## Self-Check: PASSED

- Confirmed all three created artifacts exist and `scripts/smoke-e2e` is executable.
- Confirmed task commits `abebf65`, `edee627`, and corrective commit `c41082c` exist.
- Re-ran both Rust exact RED contracts, the executable smoke RED gate, format/syntax checks, all task acceptance criteria, and coverage classification successfully.

---
*Phase: 01-session*
*Completed: 2026-07-14*
