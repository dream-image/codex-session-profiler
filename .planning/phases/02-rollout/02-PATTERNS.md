# Phase 2: 实时 Rollout 与来源健康 - Pattern Map

**Mapped:** 2026-07-14  
**Files analyzed:** 28  
**Analogs found:** 28 / 28

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `backend/Cargo.toml` | config | request-response | `backend/Cargo.toml` | exact |
| `backend/migrations/0002_rollout.sql` | migration | CRUD/batch | `backend/migrations/0001_phase1.sql` | role-match |
| `backend/src/source/mod.rs` | adapter/orchestrator | event-driven | `backend/src/source/mod.rs` | exact |
| `backend/src/source/codex_catalog.rs` | adapter/discovery | file-I/O/batch | `backend/src/source/codex_catalog.rs` | exact |
| `backend/src/source/rollout_tail.rs` | adapter/utility | streaming/file-I/O | `backend/src/source/codex_catalog.rs` | role-match |
| `backend/src/source/file_cursor.rs` | model/utility | file-I/O/stateful | `backend/src/source/codex_catalog.rs` | partial |
| `backend/src/source/watcher.rs` | adapter | event-driven | `backend/src/source/mod.rs` | role-match |
| `backend/src/domain/normalized_event.rs` | model | transform/event-driven | `backend/src/domain/normalized_event.rs` | exact |
| `backend/src/domain/source_health.rs` | model | transform/stateful | `backend/src/domain/session.rs` | role-match |
| `backend/src/domain/session.rs` | model | transform/projection | `backend/src/domain/session.rs` | exact |
| `backend/src/store/mod.rs` | store interface | request-response | `backend/src/store/mod.rs` | exact |
| `backend/src/store/writer.rs` | store/service | CRUD/event-driven | `backend/src/store/writer.rs` | exact |
| `backend/src/store/queries.rs` | query service | request-response | `backend/src/store/queries.rs` | exact |
| `backend/src/projection/session_catalog.rs` | projection | transform/CRUD | `backend/src/projection/session_catalog.rs` | exact |
| `backend/src/api/dto.rs` | DTO/serializer | transform/request-response | `backend/src/api/dto.rs` | exact |
| `backend/src/api/handlers.rs` | controller | request-response | `backend/src/api/handlers.rs` | exact |
| `backend/src/api/mod.rs` | route/config | request-response | `backend/src/api/mod.rs` | exact |
| `backend/src/app.rs` | provider/bootstrap | event-driven/request-response | `backend/src/app.rs` | exact |
| `backend/tests/rollout.rs` | integration test | streaming/recovery | `backend/tests/catalog_discovery.rs` | role-match |
| `backend/tests/support/mod.rs` | test fixture utility | file-I/O | `backend/tests/support/mod.rs` | exact |
| `frontend/src/model/catalog.ts` | model | transform | `frontend/src/model/catalog.ts` | exact |
| `frontend/src/api/client.ts` | API client | request-response | `frontend/src/api/client.ts` | exact |
| `frontend/src/hooks/catalogPolling.ts` | hook/controller | request-response/polling | `frontend/src/hooks/catalogPolling.ts` | exact |
| `frontend/src/hooks/useSessionCatalog.ts` | hook/controller | request-response/stateful | `frontend/src/hooks/useSessionCatalog.ts` | exact |
| `frontend/src/components/CatalogStatus.tsx` | component | transform/render | `frontend/src/components/CatalogStatus.tsx` | exact |
| `frontend/src/components/SessionCard.tsx` | component | transform/render | `frontend/src/components/SessionCard.tsx` | exact |
| `frontend/src/components/SessionList.tsx` | component | transform/render | `frontend/src/components/SessionList.tsx` | exact |
| `frontend/src/App.tsx` | component/controller | request-response/stateful | `frontend/src/App.tsx` | exact |

The four files named by `02-RESEARCH.md` as a recommended split (`rollout_tail.rs`, `file_cursor.rs`, `watcher.rs`, `source_health.rs`) may be folded into existing modules, but preserve the same boundaries if folded.

## Pattern Assignments

### `backend/Cargo.toml` (config, request-response)

