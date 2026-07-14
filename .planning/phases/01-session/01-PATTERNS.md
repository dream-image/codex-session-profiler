# Phase 1: 安全 Session 目录 - Pattern Map

**Mapped:** 2026-07-14
**Files classified:** 54 path entries
**Repository analogs found:** 0 / 56
**External baselines:** Cargo binary scaffold, Vite `react-ts` scaffold, `01-RESEARCH.md`

## Repository Reality

- 仓库当前只有规划资料和 `AGENTS.md`；不存在 `backend/`、`frontend/`、`scripts/` 或任何实现代码。
- 因此没有可复制的仓库内 imports、模块布局、错误处理、测试或 UI 约定，也不能声称存在行号级 analog。
- 下文的 “Cargo scaffold” 和 “Vite scaffold” 是生成器所有的外部基线；“Research blueprint” 是已研究的目标约束，均不计入 repository analog。
- 所有实现文件都是 **new-project gap**。执行时必须先生成脚手架，再在生成产物上修改，禁止预先手写同名脚手架文件。

## Generator-Owned Baseline

| Order | Command | Generator-owned output | Planner rule |
|-------|---------|------------------------|--------------|
| 1 | `cargo new --bin backend` | 至少生成 `backend/Cargo.toml`、`backend/src/main.rs`；VCS 辅助文件由当前 Cargo 和父仓库环境决定 | 先执行命令，再用 `cargo add` 修改 manifest；不得手写基线 |
| 2 | 先确认 registry current 仍为 `create-vite@9.1.1` 并审计该 exact tarball 的 `template-react-ts/package.json`，再执行 `npm create vite@9.1.1 frontend -- --template react-ts` | 生成 `frontend/package.json`、TypeScript/Vite/Oxlint 配置、`index.html`、`src/main.tsx`、`src/App.tsx`、样式和模板资源 | 安装命令必须使用获批 exact 版本；tarball scripts/direct ranges 与计划 contract 不一致时停止，禁止退回 `@latest` |
| 3 | `npm --prefix frontend install --package-lock-only --ignore-scripts` 审计后执行 `npm --prefix frontend ci --ignore-scripts` | 先生成 approved `frontend/package-lock.json`，再安装 exact graph | 在任何 package code 落地前精确核对 manifest scripts/ranges、lockfileVersion/root entry、direct version、`resolved == dist.tarball`、exact integrity、exact normalized official repository 和 preinstall/install/postinstall |

Vite 的演示资源可在应用界面替换后删除；不要把模板 logo 当成长期架构文件。

Approved `create-vite@9.1.1` template contract: `lint="oxlint"`; dependencies `react:^19.2.7`, `react-dom:^19.2.7`; dev dependencies `@types/node:^24.13.2`, `@types/react:^19.2.17`, `@types/react-dom:^19.2.3`, `@vitejs/plugin-react:^6.0.3`, `oxlint:^1.71.0`, `typescript:~6.0.2`, `vite:^8.1.1`. The 2026-07-14 approved lock resolution is React 19.2.7, types packages 24.13.3/19.2.17/19.2.3, plugin-react 6.0.3, Oxlint 1.74.0, TypeScript 6.0.3, and Vite 8.1.4; any later resolution drift blocks execution and requires refreshed approval.

## File Classification

### Backend

