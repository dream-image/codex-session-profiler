# Phase 7: OTLP 兼容、精确区间与健康状态 - Pattern Map

**Mapped:** 2026-07-15
**Files analyzed:** 8
**Analogs found:** 8 / 8

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `backend/migrations/0009_expand_otlp_events.sql` | migration | copy-transform | `backend/migrations/0002_rollout.sql` + `0006_current_otlp_events.sql` | exact combined |
| `backend/src/otlp.rs` | adapter/state | batch decode + event-driven accounting | same file: decode/state boundaries | exact |
| `backend/src/store/writer.rs` | store service | transactional upsert + deterministic correlation | same file: `ingest_otlp`/`correlate_otlp` | exact |
| `backend/src/analysis.rs` | projection | interval transform | same file: `otlp_candidates` + `split_window` | exact |
| `backend/src/api/handlers.rs` | handler | request-response | same file: `ingest_otlp`/`get_otlp` | exact |
| `backend/src/api/dto.rs` | DTO | snapshot transform | same file: `OtlpStatusDto::from` | exact |
| `frontend/src/model/catalog.ts` | model | typed response | same file: `OtlpStatus` | exact |
| `frontend/src/components/CatalogStatus.tsx` | component | status presentation | same file: rollout/OTLP label and metric maps | exact |

## Pattern Assignments

### `backend/migrations/0009_expand_otlp_events.sql` (migration, copy-transform)

**Analogs:** `backend/migrations/0002_rollout.sql:1-4,62-103,148-149`; schema source `backend/migrations/0006_current_otlp_events.sql:3-32`.

Use the repository's rename → recreate → `INSERT ... SELECT` → drop-old pattern. Preserve every column and row; only widen `event_name` to include `codex.websocket_request`. Recreate `otlp_evidence_session` and `otlp_evidence_record` only after dropping the renamed table because SQLite keeps the old index names attached to the renamed table.

```sql
ALTER TABLE normalized_events RENAME TO normalized_events_phase1;
CREATE TABLE normalized_events (...);
INSERT INTO normalized_events (...) SELECT ... FROM normalized_events_phase1;
DROP TABLE normalized_events_phase1;
```

Do not copy the destructive `DROP TABLE otlp_evidence`-first pattern from `0006_current_otlp_events.sql:1`; deployed evidence must survive. Do not edit an executed migration.

### `backend/src/otlp.rs` (adapter/state, batch decode + accounting)

**Analog:** the existing split between safe evidence, process-local counters and protobuf/JSON normalization.

**State/snapshot pattern** (`backend/src/otlp.rs:16-56,77-91`): keep immutable evidence separate from atomics, expose atomics through a copied snapshot, and keep transport `OtlpStatus` (`disabled|ready|active|idle`) as its own axis. Add compatibility state/counters alongside it rather than overloading `OtlpStatus`.

```rust
pub struct OtlpStatusSnapshot {
    pub status: OtlpStatus,
    pub received_batches: u64,
    pub received_records: u64,
    pub last_received_at_ms: Option<i64>,
}
```

**Decode boundary pattern** (`backend/src/otlp.rs:212-257`): keep body-size/content-type/generated DTO parsing unchanged, but return a decoded-batch summary containing total log records plus filtered `Vec<OtlpEvidence>`. Count records while traversing `resource_logs`; `normalize_record` remains the only path that constructs evidence.

```rust
let request = if content_type.eq_ignore_ascii_case("application/x-protobuf") {
    ExportLogsServiceRequest::decode(payload).map_err(|_| OtlpDecodeError::InvalidPayload)?
} else if content_type.eq_ignore_ascii_case("application/json") {
    serde_json::from_slice(payload).map_err(|_| OtlpDecodeError::InvalidPayload)?
} else {
    return Err(OtlpDecodeError::UnsupportedContentType);
};
```

**Privacy/validation pattern** (`backend/src/otlp.rs:247-345,348-431`): add `codex.websocket_request` only to the fixed event allowlist. Continue extracting only identity, duration, tool kind and fixed status; never retain `LogRecord.body`, unknown event names or arbitrary attributes. Extend `find_bool` to accept `BoolValue` and exactly lowercase string `"true"`/`"false"`; other strings remain `None`. Preserve `is_safe_value` for all copied strings.

**Accounting pattern** (`backend/src/otlp.rs:139-195`): transport receipt always increments batch/total-record counters and refreshes `last_received_at_ms`. Compatible counters and `last_compatible_at_ms` advance only when the filtered evidence count is positive. Existing match counters still come from `OtlpCommitSummary`; batch lag still derives from OTLP `received_at_ms - max_observed_at_ms`, never rollout event age.

### `backend/src/store/writer.rs` (store service, transactional upsert + correlation)

**Analog:** `backend/src/store/writer.rs:430-503,523-565,622-646`.

Keep one transaction per compatible batch, `OtlpCommitSummary`, bind-only SQL and fingerprint idempotency. Add `codex.websocket_request` to `valid_otlp_evidence` in lockstep with the decoder and migration; do not weaken token or identity checks.