**Analog:** `backend/Cargo.toml`

**Dependency pattern** (lines 6-21): keep exact-pinned dependencies and existing feature-minimal configuration. Add `notify = "=8.2.0"`; retain the existing `zstd = "=0.13.3"` rather than adding it again.

```toml
axum = { version = "=0.8.9", default-features = false, features = ["http1", "json", "tokio"] }
sqlx = { version = "=0.9.0", default-features = false, features = ["runtime-tokio", "sqlite", "migrate", "macros", "chrono", "uuid"] }
zstd = "=0.13.3"
```

### `backend/migrations/0002_rollout.sql` (migration, CRUD/batch)

**Analog:** `backend/migrations/0001_phase1.sql`

**Schema pattern** (lines 1-15, 17-28, 37-72): use SQLite `NOT NULL`, `CHECK`, unique identity constraints, and one seeded singleton state row. Add source files/cursors, lifecycle facts, warning counters and health fields without storing raw rollout lines or payload text. Keep cursor/fact/revision state in tables consumed by the single writer; use a migration rather than changing `0001_phase1.sql`.

```sql
CREATE TABLE normalized_events (
    idempotency_key TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT NOT NULL,
    source_revision TEXT NOT NULL CHECK (
        length(source_revision) BETWEEN 4 AND 64
        AND substr(source_revision, 1, 3) IN ('o1:', 'l1:')
        AND substr(source_revision, 4) GLOB '[1-9]*'
        AND substr(source_revision, 4) NOT GLOB '*[^0-9]*'
    ),
    occurred_at_ms INTEGER NOT NULL,
    UNIQUE (source_kind, source_session_id, event_kind, source_revision)
);
```

`source_revision` is exactly `o1:<positive-decimal-ordinal>` or `l1:<positive-decimal-ordinal>`. The suffix is non-empty, decimal-only, starts with a non-zero digit, and keeps the complete value within 64 characters. Prefix-only, non-decimal, zero, negative, and overlong values must fail the SQLite check and focused tests.

### `backend/src/source/mod.rs` (adapter/orchestrator, event-driven)

**Analog:** same file, `SourceAdapter`, `SafeEventSink`, and managed owner.

**Imports and boundary** (lines 3-10): retain `async_trait`, Tokio `mpsc`/`oneshot`/`RwLock`, `JoinHandle`, `NormalizedEvent`, scan state and `StoreHandle`.

**Safe event ingress** (lines 14-29): rollout parsing must send only normalized allowlisted events through the bounded channel; never send raw JSON or warning payloads.

```rust
#[derive(Clone)]
pub struct SafeEventSink {
    sender: mpsc::Sender<NormalizedEvent>,
}

pub async fn send(&self, event: NormalizedEvent) -> Result<(), SourceAdapterError> {
    self.sender.send(event).await.map_err(|_| SourceAdapterError::SinkClosed)
}
```

**Serialized owner and coalescing** (lines 159-227, 266-285): keep one owner task, bounded request channel, read-side quiescence lease, and `tokio::select!` between scanning and pending requests. The watcher should enqueue a reconcile request only; it must not parse files or write SQLite in its callback.

**Commit boundary** (lines 330-354): route each candidate through `store.ingest(...)`, then update progress. Phase 2 must extend this path so event, cursor, health deltas and revision are committed by the writer before the snapshot becomes visible.

### `backend/src/source/codex_catalog.rs` (adapter/discovery, file-I/O/batch)

**Analog:** same file.

**Imports and source policy** (lines 1-21): retain `std::fs`, `BufRead`/`BufReader`, `Path`/`PathBuf`, `SystemTime`, `async_trait`, `chrono`, `serde`, `IgnoredAny`, normalized-event types and `SafeTitle`.

**Discovery and ordering** (lines 134-149, 198-287): preserve real-directory/symlink rejection, active-plus-archive discovery, deterministic sorting, and `SourceAdapterError` mapping. Extend `RolloutCandidate` with the physical identity/size metadata needed by the cursor rather than trusting only the path.