| New/Modified File | Role | Data Flow | Pattern Assignment | Match Quality |
|-------------------|------|-----------|--------------------|---------------|
| `backend/Cargo.toml` | config | build/dependency | Cargo scaffold；之后只用 `cargo add` 加入 Phase 1 依赖 | external scaffold |
| `backend/src/main.rs` | composition root | startup | Cargo scaffold → thin binary，只调用 library 启动入口 | external scaffold |
| `backend/src/lib.rs` | provider | request-response + event-driven | 公开可测试的 `run`/application assembly 边界 | new-project gap |
| `backend/src/app.rs` | provider | startup + request-response | listener、router、writer、scanner、static service 的装配 | new-project gap |
| `backend/src/config.rs` | config | file-I/O + startup | CODEX_HOME、Application Support、static root、端口解析 | new-project gap |
| `backend/src/domain/mod.rs` | provider | transform | 只导出纯领域类型，不依赖 Axum/SQLx/Codex raw DTO | new-project gap |
| `backend/src/domain/normalized_event.rs` | model | event-driven + transform | 版本化 allowlist 事实 envelope 和 typed payload | new-project gap |
| `backend/src/domain/session.rs` | model | CRUD + transform | catalog、scan state、ignored record、revision 领域类型 | new-project gap |
| `backend/src/privacy/mod.rs` | utility | transform | `SafeTitle` 与 privacy projection；首次 await 前丢弃 raw | new-project gap |
| `backend/src/source/mod.rs` | service/port | event-driven + file-I/O | object-safe `SourceAdapter` 端口，只能输出安全事件 | new-project gap |
| `backend/src/source/codex_catalog.rs` | service/adapter | batch + file-I/O | 只读扫描 session_index、plain/zstd rollout | new-project gap |
| `backend/src/store/mod.rs` | provider/store | CRUD + event-driven | store handle、`StoreCommand`、writer/read side 装配 | new-project gap |
| `backend/src/store/writer.rs` | store | event-driven + CRUD | 单一 SQLite 写连接、事务、revision、WAL checkpoint | new-project gap |
| `backend/src/store/queries.rs` | store | request-response + CRUD | 只读 pool 查询已提交 projection | new-project gap |
| `backend/src/projection/mod.rs` | service | transform | projection 端口与可重放入口 | new-project gap |
| `backend/src/projection/session_catalog.rs` | service | event-driven + transform | 从 normalized facts 维护 session_catalog | new-project gap |
| `backend/src/api/mod.rs` | route/provider | request-response | `/api/v1` router 与 static fallback | new-project gap |
| `backend/src/api/dto.rs` | model | request-response + transform | 脱敏 API DTO；不复用 DB row/raw source 类型 | new-project gap |
| `backend/src/api/security.rs` | middleware | request-response | exact Host/Origin、no CORS、mutation token、body limit | new-project gap |
| `backend/src/api/handlers.rs` | controller | request-response + CRUD | atomic catalog/delete/clear/restore handlers | new-project gap |
| `backend/migrations/0001_phase1.sql` | migration | CRUD | facts、catalog、ignored、app_state 的初始 schema | new-project gap |

### Frontend

