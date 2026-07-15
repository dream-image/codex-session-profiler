---
phase: 07-otlp
verified: 2026-07-15T08:43:12Z
status: passed
score: 9/9 must-haves verified
behavior_unverified: 0
overrides_applied: 0
---

# Phase 7: OTLP protocol compatibility, exact intervals, and health verification

**Phase Goal:** Current Codex Desktop OTLP data is correctly received, associated, and projected, and transport receipt is distinguishable from compatible exact evidence.
**Verified:** 2026-07-15T08:43:12Z
**Status:** passed
**Re-verification:** No — initial verification

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | Current `codex.websocket_request` and `codex.tool_result` evidence becomes API/tool exact evidence when identity is unique, while legacy events remain accepted. | ✓ VERIFIED | Decoder, writer, SQLite CHECK, and analysis classification all contain the same event set; `backend/src/otlp.rs:533-537`, `backend/src/store/writer.rs:622-641`, `backend/migrations/0009_expand_otlp_events.sql:10-15`, `backend/src/analysis.rs:385-389`. Live acceptance shows compatible matched evidence and exact OTLP analysis. |
| 2 | Duration evidence is projected strictly as `[occurred_at_ms - duration_ms, occurred_at_ms]` and remains wall-clock exclusive. | ✓ VERIFIED | `backend/src/analysis.rs:353-373` uses checked conversion/subtraction and rejects non-positive intervals. The named overlap test passed and still totals 80 ms exclusively. |
| 3 | Boolean and exact lowercase string `success` values normalize safely; arbitrary success strings do not become booleans. | ✓ VERIFIED | `backend/src/otlp.rs:517-531` accepts only protobuf bool or exact `true`/`false`. The isolated uppercase `TRUE` smoke preserved NULL; current exporter evidence persisted fixed status. |
| 4 | The event constraint expands without losing historical evidence or rewriting legacy NULL status. | ✓ VERIFIED | Verifier-created temporary database migrated 0001-0009 with `before=1`, `after=1`, `null_status=1`, both indexes present, and WebSocket CHECK present. |
| 5 | Valid unsupported-only batches update transport totals but cannot claim compatible exact evidence or enter SQLite. | ✓ VERIFIED | Decoder maintains `total = compatible + unsupported`; handler skips writer dispatch for empty evidence; compatibility is derived independently in `OtlpState`. Isolated HTTP smoke passed with active/no-compatible-evidence, 1 unsupported record, and zero evidence rows. |
| 6 | Matched, unmatched, and ambiguous evidence stays isolated by exact source identity. | ✓ VERIFIED | `correlate_otlp` queries source session plus available turn/item identity and only accepts exactly one record; unmatched/ambiguous rows carry no target record ID. Existing cross-session and late-match tests passed in the 50-test backend gate. |
| 7 | Startup auto-enables only when resolved Codex config safely targets the actual bound loopback `/v1/logs`; mismatches and prompt logging do not enable or mutate config. | ✓ VERIFIED | `backend/src/app.rs:136-155` binds first and passes the actual endpoint; `backend/src/otlp_config.rs:85-114` reads the resolved file, rejects `log_user_prompt = true`, and requires exact endpoint equality. Isolated matching, port-mismatch, prompt-logging, and explicit-override runs on 48768-48771 passed. |
| 8 | API and UI expose transport and compatibility as independent backend-driven facts. | ✓ VERIFIED | Aggregate-only DTO and TypeScript contracts match; the hook fetches `/api/v1/otlp`; `CatalogStatus` directly renders the closed compatibility value and separate totals/timestamps. Frontend lint/build passed and the live screenshot shows “正在接收 / 精确增强已生效”. |
| 9 | The current Desktop exporter completes the end-to-end path without cross-session contamination. | ✓ VERIFIED | User-provided runtime acceptance shows loopback endpoint 4767, active transport, compatible evidence, matched count, and exact OTLP analysis in the selected Session. Existing other Sessions remained without that selected analysis; automated identity-isolation evidence independently covers the contamination invariant. |