```rust
if !file_type.is_file() || file_type.is_symlink() {
    continue;
}
let compressed = file_name.ends_with(".jsonl.zst");
if !file_name.starts_with("rollout-") || !(compressed || file_name.ends_with(".jsonl")) {
    continue;
}
```

**Archive reader** (lines 290-305): use the existing `zstd::stream::read::Decoder` and `BufReader` for cold archives; active files must use the new offset-aware tailer and archive/active copies must share the logical source identity.

**Privacy and bounded input** (lines 308-354, 362-400): retain the 1 MiB bound, skip malformed/oversized lines, parse only the small envelope and allowlisted fields, and return a `NormalizedEvent` without the original line. The current `RawEnvelopeKind` uses `IgnoredAny` for payload (lines 107-112); preserve that discard-before-queue pattern.

### `backend/src/source/rollout_tail.rs` (adapter/utility, streaming/file-I/O)

**Analog:** `backend/src/source/codex_catalog.rs` lines 290-354 and 362-400.

**Tail pattern:** open and re-check a regular file, load the durable cursor, seek to its byte offset, use the bounded reader, emit only newline-terminated lines, and return the ending offset with each candidate. Do not advance the durable cursor for a partial EOF fragment, an unaccounted parse failure, or an event not yet accepted by the writer.

**Archive variant:** use the same allowlist parser behind `zstd::stream::read::Decoder`; compressed files replay from logical offset zero and use the same event identity as active files. Do not buffer the complete archive.

**Error isolation:** follow the existing `read_rollout_lines` loop: malformed/unknown lines produce a typed warning delta and continue; only file-level read failures become source errors.

### `backend/src/source/file_cursor.rs` (model/utility, file-I/O/stateful)

**Analog:** `backend/src/source/codex_catalog.rs` lines 92-98, 134-149 and 260-285.

**Identity pattern:** model a private file identity from macOS device/inode/generation where available, plus path-independent size/mtime validation and committed byte offset. The cursor decision must distinguish same file append, truncate, replacement/rename and archive replay.

```rust
#[derive(Clone)]
struct RolloutCandidate {
    path: PathBuf,
    archived: bool,
    compressed: bool,
    modified: SystemTime,
}
```

Keep physical identities internal. Do not expose raw paths, inode/device values, or cursor keys through DTOs/logs.

### `backend/src/source/watcher.rs` (adapter, event-driven)

**Analog:** `backend/src/source/mod.rs` lines 159-227 and `backend/src/app.rs` lines 119-153.

**Lifecycle pattern:** register one recursive watcher on the stable sessions root, convert callbacks into a bounded/coalesced reconcile wake-up, and run the same serialized owner path as startup/reconcile. A callback must not block on parsing or SQLite.

```rust
let mut watcher = notify::recommended_watcher(|result| {
    let _ = result;
})?;
watcher.watch(path, notify::RecursiveMode::Recursive)?;
```

Keep periodic reconcile independent of notification delivery so coalesced, dropped, rename and truncate notifications are repaired by a filesystem scan.

### `backend/src/domain/normalized_event.rs` (model, transform/event-driven)

**Analog:** same file, lines 8-62.

**Versioned model pattern:** retain `NormalizedEvent::V1(...)`, typed `SourceSessionId`, explicit `SourceKind`, and stable source revision fields. Extend `EventKind` and the V1 struct for session/turn/item lifecycle plus allowlisted tool/status metadata; keep sensitive text absent from the type.

```rust
pub struct NormalizedEventV1 {
    pub schema_version: u16,
    pub source_kind: SourceKind,
    pub event_kind: EventKind,
    pub source_session_id: SourceSessionId,
    pub source_revision: String,
    pub occurred_at_ms: i64,
    pub observed_at_ms: i64,
    pub archived: bool,
    pub safe_title: Option<SafeTitle>,
}
```

Preserve the redacted `Debug` implementation for source identity (lines 30-34). Unknown upstream discriminators belong in warning accounting, not a raw event variant.

### `backend/src/domain/source_health.rs` (model, transform/stateful)

**Analog:** `backend/src/domain/session.rs` lines 41-91 and `backend/src/api/dto.rs` lines 47-145.