| New/Modified File | Role | Data Flow | Pattern Assignment | Match Quality |
|-------------------|------|-----------|--------------------|---------------|
| `frontend/package.json` | config | build/dependency | Vite scaffold，不增加 Router/状态库/组件库 | external scaffold |
| `frontend/package-lock.json` | config | build/dependency | `npm install --package-lock-only --ignore-scripts` 生成候选 graph，exact audit 后供 `npm ci --ignore-scripts` 安装 | external scaffold |
| `frontend/tsconfig.json` | config | build | 保持 Vite scaffold project references | external scaffold |
| `frontend/tsconfig.app.json` | config | build | 保持 scaffold browser TypeScript 配置 | external scaffold |
| `frontend/tsconfig.node.json` | config | build | 保持 scaffold Vite config TypeScript 配置 | external scaffold |
| `frontend/.oxlintrc.json` | config | validation | 保持 scaffold Oxlint 规则 | external scaffold |
| `frontend/vite.config.ts` | config | build | 保持 scaffold；发布态由 Rust 同源服务 `dist/` | external scaffold |
| `frontend/index.html` | config/view | request-response | Vite HTML entry，仅更新产品 metadata | external scaffold |
| `frontend/src/main.tsx` | provider | request-response | 保持 scaffold React root，只挂载 `App` | external scaffold |
| `frontend/src/App.tsx` | component | request-response + CRUD | 页面编排；业务排序和隐私规则不在此实现 | external scaffold → modify |
| `frontend/src/model/catalog.ts` | model | request-response | API discriminated unions 和脱敏 DTO | new-project gap |
| `frontend/src/api/client.ts` | service | request-response + CRUD | same-origin fetch、typed errors、内存 CSRF token | new-project gap |
| `frontend/src/hooks/catalogPolling.ts` | service/state | polling + request-response | framework-free controller；injectable fetch/scheduler，便于无新框架的行为验证 | new-project gap |
| `frontend/src/hooks/useSessionCatalog.ts` | hook/store | polling + request-response | 扫描期 500ms 短轮询，终态停止，mutation 后刷新 | new-project gap |
| `frontend/src/model/catalogPresentation.ts` | model/presentation | transform | 四类 terminal state 的纯、闭合 presentation mapping | new-project gap |
| `frontend/src/components/CatalogStatus.tsx` | component | request-response | 解析后 CODEX_HOME、状态、进度和 discovered count | new-project gap |
| `frontend/src/components/SessionList.tsx` | component | request-response | 按 API 顺序渲染目录，不在前端重排 | new-project gap |
| `frontend/src/components/SessionCard.tsx` | component | request-response | 标题、创建/最近活动时间、短 ID、删除入口 | new-project gap |
| `frontend/src/components/CatalogEmptyState.tsx` | component | request-response | 四类空/错误状态的闭合分支 | new-project gap |
| `frontend/src/components/DeleteSessionDialog.tsx` | component | CRUD | 显示标题/短 ID，确认后按 recordId 删除 | new-project gap |
| `frontend/src/components/ClearSessionsDialog.tsx` | component | CRUD | 显示数量，要求精确输入“清空” | new-project gap |
| `frontend/src/components/IgnoredSessionsPanel.tsx` | component | CRUD | 显示短 ID/忽略时间并显式重新导入 | new-project gap |
| `frontend/src/App.css` | style | presentation | 替换 scaffold demo 样式，负责页面/弹窗/状态布局 | external scaffold → modify |
| `frontend/src/index.css` | style | presentation | 全局 token、reset、可访问焦点与基础排版 | external scaffold → modify |

### Verification and Operations

| New/Modified File | Role | Data Flow | Pattern Assignment | Match Quality |
|-------------------|------|-----------|--------------------|---------------|
| `backend/tests/catalog_discovery.rs` | test | batch + file-I/O | SRC-01：home fallback、plain/zstd、标题优先级、四类状态 | new-project gap |
| `backend/tests/record_management.rs` | test | CRUD + event-driven | HIST-03：delete/clear/restore、ignore、重扫、源文件不变 | new-project gap |
| `backend/tests/privacy_boundary.rs` | security test | transform + persistence | PRIV-01：canary 不进入 channel/DB/WAL/log/API | new-project gap |
| `backend/tests/loopback_server.rs` | security test | request-response | PRIV-02：127.0.0.1、Host/Origin/token/no-CORS | new-project gap |
| `backend/tests/walking_skeleton.rs` | integration test | source + CRUD + request-response | 首个 source→SQLite→API 可执行行为合同 | new-project gap |
| `backend/tests/catalog_snapshot.rs` | concurrency test | request-response + CRUD | terminal commit 与 catalog snapshot 的单 revision 一致性 | new-project gap |
| `backend/tests/support/mod.rs` | runtime fixture/harness | file-I/O + process | 每个测试在 temp root 运行时生成 plain/zstd/session_index/canary 树，不提交 fixture data files | new-project gap |
| `scripts/run-local` | utility | process orchestration | build frontend、传 static override、cargo run；单命令启动 | new-project gap |
| `scripts/smoke-e2e` | integration script | source + HTTP + static | `walking-skeleton`、`frontend-behavior`、`management` 与顺序 `all` dispatcher | new-project gap |

## Pattern Assignments

### Scaffold-owned files

**Applies to:** `backend/Cargo.toml`, `backend/src/main.rs`, all Vite baseline files.

The only copy pattern is the generator itself:

```bash
cargo new --bin backend
npm create vite@9.1.1 frontend -- --template react-ts
npm --prefix frontend install --package-lock-only --ignore-scripts
npm --prefix frontend ci --ignore-scripts
```

Do not write a handcrafted substitute. After generation:

- Add Rust dependencies through `cargo add --manifest-path backend/Cargo.toml ...`.
- Preserve scaffold-resolved frontend versions and lockfile.
- Replace demo UI only after `src/App.tsx` exists.
- Keep frontend static resources separate from the Rust executable.

### Composition and dependency direction

**Applies to:** `main.rs`, `lib.rs`, `app.rs`, `config.rs`, every backend module.

```text
main
  -> lib/app composition
     -> api -> store queries / StoreCommand sender
     -> source adapter -> privacy -> domain event -> StoreCommand sender
     -> projection (invoked only by writer transaction)

domain/privacy <- no Axum or SQLx dependency
source          <- no API dependency
api             <- no raw source DTO or rollout parser
frontend        <- only /api/v1 DTO
```

- `main.rs` is a thin binary boundary using `anyhow`; library modules expose typed `thiserror` errors.
- `app.rs` owns task lifetime and preserves the successfully bound listener.
- `config.rs` selects `CODEX_HOME` first, otherwise expanded `~/.codex`; it converts the candidate to an absolute normalized path, filesystem-canonicalizes only an existing directory, and retains a missing candidate so API can show the attempted path with `MissingDirectory`. This root stays in memory; app data comes from `dirs::data_dir()/Codex Session Profiler`.
- A handler must never construct a source adapter or execute write SQL directly.

### Privacy before concurrency

**Applies to:** `privacy/mod.rs`, `source/codex_catalog.rs`, `domain/normalized_event.rs`.

`01-RESEARCH.md` provides the only concrete implementation blueprint in the repository context:

```rust
pub struct SafeTitle(String);

impl SafeTitle {
    pub fn from_session_index_thread_name(thread_name: &str) -> Option<Self> {
        let scrubbed = thread_name
            .chars()
            .map(|character| if character.is_control() { ' ' } else { character })
            .collect::<String>();
        let normalized = scrubbed.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut chars = normalized.chars();
        let first_120 = chars.by_ref().take(120).collect::<String>();
        let title = if chars.next().is_some() {
            first_120.chars().take(119).chain(std::iter::once('…')).collect()
        } else {
            first_120
        };
        (!title.is_empty()).then_some(Self(title))
    }
}
```

Contract:

1. Raw JSON/string types remain private to `codex_catalog.rs` and never implement/export a queue payload.
2. Title priority is latest `session_index.jsonl` explicit name → date/time + short ID. `user_message`, prompt, preview and first-user-message fields are never title sources, regardless of length or truncation.
3. The raw line/buffer is dropped before the first `await` that can enqueue, trace or persist.
4. `SourceAdapter` emits only `NormalizedEvent`; its channel type cannot be `String` or `serde_json::Value`.
5. Never use `state_5.sqlite.title` as title input.

### Discovery adapter

**Applies to:** `source/mod.rs`, `source/codex_catalog.rs`, `config.rs`.

- Scan only fixed `sessions/YYYY/MM/DD/rollout-*.jsonl[.zst]` and `archived_sessions/rollout-*` shapes under an existing canonical root; a missing root is not canonicalized and instead publishes `MissingDirectory` with its absolute normalized in-memory display candidate.
- Do not follow symlinks and do not call `read_to_string` on an entire rollout.
- Bound each line; unknown fields/types are ignored by small serde DTOs.
- Process unarchived candidates first, then mtime descending; “active” in Phase 1 means unarchived, not currently executing.
- Run zstd streaming decode in `spawn_blocking`.
- Publish scan states `Resolving → Enumerating → Scanning → Complete` or one typed terminal state: `MissingDirectory`, `NoSessions`, `PermissionDenied`, `IncompatibleFormat`.
- Submit small safe batches so `discovered`, `examined`, and `revision` can advance incrementally.
- `CatalogScanHandle` assigns monotonically increasing generations. A request arriving while generation `g` is active targets at least `g + 1`; its waiter resolves only after that subsequent full generation's terminal state transaction commits.
- Startup commits a non-terminal snapshot first, starts the retained listener/API/static service and browser readiness second, then requests `ScanReason::Startup` in the background. A barrier test must observe progress and partial sessions before terminal completion.