**Score:** 9/9 truths verified (0 present-but-behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `backend/migrations/0009_expand_otlp_events.sql` | Lossless widened event CHECK | ✓ VERIFIED | 16 columns copied explicitly, old table dropped only after copy, both indexes recreated. |
| `backend/src/otlp.rs` | Safe decoding, strict success, dual-axis state | ✓ VERIFIED | Substantive and wired through the HTTP handler and status DTO. |
| `backend/src/store/writer.rs` | Matching, validation, persistence isolation | ✓ VERIFIED | Allowlist matches decoder/migration; exact-one correlation controls `record_id`. |
| `backend/src/analysis.rs` | Completion-minus-duration exact projection | ✓ VERIFIED | Checked arithmetic, API/tool mapping, and exclusive splitter are wired to the analysis query. |
| `backend/src/otlp_config.rs` | Read-only safe config match plus explicit writer | ✓ VERIFIED | Startup uses the matching path; mutation remains confined to explicit enable/override. |
| `backend/src/app.rs` | Actual-bound-endpoint startup detection | ✓ VERIFIED | Listener address is resolved before configuration matching and route startup. |
| `backend/src/api/handlers.rs` / `backend/src/api/dto.rs` | Aggregate ingestion accounting and wire contract | ✓ VERIFIED | Unsupported-only path skips writer; DTO exposes no raw record data. |
| `frontend/src/model/catalog.ts` / `frontend/src/components/CatalogStatus.tsx` | Closed status contract and independent display | ✓ VERIFIED | Fields are typed, consumed, and rendered from backend facts. |

### Key Link Verification

| From | To | Via | Status | Details |
|---|---|---|---|---|
| OTLP decoder | Single writer / SQLite | Shared allowlist and bind-only evidence | ✓ WIRED | Manual inspection confirms all four event names at every layer. The generic key-link parser's escaped-pattern miss is a false negative. |
| SQLite matched evidence | Analysis projection | `record_id` query then `build_analysis` | ✓ WIRED | Only evidence assigned to the requested record flows into exact candidates. |
| Bound listener | Codex config detector | Exact `http://{local_addr}/v1/logs` comparison | ✓ WIRED | Startup detection occurs after successful bind. |
| Handler accounting | Status DTO | `record_ingest` and `OtlpStatusSnapshot` | ✓ WIRED | Total/compatible/unsupported and timestamps remain distinct. |
| Status DTO | React UI | API client → catalog hook → `CatalogStatus` | ✓ WIRED | Real API data, not hardcoded component inference, drives both badges. |

### Data-Flow Trace (Level 4)

| Artifact | Data Variable | Source | Produces Real Data | Status |
|---|---|---|---|---|
| `CatalogStatus.tsx` | `otlpStatus` | `/api/v1/otlp` via `CatalogClient` and `useSessionCatalog` polling | Yes | ✓ FLOWING |
| Session analysis UI | exact OTLP segments | SQLite `otlp_evidence.record_id` → `analysis_for_record` → analysis API | Yes | ✓ FLOWING |
| Startup OTLP state | `enabled/configured` | Resolved Codex TOML matched against actual listener endpoint | Yes | ✓ FLOWING |

### Behavioral Spot-Checks

| Behavior | Command/evidence | Result | Status |
|---|---|---|---|
| Lossless migration | Temporary SQLite 0001-0009 pre/post inspection | Row and NULL status retained; CHECK/indexes present | ✓ PASS |
| Completion interval exclusivity | Single named Cargo test | 1 passed | ✓ PASS |
| Decoder privacy boundary | Single named Cargo decoder test | 1 passed; body canary absent | ✓ PASS |
| Backend regression gate | Orchestrator rerun | Build and all 50 tests passed | ✓ PASS |
| Frontend regression gate | Orchestrator rerun | Lint and production build passed | ✓ PASS |
| Isolated config/health paths | Ports 48768-48771 | Matching, mismatch, prompt privacy, unknown-only, and override checks passed | ✓ PASS |
| Real exporter path | User runtime screenshots | Active/compatible and matched exact OTLP visible | ✓ PASS |

### Probe Execution

No Phase 7 probe script is declared or present.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|---|---|---|---|
| SRC-03 | 07-01, 07-02 | ✓ SATISFIED | Current events accepted; safe configured receiver auto-enables. |
| SRC-04 | 07-02 | ✓ SATISFIED | Transport, compatibility, counts, receive time, and compatible time are separate. |
| SRC-05 | 07-01, 07-02 | ✓ SATISFIED | Exact-one identity correlation and unmatched/ambiguous isolation remain intact. |
| ANLY-02 | 07-01 | ✓ SATISFIED | OTLP candidates remain `exact / otlp`. |
| ANLY-03 | 07-01 | ✓ SATISFIED | Completion intervals feed the unchanged exclusive splitter. |
| ANLY-06 | 07-02 | ✓ SATISFIED | Waiting, compatible, and no-compatible-evidence are explicit. |
| LIVE-04 | 07-01, 07-02 | ✓ SATISFIED | API/tool exact segments expose source, evidence, bounds, and duration. |
| PRIV-01 | 07-01, 07-02 | ✓ SATISFIED | Only allowlisted scalars and aggregate health cross durable/browser boundaries. |
| PRIV-02 | 07-01, 07-02 | ✓ SATISFIED | IPv4 loopback binding, Host guard, body cap, and exact local endpoint matching remain enforced. |

No Phase 7 requirement is orphaned.

### Anti-Patterns and Warnings

| File | Pattern | Severity | Impact |
|---|---|---|---|
| `scripts/browser-smoke.mjs` | Existing fixture does not include or assert the new compatibility fields. | ⚠️ Warning | The passing browser smoke alone does not prove the new badge; frontend build and the real user screenshot provide the missing Phase 7 evidence. |
| `frontend/src/components/CatalogStatus.tsx:182` | `configured=true` always says the config was automatically written, including read-only auto-detection. | ℹ️ Info | Wording is inaccurate but does not affect receiver enablement, safety, or health truth. |
| `scripts/smoke-e2e` | Pre-existing management assertion expects `清空全部（3）` after production changed to `清空全部`. | ℹ️ Deferred warning | Unrelated to Phase 7; walking-skeleton and frontend-behavior smoke passed. |

No `TBD`, `FIXME`, `XXX`, TODO stub, placeholder implementation, or disconnected Phase 7 artifact was found.

### Confirmation-Bias Countercheck

- Partial requirement sought: unsupported/unusable records can update transport without exact evidence; code and isolated smoke both confirm the separation.
- Misleading passing test found: the browser smoke does not assert the new compatibility union; live UI evidence compensates for this test gap.
- Uncovered error path found: invalid TOML inspection is logged and leaves OTLP disabled, but has no dedicated automated assertion; this is safe failure behavior and outside the Phase 7 success contract.

### Human Verification Required

None outstanding. The plan's real Desktop checkpoint was completed with user-provided live runtime evidence.

### Gaps Summary

No goal-blocking gaps. The Phase 7 goal is achieved; two non-blocking test/copy warnings are recorded above.

---

_Verified: 2026-07-15T08:43:12Z_
_Verifier: gsd-verifier_