**State model:** use a typed enum for `collecting`, `active`, `idle`, `completed`, `partial` and `offline`, with separate reachability/freshness/completeness/compatibility evidence, ingest lag as optional/unknown, and structured warning counts/reasons. Follow `ScanState`'s data-bearing enum style rather than stringly-typed status.

```rust
pub enum ScanState {
    Scanning {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    Complete {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
}
```

Use the research precedence `offline > partial > collecting/active/idle/completed`; exact thresholds remain implementation decisions. Health state is backend-owned and must not be derived in React.

### `backend/src/domain/session.rs` (model, transform/projection)

**Analog:** same file, lines 13-39 and 57-98.

**Projection record pattern:** extend `SessionCandidate`/`SessionRecord` with lifecycle/source-health projection fields while retaining local `RecordId`, source session identity, safe title, timestamps and archive flag. Keep fallback titles generated from safe timestamps and short IDs (lines 93-98); never derive a title from prompt/tool content.

### `backend/src/store/mod.rs` (store interface, request-response)

**Analog:** same file, lines 78-193.

**Command pattern:** add typed `StoreCommand` variants and `StoreHandle` methods for cursor/health/event commit requests. Match the existing oneshot request/reply wrapper and `WriterStopped` mapping.

```rust
pub async fn ingest(
    &self,
    generation: ScanGeneration,
    event: NormalizedEvent,
) -> StoreReply<CommitAck> {
    let (reply, response) = oneshot::channel();
    self.send(StoreCommand::Ingest { generation, event, reply }).await?;
    response.await.map_err(|_| StoreError::WriterStopped)?
}
```

Keep storage errors typed and avoid returning raw SQL or source payloads across the boundary.

### `backend/src/store/writer.rs` (store/service, CRUD/event-driven)

**Analog:** same file.

**Initialization** (lines 62-94): keep bundled SQLite, foreign keys, WAL, busy timeout, secure delete, migrations and private database permissions.

**Single-writer dispatch** (lines 96-151): add Phase 2 commands to the existing receiver loop; all writes stay on this one task.

**Atomic ingest pattern** (lines 181-273): begin a transaction, load/validate generation, honor ignored sessions, derive a stable local record ID, `INSERT OR IGNORE` by source identity/event kind/revision, apply projection, update revision, and commit. Extend this transaction to include cursor advancement, warning deltas and health projection.

```rust
let mut transaction = connection.begin().await.map_err(store_database_error)?;
let state = load_state_head(&mut transaction).await?;
if !state.accepts(generation_value) {
    transaction.rollback().await.map_err(store_database_error)?;
    return Ok(CommitAck { revision: state.revision });
}
```

The Phase 2 idempotency key must be bounded and deterministic from source session, event kind and source revision; active/archive replay must update archival state safely rather than insert a second fact.

**Management transaction pattern** (lines 348-468): preserve transaction-local reads, mutation, projection refresh, revision increment and commit. Cursor rebuild/truncate handling must use the same atomic boundary; never persist the cursor before its fact/warning update.

### `backend/src/store/queries.rs` (query service, request-response)

**Analog:** same file, lines 14-129.

**Read snapshot pattern:** use a read-only pool with `query_only`, start one transaction, read app state and all projection rows, commit, and return one `CatalogDbSnapshot`. Extend the snapshot with source-health DTO inputs and warning/lag fields without exposing source paths or raw payloads.

```rust
let mut transaction = self.pool.begin().await.map_err(store_database_error)?;
let state = sqlx::query("SELECT revision, scan_state, scan_generation, scan_examined, scan_discovered FROM app_state WHERE singleton_id = 1")
    .fetch_one(&mut *transaction)
    .await
    .map_err(store_database_error)?;
```

Preserve typed decode helpers and fail closed on unknown stored enum values (lines 132-188).

### `backend/src/projection/session_catalog.rs` (projection, transform/CRUD)

**Analog:** same file, lines 7-27 and 38-110.

**Projection pattern:** destructure the versioned normalized event, map only allowlisted metadata into a projection input, upsert by source session identity, use monotonic source revision, refresh collision-safe short IDs/fallback titles, and support replay from durable facts.