### Single-writer store and replayable projection

**Applies to:** migration, `store/*`, `projection/*`.

```text
NormalizedEvent / control command
          |
          v
bounded mpsc<StoreCommand>
          |
          v
exclusive SqliteConnection
          |
          +-- transaction: facts + projection + app_state.revision
          |
          v
read-only SQLx pool -> API snapshot
```

Required command semantics:

| Command | One-transaction behavior |
|---------|--------------------------|
| ingest | 在事务内重新查询 `ignored_sessions`；已忽略则无副作用返回，否则 idempotent fact insert/upsert → catalog projection update → revision + 1 |
| delete one | insert ignore marker → delete catalog row → delete facts → revision + 1 |
| clear all | 在 `ScanQuiescenceLease` 内等待 active generation terminal/queue acks → insert ignore marker for every completed-generation known source ID → clear catalog/facts → advance generation fence → revision + 1 |
| restore | delete one ignore marker → revision + 1；commit 后通过同一 `CatalogScanHandle` 请求 rescan，若 generation 正 active 则等待下一 full generation |
| scan state | update generation-aware safe scan snapshot → revision + 1；terminal completion 只能在 commit 后通知 waiter |

`store/mod.rs` 在 01-05 锁定 management message contract，后续实现只消费：`StoreReply<T> = Result<T, StoreError>`、`ClearAllPayload { confirmation: ClearConfirmation, expected_revision: u64, expected_count: u64 }`、`RestorePayload { ignored_id: IgnoredId }`、`CommitAck { revision: u64 }`、`ClearAllAck { revision: u64, cleared_count: u64 }`、`ClearAllConflict { current_revision: u64, current_count: u64 }`、`ClearAllResult::{Committed(ClearAllAck), Conflict(ClearAllConflict)}`、`RestoreAck { revision: u64, restored_ignored_id: IgnoredId }`。exact variants 是 `ClearAll { payload: ClearAllPayload, reply: oneshot::Sender<StoreReply<ClearAllResult>> }` 与 `Restore { payload: RestorePayload, reply: oneshot::Sender<StoreReply<RestoreAck>> }`。`ClearConfirmation::parse_exact` 只接受精确 `清空`；success reply 只在 commit 后发送，conflict 不写数据且保留当前 revision/count 语义。

writer 还在 01-05 提供 behavior-neutral injection seam：`#[doc(hidden)]` public async `PreCommitBarrier::before_terminal_commit`、立即返回的 `NoopPreCommitBarrier`、`WriterOptions::default()` 与 `#[doc(hidden)] spawn_single_writer_with_options`。production `spawn_single_writer` 始终使用 default no-op，其他 production caller 不使用 options entrypoint；deterministic integration test 可注入 barrier，在 terminal state/projection/completed generation/revision 已写入但 COMMIT 尚未发生时暂停，且 seam 不携带 path、正文或 source identity。

Migration ownership:

- `normalized_events`: typed serialized safe payload only; idempotency key includes source kind/session/event/revision.
- `session_catalog`: local recordId, internal source ID, display short ID, SafeTitle, timestamps, archived flag, revision.
- `ignored_sessions`: ignoredId, internal source ID, short ID, ignored time; no title/path/snapshot.
- `app_state`: projection version, revision, accepted/completed scan generations, generation fence, safe scan state/counts.

Connection options must explicitly enable foreign keys, busy timeout, WAL and secure delete. Post-delete/clear cleanup runs only after commit. API/source modules receive handles, not writable pools. Query side opens one SQLite read transaction and returns one path-free `CatalogDbSnapshot` containing scan state, sessions, ignored records and the single revision observed by that transaction. The resolved CODEX_HOME root remains in-memory in `AppConfig`/`ApiState` and is attached only when the API DTO is composed.