```rust
let (match_state, record_id) = correlate_otlp(&mut transaction, item).await?;
match candidates.as_slice() {
    [record_id] => Ok((OtlpMatchState::Matched, ...)),
    [] => Ok((OtlpMatchState::Unmatched, None)),
    _ => Ok((OtlpMatchState::Ambiguous, None)),
}
```

Preserve source-session-first correlation and optional turn/item refinement. Do not add time-window or call-id fallback. Empty compatible evidence may commit no rows; transport/compatibility accounting belongs to the handler/state boundary, not SQLite.

### `backend/src/analysis.rs` (projection, interval transform)

**Analog:** `backend/src/analysis.rs:353-392,406-486`.

Retain `otlp_candidates` as the only OTLP-to-exact conversion point and `split_window` as the exclusive wall-clock allocator. Change candidate arithmetic from `end = occurred + duration` to:

- `end_at_ms = occurred_at_ms`
- `start_at_ms = occurred_at_ms.checked_sub(i64::try_from(duration_ms).ok()?)?`
- emit only when `start_at_ms < end_at_ms`

Add `codex.websocket_request` beside `codex.api_request` in `stage_for_otlp`, both mapping to `StageKind::ApiRequest`; keep `codex.tool_result` mapped to `ToolCall`. Do not change exact precedence, stage precedence, boundary splitting or adjacent-segment merge.

```rust
let selected = candidates
    .iter()
    .filter(|candidate| {
        candidate.start_at_ms <= slice_start && candidate.end_at_ms >= slice_end
    })
    .max_by_key(|candidate| (...));
```

### `backend/src/api/handlers.rs` (handler, request-response)

**Analog:** `backend/src/api/handlers.rs:88-117`.

Keep the current sequence: enabled guard → safe decode → receive timestamp → single-writer ingest → process-local state accounting → 200. Pass decoded batch accounting separately from the store summary so an unknown-only valid batch updates transport state but not compatibility state. Decode failure remains one rejected batch and 400; unknown-only remains 200 and must not enter the writer.

```rust
let summary = state.store.ingest_otlp(evidence, received_at_ms).await?;
state.otlp.record_ingest(summary, received_at_ms);
Ok(StatusCode::OK)
```

`get_otlp` remains a pure snapshot-to-DTO conversion (`backend/src/api/handlers.rs:36-38`); no route or authentication changes are needed.

### `backend/src/api/dto.rs` (DTO, snapshot transform)

**Analog:** `backend/src/api/dto.rs:307-341`.

Extend `OtlpStatusDto` and its `From<OtlpStatusSnapshot>` implementation one-for-one. Keep `#[serde(rename_all = "camelCase")]`, fixed enum strings via `as_str()`, numeric counters and nullable timestamps. Expose only aggregate counts/state; never expose unknown event names, attributes or bodies.

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpStatusDto { ... }
```

### `frontend/src/model/catalog.ts` (model, typed response)

**Analog:** `frontend/src/model/catalog.ts:108-121`.

Mirror every new DTO field exactly in `OtlpStatus`. Represent compatibility as a closed string union and timestamps as `number | null`; retain readonly fields. Do not derive compatibility from `receivedRecords` in React.

### `frontend/src/components/CatalogStatus.tsx` (component, status presentation)

**Analog:** `frontend/src/components/CatalogStatus.tsx:22-56,92-191`.

Follow the existing typed `Record<union, string>` label maps and `<dl>` metric layout. Keep the existing transport badge driven by `otlpStatus.status`; add a distinct compatibility label/message driven by the backend field. Show total, compatible and unsupported counts separately so `active` cannot imply exact evidence is usable. Reuse `receivedLabel` for last-compatible time and existing OTLP layout/classes; no CSS redesign is required.

## Shared Patterns

### Three-Layer Event Contract

Apply the same explicit event set to:

1. `backend/src/otlp.rs:is_allowed_event_name`
2. `backend/src/store/writer.rs:valid_otlp_evidence`
3. migration `otlp_evidence.event_name` CHECK

A change to only one layer is incomplete.

### Safe Failure Semantics

- Malformed/unsupported content type: 400 + rejected batch.
- Valid batch with no compatible evidence: 200 + transport receipt + unsupported count, no writer rows, no compatibility timestamp.
- Compatible evidence with no unique session: persist as unmatched/ambiguous; never cross-correlate.

### Existing Verification Analogs

- Decoder/privacy assertions: `backend/src/otlp.rs:466-540`.
- Store idempotency/isolation: `backend/tests/otlp.rs:14-94`.
- Exclusive projection: `backend/src/analysis.rs:492-545`.
- Final health contract: real loopback `POST /v1/logs` then `GET /api/v1/otlp`, plus frontend lint/build as defined in `07-VALIDATION.md`.

Per phase constraints, reuse these suites and runtime smoke; do not create new test files.

## No Analog Found

None. The change extends existing vertical boundaries. The migration needs the combined analog noted above because no prior OTLP migration preserves rows while widening a CHECK.

## Metadata

**Analog search scope:** `backend/src`, `backend/migrations`, `backend/tests`, `frontend/src`
**Strong analogs read:** 8 source/migration/test areas
**Pattern extraction date:** 2026-07-15