```rust
let NormalizedEvent::V1(event) = event;
apply_projection_values(
    connection,
    ProjectionInput {
        record_id,
        source_session_id: event.source_session_id,
        source_revision: event.source_revision,
        occurred_at_ms: event.occurred_at_ms,
        archived: event.archived,
        explicit_title: event.safe_title.as_ref().map(|title| title.as_str()),
    },
    revision,
).await
```

Add lifecycle/health projection fields in the same transaction and keep `replay_session_catalog` deterministic for restart/rebuild recovery.

### `backend/src/api/dto.rs` (DTO/serializer, transform/request-response)

**Analog:** same file.

**Envelope pattern** (lines 9-45): retain one camelCase `CatalogSnapshotDto` envelope, convert from the committed DB snapshot, and add typed health/source fields there.

**Tagged union pattern** (lines 47-145): serialize health/status state with `#[serde(tag = "state", rename_all = "snake_case")]`; use explicit fields for lag, enabled/readable status, warning counts and structured reasons.

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    record_id: String,
    short_id: String,
    display_title: String,
    has_explicit_title: bool,
    created_at: i64,
    updated_at: i64,
    archived: bool,
}
```

Keep fields private, use `From<...>` conversions, and do not serialize physical file identity, path, raw line, prompt or tool output.

### `backend/src/api/handlers.rs` (controller, request-response)

**Analog:** same file, lines 18-30, 33-103 and 106-130.

**Read handler pattern:** call the query service, map store errors, convert the committed snapshot with `CatalogSnapshotDto::from_db_snapshot`, and return `Json`.

```rust
let snapshot = state
    .query
    .catalog_snapshot()
    .await
    .map_err(ApiError::from_store)?;
Ok(Json(CatalogSnapshotDto::from_db_snapshot(
    snapshot,
    &state.resolved_codex_home,
    &state.security,
)))
```

Health is read from the committed snapshot; handlers must not inspect rollout files or infer status. Extend `ApiError::from_store`/`IntoResponse` only with typed, non-sensitive errors.

### `backend/src/api/mod.rs` (route/config, request-response)

**Analog:** same file, lines 21-67.

Keep shared `ApiState`, route registration, body limit and security middleware. If health is part of the catalog envelope, retain `/api/v1/catalog`; do not add a new streaming transport in Phase 2.

```rust
Router::new()
    .route("/api/v1/catalog", get(get_catalog))
    .route("/api/v1/sessions/{record_id}", delete(delete_session))
    .layer(DefaultBodyLimit::max(MAX_MUTATION_BODY_BYTES))
    .with_state(state)
```

### `backend/src/app.rs` (provider/bootstrap, event-driven/request-response)

**Analog:** same file, lines 79-165.

**Startup wiring:** preserve `ensure_private_data_permissions`, database path resolution, writer startup, startup generation, read-side query, managed scanner owner, loopback binding, security state, static fallback and startup scan task.

```rust
let (scanner_owner, scan_handle) =
    spawn_managed_catalog_scanner_owner(adapter, store.clone(), Some(generation));