### Versioned loopback API

**Applies to:** `api/*`, `app.rs`, `frontend/src/api/client.ts`.

| Method | Path | Safe contract |
|--------|------|---------------|
| GET | `/api/v1/catalog` | one atomic envelope: database revision, per-process serverInstanceId, resolvedCodexHome, generation-aware scan state/counts, sorted sessions, ignored records and in-memory mutation token |
| DELETE | `/api/v1/sessions/{recordId}` | Axum 0.8 brace template; local recordId path only; JSON body is exact `{}`; no source ID/path |
| POST | `/api/v1/sessions/clear` | bounded JSON has only confirmation/expectedRevision/expectedCount; confirmation must equal `清空` |
| POST | `/api/v1/ignored/{ignoredId}/restore` | Axum 0.8 brace template; local ignoredId path only; JSON body is exact `{}`; removes marker and requests explicit rescan |

All mutations use relative same-origin URLs and require `X-Codex-Profiler-Token` plus `Content-Type: application/json`. Do not configure CORS. Validate exact Host and browser-supplied Origin against the actual `127.0.0.1:port`; reject non-JSON or wrong-shape mutation bodies and enforce body limits.

`01-RESEARCH.md` supplies the loopback ownership blueprint:

```rust
async fn bind_loopback(start: u16) -> std::io::Result<tokio::net::TcpListener> {
    for port in start..=u16::MAX {
        match tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrNotAvailable,
        "no loopback port available",
    ))
}
```

Pass this exact listener to Axum; derive the browser URL from `listener.local_addr()`. Serve the separate Vite `dist/` directory with `tower_http::ServeDir`. `/usr/bin/open` failure prints the fixed local URL and does not stop the server.

### React catalog slice

**Applies to:** `App.tsx`, `model/catalog.ts`, `api/client.ts`, `useSessionCatalog.ts`, components.

- `model/catalog.ts` mirrors only public DTOs and models scan state as a discriminated union; it contains no raw Codex types.
- `api/client.ts` owns same-origin fetch of the single `/api/v1/catalog` envelope and keeps the mutation token in memory only.
- `hooks/catalogPolling.ts` owns the framework-free `CatalogPollController`: one in-flight fetch, injected scheduler, 500ms only for non-terminal states, stop/abort on terminal or dispose, and `(serverInstanceId, revision)` snapshot identity.
- `useSessionCatalog.ts` is the React adapter over that controller and refreshes after committed mutations; it never joins bootstrap/session requests. A backend restart replaces the in-memory mutation token even when the database revision is unchanged.
- `model/catalogPresentation.ts` exhaustively maps the four D-08 states, and `CatalogEmptyState.tsx` only renders that pure result. `scripts/smoke-e2e frontend-behavior` drives both pure contracts with a controlled snapshot sequence under 30 seconds without adding a test framework.
- `SessionList` renders API order. Backend owns “unarchived first, then updated descending” and short-ID collision expansion.
- `CatalogEmptyState` must exhaustively handle the four typed empty/error states; partial results stay visible with a warning rather than becoming empty.
- Delete confirmation displays title and short ID. Clear is disabled while scan state is non-terminal; confirmation displays terminal count and enables submit only for exact `清空`. If quiescence changes revision/count, API returns a safe conflict snapshot and UI clears the phrase so the user must confirm the new count again.
- Ignored records never expose old title. Re-import is an explicit restore action.
- No React Router, state library, component library or frontend test framework in Phase 1.

### Synthetic fixtures and verification

**Applies to:** `backend/tests/*`, fixture tree.

