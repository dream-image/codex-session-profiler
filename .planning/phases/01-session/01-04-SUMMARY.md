---
phase: 01-session
plan: "04"
subsystem: domain
tags: [rust, privacy, typed-identity, source-adapter, sqlx, tokio]

requires:
  - phase: 01-session/01-01
    provides: Cargo-generated backend and audited Rust dependency graph
  - phase: 01-session/01-03
    provides: Synthetic privacy canaries and source-to-storage RED contracts
provides:
  - Provenance-only SafeTitle and redacted SQL-bindable SourceSessionId
  - Versioned NormalizedEvent and closed generation-aware scan domain
  - Object-safe SourceAdapter, typed SafeEventSink, and single-owner CatalogScanHandle
  - Read-only plain Codex catalog adapter that discards content payloads before await
affects: [01-05, 01-06, 01-08, privacy, source]

tech-stack:
  added: []
  patterns: [provenance-specific constructor, redacted typed identity, privacy before concurrency, typed channel boundary]

key-files:
  created: [backend/src/lib.rs, backend/src/domain/mod.rs, backend/src/domain/normalized_event.rs, backend/src/domain/session.rs, backend/src/privacy/mod.rs, backend/src/source/mod.rs, backend/src/source/codex_catalog.rs]
  modified: []

key-decisions:
  - "Represent SourceSessionId with a hyphenated UUID wrapper so SQLite binding remains TEXT while Debug is redacted and Display/Serialize remain absent."
  - "Collect and project raw Codex bytes synchronously into NormalizedEvent before any SafeEventSink await."

patterns-established:
  - "Title provenance: only SafeTitle::from_session_index_thread_name can accept content-like text."
  - "Source ownership: codex_catalog.rs owns raw DTOs and read-only parsing; source/mod.rs owns only typed ports."

requirements-completed: [SRC-01, PRIV-01]

coverage:
  - id: D1
    description: "Provenance-only titles, closed safe session models, and redacted SQL-bindable source identity"
    requirement: PRIV-01
    verification:
      - kind: unit
        ref: "privacy::tests::safe_title_accepts_explicit_thread_name"
        status: pass
      - kind: unit
        ref: "privacy::tests::safe_title_rejects_untrusted_content"
        status: pass
      - kind: unit
        ref: "privacy::tests::source_session_id_debug_is_redacted"
        status: pass
    human_judgment: false
  - id: D2
    description: "Typed source/scan ports and a read-only Codex adapter that emits only versioned safe events"
    requirement: SRC-01
    verification:
      - kind: unit
        ref: "source::codex_catalog::tests::adapter_emits_only_normalized_events"
        status: pass
      - kind: unit
        ref: "source::codex_catalog::tests::adapter_ignores_content_payloads"
        status: pass
      - kind: other
        ref: "cargo clippy --manifest-path backend/Cargo.toml --lib -- -D warnings"
        status: pass
    human_judgment: false

duration: 10 min
completed: 2026-07-14
status: complete
---

# Phase 01 Plan 04: Typed Privacy and Source Boundary Summary

**Typed identity, provenance-only titles, and a read-only Codex adapter now make raw content unrepresentable beyond the synchronous source boundary**

## Performance

- **Duration:** 10 min
- **Started:** 2026-07-14T12:26:21Z
- **Completed:** 2026-07-14T12:36:17Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- Added `SafeTitle`, redacted `SourceSessionId`, versioned normalized events, safe session records, and the exact eight-state generation-aware scan model.
- Added an object-safe source port, typed event sink, cloneable scan handle, and single scanner-owner task.
- Added a read-only plain rollout adapter that accepts titles only from `session_index.thread_name` and ignores user-message content before any async send.

## Task Commits

1. **Task 1 RED: typed identity and title privacy contracts** - `7d65ce9` (test)
2. **Task 1 GREEN: provenance-only SafeTitle implementation** - `6384182` (feat)
3. **Task 2 RED: safe source adapter and scan port contracts** - `0b4a6d3` (test)
4. **Task 2 GREEN: read-only Codex catalog adapter** - `36bf288` (feat)
5. **Plan verification correction: SQL text identity binding** - `0071ad9` (fix)

## Files Created/Modified

- `backend/src/lib.rs` - Declares the domain, privacy, and source module roots.
- `backend/src/domain/mod.rs` - Declaration-only domain root.
- `backend/src/domain/normalized_event.rs` - Typed internal source identity and versioned safe event envelope.
- `backend/src/domain/session.rs` - Safe catalog records, fallback title, scan generation, progress, reason, and state contracts.
- `backend/src/privacy/mod.rs` - Provenance-specific title normalization and privacy unit tests.
- `backend/src/source/mod.rs` - Object-safe adapter, typed sink, scan handle, and scanner-owner port.
- `backend/src/source/codex_catalog.rs` - Private raw DTOs and synchronous read-only projection into normalized events.

## Decisions Made

- Bound `SourceSessionId` to SQLite as hyphenated text so the internal newtype remains compatible with the existing text schema contract without gaining `Display` or serialization.
- Kept all raw line buffers, index DTOs, and rollout DTOs inside a synchronous collection step; only `NormalizedEvent` values survive to the async sink loop.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Corrected SourceSessionId SQLite representation**
- **Found during:** Plan-wide verification
- **Issue:** SQLx encodes a transparent `Uuid` wrapper as BLOB, while the existing walking-skeleton contract and planned schema compare source identity as text.
- **Fix:** Wrapped `uuid::fmt::Hyphenated` instead, preserving equality/hash and transparent SQL binding while retaining redacted `Debug` and no `Display`/`Serialize` implementation.
- **Files modified:** `backend/src/domain/normalized_event.rs`, `backend/src/privacy/mod.rs`
- **Verification:** The exact redaction test now round-trips the typed identity through SQLite as the canonical hyphenated text value.
- **Committed in:** `0071ad9`

**2. [Rule 3 - Blocking] Corrected sequential progress after state updater drift**
- **Found during:** Plan close-out
- **Issue:** The registered progress updater reported 4/13 and 31% but regenerated the nested frontmatter percentage as 0 and left the rendered progress at 23%.
- **Fix:** Used the registered state handler to update the rendered progress, then corrected only the nested percentage after the registered patch handler confirmed it could not address that field.
- **Files modified:** `.planning/STATE.md`
- **Verification:** STATE now records four completed plans and 31% in both progress representations; ROADMAP records 4/13 and checks off 01-04.
- **Committed in:** Final plan metadata commit

---

**Total deviations:** 2 auto-fixed (1 bug, 1 blocking issue)
**Impact on plan:** The corrections preserve the planned typed/privacy boundary, prevent a later source-to-SQLite integration mismatch, and keep sequential tracking internally consistent.

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- The writer and projection plan can consume SQL-bindable `SourceSessionId`, `NormalizedEvent`, and the closed scan contracts directly.
- Plan 01-08 can extend discovery and generation behavior behind the existing source ports without moving raw parsing into `mod.rs` or weakening title provenance.

## Self-Check: PASSED

- Confirmed all seven plan files and the summary exist.
- Confirmed all five task/correction commits exist.
- Re-ran every exact libtest, static acceptance check, Clippy, diff validation, and coverage classification successfully.

---
*Phase: 01-session*
*Completed: 2026-07-14*