let state = ApiState::new(
    query.clone(),
    store.clone(),
    scan_handle.clone(),
    config.codex_home.to_string_lossy().into_owned(),
    security,
);
```

Wire the rollout adapter/watcher lifecycle here without giving the watcher a direct browser or SQLite write path. Ensure `AppRuntime` retains and aborts all new owner tasks like `scan_task`/`server_task` (lines 44-77).

### `backend/tests/rollout.rs` (integration test, streaming/recovery)

**Analog:** `backend/tests/catalog_discovery.rs` lines 36-205 and `backend/tests/catalog_snapshot.rs` lines 33-105.

**Fixture/test pattern:** use `TempDir`, `spawn_single_writer`, `CatalogQuery`, `spawn_managed_catalog_scanner_owner`, `SafeEventSink` and redacted JSON fixtures. Cover complete-line append, partial final line, malformed/unknown lines, cursor rebuild after truncate/replacement, restart resume, active/archive dedup and safe archive upgrade, health lag/warnings/offline, and privacy canaries.

```rust
let (progress, events) = collect_events(CodexCatalogAdapter::new(resolved)).await;
assert_eq!(progress.discovered, 3);
assert_eq!(events.len(), 3);
```

Follow existing async test style and assert source files remain unchanged. Use focused test names matching the research commands: `rollout_tail_complete_line`, `source_health_snapshot`, `rollout_warning_privacy`, and `rollout_restart_dedup`; watcher lifecycle coverage uses `rollout_watcher_callback_wake_only` and `rollout_watcher_reconcile_lifecycle`.

### `backend/tests/support/mod.rs` (test fixture utility, file-I/O)

**Analog:** same file, lines 22-111 and 125-190.

**Fixture pattern:** create isolated `TempDir` Codex/data roots, write JSON using `serde_json::to_writer`, append explicit newlines, `sync_all`, and capture source bytes/mtime before the test. Extend helpers for append, half-line, truncate, replacement/rename, zstd archive, unknown/malformed entries and multiple session IDs.

```rust
let session_dir = codex_home.path().join("sessions/2026/07/14");
fs::create_dir_all(&session_dir)?;
serde_json::to_writer(&mut rollout, &json!({
    "type": "session_meta",
    "payload": { "id": SOURCE_SESSION_ID }
}))?;
rollout.write_all(b"\n")?;
rollout.sync_all()?;
```

Do not place prompt/tool-output canaries in logs or assertions that require them to cross the safe boundary; use them only to assert absence.

### `frontend/src/model/catalog.ts` (model, transform)

**Analog:** same file, lines 6-40.

**Type pattern:** retain readonly TypeScript unions and camelCase DTO names. Extend `ScanState`/`SessionRecord`/`CatalogSnapshot` with backend-owned source health, lag, warning and reason fields; model `unknown` lag explicitly instead of using a guessed number.

```ts
export type CatalogSnapshot = {
  readonly revision: number
  readonly serverInstanceId: string
  readonly resolvedCodexHome: string
  readonly scan: ScanState
  readonly sessions: readonly SessionRecord[]
  readonly ignored: readonly IgnoredSessionRecord[]
  readonly mutationToken: string
}
```

Use discriminated unions for status fields so rendering handles every backend state exhaustively.

### `frontend/src/api/client.ts` (API client, request-response)

**Analog:** same file, lines 31-113.

**Snapshot identity pattern:** continue treating `serverInstanceId:revision` as the committed catalog identity and refresh the mutation token only when that identity changes (lines 40-52). `getCatalog` should remain the only Phase 2 read path; no SSE/WebSocket client is needed.

```ts
const identity = `${snapshot.serverInstanceId}:${snapshot.revision}`
if (identity !== this.catalogIdentity) {
  this.catalogIdentity = identity
  this.mutationToken = snapshot.mutationToken
}
```

Keep mutation errors typed through `ManagementConflict` and preserve the existing last-snapshot behavior in the hook.

### `frontend/src/hooks/catalogPolling.ts` (hook/controller, request-response/polling)

**Analog:** same file, lines 39-165.

**Polling pattern:** retain injectable scheduler, listener set, immutable state, one in-flight request, `AbortController`, cancellation on stop, and retry scheduling in `finally`.

```ts
const unchanged =
  previous !== null &&
  previous.serverInstanceId === snapshot.serverInstanceId &&
  previous.revision === snapshot.revision