- Every fixture is synthetic. Never copy a real Codex session into the repository.
- Include unique canary prompt/reasoning/code/command/tool-output values so the privacy test can scan captured channel values, logs, API JSON, DB and WAL for absence.
- Discovery fixtures cover explicit index title, no-title fallback, duplicate index rename, short-ID collision, malformed/unknown line, oversized line, plain rollout and zstd archive. A short `user_message` canary must prove that even content shorter than the title limit is discarded and uses the non-content fallback.
- Record-management tests snapshot source files before mutation and prove they are byte-identical afterward.
- Server tests use the retained listener address and verify loopback binding plus rejected Host/Origin/token cases and absent wildcard CORS.
- Snapshot tests deterministically hold a terminal writer transaction open and prove readers observe either the complete previous envelope or the complete committed envelope, never a terminal state/session/revision mixture.
- Management tests deterministically enqueue stale ingest across delete/clear and pause a scan generation across restore; ignored rechecks must no-op stale events and restore must wait for the next full generation.

### Local runner

**Applies to:** `scripts/run-local`.

The script has one narrow responsibility:

```text
npm --prefix frontend run build
  -> set explicit development static-root override
  -> cargo run --manifest-path backend/Cargo.toml
```

It must not generate source files, infer release assets from the current working directory, or open a second browser itself; the Rust service opens the browser after it is ready.

## Shared Patterns

### Privacy allowlist

| Boundary | Allowed | Forbidden |
|----------|---------|-----------|
| queue | typed IDs, timestamps, flags, SafeTitle, schema/source/event metadata | raw JSON, prompt, reasoning, code, diff, command/args, tool output |
| SQLite/WAL | normalized safe fact, catalog projection, ignore marker, revision | arbitrary JSON blob, path, cwd, preview, first_user_message |
| logs/errors | static error code, type, count, elapsed time, title-present/truncated booleans | raw line, SafeTitle text, source path, parse payload |
| API/browser | one-revision catalog envelope, resolved CODEX_HOME, local record/ignored IDs, short ID, SafeTitle, timestamps, status/counts | complete source UUID, rollout path, raw compatibility error/content |

### Identity

- Full source session ID remains backend-internal.
- Mutations use a local opaque recordId/ignoredId, never short ID.
- Display short ID starts at 8 characters and expands only colliding items to 12.

### Error handling

- Library/module errors are closed typed enums with safe static messages/codes.
- `anyhow` is restricted to startup composition and must not add raw line/path/title context.
- One malformed candidate does not abort other candidates; root-level missing/permission/incompatible states are typed scan results.

### Time and ordering

- Persist UTC epoch milliseconds; format for display in React.
- API returns unarchived sessions first, then `updatedAt` descending with a deterministic recordId tie-breaker.
- Revision changes only in the writer transaction and becomes visible after commit.

### Dependency exclusions

Do not add root direct dependencies on `notify`, `futures-util`, `opentelemetry-proto` or `prost` in Phase 1. The resolved graph must also exclude `notify`, `opentelemetry-proto`, and `prost`; audited framework-transitive `futures-util` is allowed. Phase 1 must not introduce any of them to implement realtime/SSE/OTLP behavior.

## No Analog Found

| File Family | Reason | Planner Source |
|-------------|--------|----------------|
| Backend domain/privacy/source | No Rust source exists | `01-RESEARCH.md`: privacy-before-await and discovery patterns |
| Backend store/projection | No schema or repository implementation exists | `01-RESEARCH.md`: single writer, replayable projection, transaction semantics |
| Backend API/security | No Axum router or middleware exists | `01-RESEARCH.md`: versioned API and loopback controls |
| Frontend application files | No React application exists before scaffold | Vite output plus the React catalog pattern above |
| Integration/security tests | No test infrastructure or fixtures exist | `01-RESEARCH.md`: Validation Architecture |
| `scripts/run-local` | No operational scripts exist | D-13/D-14 and research runner contract |

## Metadata

**Analog search scope:** repository root excluding `.git`; all tracked/non-git files inspected by inventory
**Implementation files scanned:** 0
**Project skills found:** 0
**Pattern extraction date:** 2026-07-14
**Scaffold status:** not created; pattern map did not create or modify scaffold files