if (!unchanged || this.state.loading || this.state.error !== null) {
  this.publish({
    snapshot: unchanged ? previous : snapshot,
    loading: false,
    error: null,
  })
}
```

Continue publishing only committed snapshots, retain the previous snapshot on failure, and poll while health is non-terminal or an error exists. Do not parse rollout events or derive health locally.

### `frontend/src/hooks/useSessionCatalog.ts` (hook/controller, request-response/stateful)

**Analog:** same file, lines 10-141.

**Lifecycle pattern:** create the controller with `useMemo`, subscribe/start in `useEffect`, unsubscribe/stop on cleanup, and keep mutation in-flight refs and user-facing errors separate.

**Stable selection pattern:** keep selected `recordId` in the parent/UI state; use the new snapshot for status updates without auto-selecting another session. Preserve the target while it exists even when it becomes `partial`/`offline`; clear only after a confirmed delete.

```ts
useEffect(() => {
  const unsubscribe = controller.subscribe(setState)
  controller.start()
  return () => {
    unsubscribe()
    controller.stop()
  }
}, [controller])
```

### `frontend/src/components/CatalogStatus.tsx` (component, transform/render)

**Analog:** same file, lines 1-46.

**Status rendering pattern:** keep a typed label map and `aria-live="polite"`; add source enabled/readable state, lag, warning counts and structured partial/offline reasons from the snapshot.

```tsx
const phaseLabels: Record<ScanState['state'], string> = {
  resolving: '正在解析目录',
  enumerating: '正在枚举 Session',
  scanning: '正在扫描 Session',
  complete: '扫描完成',
}
```

Do not compute active/idle/partial/offline from timestamps in the component; render the backend state verbatim and show `unknown` lag explicitly.

### `frontend/src/components/SessionCard.tsx` (component, transform/render)

**Analog:** same file, lines 1-29.

**Card pattern:** retain a typed `SessionRecord` prop, deterministic date formatting and callback-based actions. Add the projected session status, lag/quality badge and warning reasons without reading source files or raw event data.

```tsx
<article className="session-card">
  <div>
    <h3>{session.displayTitle}</h3>
    <p>短 ID：{session.shortId}</p>
    <p>最近活动：{formatDateTime(session.updatedAt)}</p>
  </div>
  <button type="button" onClick={() => onDelete(session)}>
    删除记录
  </button>
</article>
```

### `frontend/src/components/SessionList.tsx` (component, transform/render)

**Analog:** same file, lines 1-19.

**Stable-key pattern:** continue mapping readonly sessions with `key={session.recordId}`. Add an `onSelect` callback/status props as needed, but keep record ID as the selection identity and do not use array position or short ID as the key.

```tsx
{sessions.map((session) => (
  <SessionCard
    key={session.recordId}
    session={session}
    onDelete={onDelete}
  />
))}
```

### `frontend/src/App.tsx` (component/controller, request-response/stateful)

**Analog:** same file, lines 173-229 and 40-147.

**Composition pattern:** keep `CatalogClient` in a `useRef`, consume `useSessionCatalog`, pass explicit state/actions into `CatalogView`, and keep dialogs controlled by local state.

```tsx
const catalog = useSessionCatalog(client)
const [selectedSession, setSelectedSession] = useState<SessionRecord | null>(null)

const confirmDelete = async () => {
  if (selectedSession === null) return
  if (await catalog.deleteRecord(selectedSession.recordId)) {
    setSelectedSession(null)
  }
}
```

Extend the view to show backend health and to preserve the selected record by `recordId` across polling updates. Keep the existing last-snapshot error message and do not automatically switch to another session.

## Shared Patterns

### Privacy and bounded ingestion

**Sources:** `backend/src/source/codex_catalog.rs:107-112, 308-354, 362-400`; `backend/tests/support/mod.rs:35-77`.

```rust
#[derive(Deserialize)]
struct RawEnvelopeKind {
    #[serde(rename = "type")]
    kind: RawEventKind,
    #[serde(default, rename = "payload")]
    _payload: Option<IgnoredAny>,
}
```

Apply allowlist parsing before `SafeEventSink`, retain the 1 MiB line bound, skip a bad line without stopping other sessions, and never log/serialize the raw line or sensitive payload.

### Serialized source ownership

**Sources:** `backend/src/source/mod.rs:140-151, 164-227, 266-285`; `backend/src/app.rs:119-153`.

One managed owner serializes scan/reconcile work through bounded Tokio channels. Notify callbacks only wake/coalesce that owner; periodic reconcile remains authoritative for missing notifications, rename and truncate. `backend/tests/rollout_watcher.rs` must exercise callback wake-only behavior plus dropped/duplicate notifications, rename, remove, truncate, and watcher restart recovery through the same reconcile seam.

### Atomic fact, cursor, health and revision commit

**Sources:** `backend/src/store/writer.rs:181-273, 310-345`; `backend/migrations/0001_phase1.sql:1-15, 37-72`.

The single writer transaction must contain normalized facts, cursor advancement, warning deltas, health projection and revision update. `INSERT OR IGNORE`/unique constraints make restart and active/archive replay harmless; commit is the visibility boundary for polling. Focused fault points after fact insertion and after health persistence must prove that failed transactions expose none of the new fact, cursor, health, projection, or revision state; retry commits the complete snapshot once.

### Committed snapshot API

**Sources:** `backend/src/store/queries.rs:27-129`; `backend/src/api/dto.rs:9-45`; `backend/src/api/handlers.rs:18-30`; `backend/src/api/mod.rs:52-67`.

Read all state from one read transaction, convert through one camelCase DTO envelope, and keep `/api/v1/catalog` as the polling contract. The browser receives projected health only, never raw rollout data.

### Polling and selection stability

**Sources:** `frontend/src/hooks/catalogPolling.ts:101-153`; `frontend/src/hooks/useSessionCatalog.ts:32-47`; `frontend/src/App.tsx:173-229`.

Use `serverInstanceId:revision` to detect committed changes, retain the previous snapshot on failure, abort in-flight requests on stop, and preserve the selected `recordId` while the session remains present. Status changes must not trigger auto-selection.

### Error and health semantics

**Sources:** `backend/src/source/mod.rs:32-46`; `backend/src/source/codex_catalog.rs:409-425`; `backend/src/api/handlers.rs:106-130`; `frontend/src/components/CatalogStatus.tsx:18-45`.

Map filesystem failures to typed source errors, count malformed/unknown/schema/clock issues as structured warnings, and reserve `offline` for unreadable/missing source or failed watcher/reconcile. Render warnings and `unknown` lag without exposing source internals.

The warning reason identifiers and user-facing labels are fixed for Phase 2: `unknown_event` → `未知事件`, `parse_failure` → `格式解析失败`, `cursor_rebuild` → `游标重建`, `clock_anomaly` → `时钟异常`, `source_unreadable` → `来源不可读`, and `source_missing` → `来源消失`. When source time is missing, invalid, in the future, or otherwise cannot support a trustworthy calculation, persist `lag.kind = unknown` with the exact reason identifier `clock_anomaly`, `source_unreadable`, or `source_missing`; the UI copy is respectively `采集延迟：unknown（时钟异常）`, `采集延迟：unknown（来源不可读）`, or `采集延迟：unknown（来源消失）`. A reliable value uses `采集延迟：{value}`. Privacy-test output may contain only booleans, counts, and these fixed labels; never print or persist canary, path, physical identity, cursor, or raw payload values.

Active and archive fixtures must feed the same logical event through both readers and assert equal `TEXT` `source_revision` values, one unique fact, and a monotonic archive provenance upgrade.

## No Analog Found

No file is without a usable role/data-flow analog. The following Phase 2 concerns have only partial analogs and should use `02-RESEARCH.md` for the new semantics:

| File | Gap |
|---|---|
| `backend/src/source/rollout_tail.rs` | No existing offset-resumable complete-line tailer; adapt the bounded reader and zstd reader. |
| `backend/src/source/file_cursor.rs` | No existing physical file identity/rebuild model; keep identity internal and transactionally persisted. |
| `backend/src/source/watcher.rs` | No existing `notify` lifecycle; adapt the managed owner, not the catalog adapter, as the write boundary. |
| `backend/src/domain/source_health.rs` | Existing `ScanState` has scan progress only, not reachability/freshness/completeness. |
| `backend/tests/rollout.rs` | Existing tests cover full discovery/management; append/restart/truncate/archive-health matrix is new. |

## Metadata

**Analog search scope:** `backend/src/{source,domain,store,projection,api}`, `backend/migrations`, `backend/tests`, `frontend/src/{api,model,hooks,components}`, Phase 02 CONTEXT/RESEARCH and ROADMAP.  
**Files scanned:** 28 target files plus migration, projection, app, route, client, component and test-support analogs.  
**Pattern extraction date:** 2026-07-14
