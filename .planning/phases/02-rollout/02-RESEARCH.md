# Phase 2: 实时 Rollout 与来源健康 - Research

**Researched:** 2026-07-14
**Domain:** macOS Codex Desktop rollout JSONL ingestion, recovery, idempotent SQLite persistence, and source health projection
**Confidence:** HIGH

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Rollout 事件与 schema 兼容
- **D-01:** 未知事件跳过，不阻断来源；来源继续工作并显示兼容性告警。
- **D-02:** Phase 2 采集 session、turn、item 生命周期，以及工具类型、状态、时间戳等 allowlist 元数据；提示词、reasoning、代码、diff、命令参数和工具输出正文不得进入队列、日志、数据库或 API。
- **D-03:** 保留来源时间戳；使用文件路径、byte offset 和读取顺序作为稳定排序依据，并标记时钟异常。
- **D-04:** 坏行、未知事件和 schema 漂移累计结构化告警与计数，但不因单个解析问题阻断仍可用的来源。只有来源无法读取或整体不可用时才进入不可用状态。

### Tail、reconcile、重启恢复与去重
- **D-05:** 文件系统通知负责唤醒，短周期 reconcile 负责补漏、发现新文件，并处理 truncate、rename 和漏通知。
- **D-06:** 采集游标保存物理文件身份、byte offset、size/mtime；物理身份变化或 truncate 时安全重建，不能只依赖路径或修改时间。
- **D-07:** 使用稳定的 source session、event kind、source revision 生成幂等键；重复事件不新增，活跃文件与归档文件重复出现时保持单份事实，并允许归档状态安全升级。
- **D-08:** 只提交完整 JSONL 行及对应游标；不完整末行留待后续 append，应用中途退出或重启后从最后一次已提交位置继续。
- **D-09:** 活跃 `.jsonl` 按增量读取，冷归档 `.jsonl.zst` 顺序解压读取；归档和压缩不能改变事件身份或造成重复记录。

### 来源状态、延迟、断流与完整性
- **D-10:** session 和来源状态由后端根据 rollout 事件、文件活动时间、watcher/reconcile 结果和解析健康统一计算；React 只消费投影后的状态。
- **D-11:** 健康但暂时没有新事件显示 `idle`；只有文件不可读、watcher/reconcile 失败或来源消失才显示 `offline`。状态转换使用后端固定语义，具体阈值由实现和验证决定。
- **D-12:** 面板展示来源事件时间到本地提交时间的 ingest lag；无法可靠计算时显示 `unknown`，不能用不可靠时间猜测延迟。
- **D-13:** 后端提供结构化健康状态、告警类型和计数；单个 session 可以标记 `partial`，前端逐项展示数据可能不完整的原因。

### 多 session 选择与实时刷新
- **D-14:** 一次聚焦一个目标 session；目录更新通过 `recordId` 保持当前选择，目标被删除时才清空选择，不自动切换到其他 session。
- **D-15:** 沿用 Phase 1 已存在的 atomic catalog polling；后端只发布已提交快照，前端不解析原始 rollout 事件，也不新增 SSE/WebSocket 作为本阶段实时通道。
- **D-16:** 目标 session 暂时不可用时保留选择并显示 `offline/partial`；polling 失败时保留最后一个已提交快照，显示刷新失败或数据过期提示，并继续自动重试。

### the agent's Discretion
- 具体的 idle 时间阈值、自动重试退避和 reconcile 周期。
- `notify` watcher 的生命周期、漏通知补偿细节和 macOS 文件身份字段的具体实现。
- rollout DTO、健康状态 DTO、告警计数和内部表字段的命名，只要不违反上述 allowlist、隐私、幂等和状态语义。
- 具体的归档升级 SQL、游标事务组织和测试 fixture 结构。

### Deferred Ideas (OUT OF SCOPE)

- OTLP 精确 duration 和 rollout/OTLP identity merge — Phase 3。
- 五阶段分析、证据等级、互斥墙钟片段和未知区间 — Phase 4。
- 可交互时间线、缩放、跟随和历史详情 — Phase 5。
- 多 session 并排比较 — 属于 v2 comparison 能力，不纳入 Phase 2。
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| SRC-02 | 用户可以近实时看到 rollout 新事件，无需手动刷新或重新导入 session | 增量 `.jsonl` tail、notify 唤醒、周期 reconcile、commit 后 revision 与既有 polling 的组合。[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md] |
| SRC-04 | 用户可以看到每个数据源的启用状态、采集延迟、断流和兼容性状态 | 后端来源健康投影、lag 语义、结构化告警计数和 offline/partial 规则。[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md] |
| ANLY-06 | 数据延迟、缺失、重建、未知 schema、时钟异常或来源离线时，用户会看到明确警告 | 告警枚举、按来源/session 聚合、时钟校验和 truncate/rename 重建路径。[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md] |
| LIVE-01 | 用户可以在多个 session 中选择目标，并看到 collecting、active、idle、completed、partial 或 offline 状态 | 保留 `recordId` 选择、后端生命周期/可用性投影和既有 catalog snapshot polling。[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md] |
| HIST-02 | 应用重启后可以恢复采集进度，历史与实时事件不会重复 | 文件物理身份、offset/size/mtime 游标，事件与游标同一 SQLite 事务，稳定幂等键和 archive upgrade。[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md] |
</phase_requirements>

## Summary

Phase 1 的 source owner 已经提供串行扫描、有限 channel、`SafeEventSink` 和 managed generation；但当前 Codex adapter 仍从每个候选文件头部读取，只返回一个 `session_observed` 事实，当前 writer 也只按事件事务写入，没有 source cursor、逐行告警或来源健康模型。[VERIFIED: backend/src/source/mod.rs][VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: backend/src/store/writer.rs]

本阶段应把“文件观察”和“事实提交”拆成可恢复的最小单元：plain active rollout 从已提交 byte offset 继续，只有完整换行行才进入 allowlist parser；partial tail 留在文件外的内存状态，下一次 append 再尝试。`notify` 只负责唤醒，reconcile 负责发现漏通知、新文件、truncate、rename 和 archive/compression 变化。冷 `.jsonl.zst` 使用 zstd 的顺序 reader，不能把压缩 byte offset 当作可随机恢复的位置。[CITED: https://jsonlines.org/][CITED: https://docs.rs/notify/8.2.0/notify/][CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]

SQLite single writer 应在一个事务中提交：allowlist 后的 normalized events、source cursor、结构化 warning counters、projection 更新和新的 committed revision。唯一幂等键要覆盖 source session、event kind 和稳定 source revision；活跃文件与 archive 文件通过逻辑 session identity 合并，archive 只能安全升级既有事实而不能产生第二条记录。来源 health 与 session lifecycle 分离，才能同时表达“已完成但 partial”和“当前 offline 但保留最后快照”。[VERIFIED: backend/migrations/0001_phase1.sql][CITED: https://sqlite.org/lang_upsert.html][VERIFIED: 02-CONTEXT.md]

**Primary recommendation:** 使用一个长生命周期的 rollout ingestion owner，采用 `notify` wake-up + 低频 reconcile；以 `(logical source identity, physical file identity, byte offset)` 维护游标，以 `(source_session_id, event_kind, source_revision)` 做唯一幂等键，并在 single-writer 事务内原子提交事实、cursor、health 和 revision。[VERIFIED: 02-CONTEXT.md][VERIFIED: .planning/research/STACK.md]

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Rollout discovery, file identity, complete-line tail and schema allowlist | API / Backend | Database / Storage | Source adapter owns untrusted file parsing and must discard sensitive payload before the queue.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: AGENTS.md] |
| Cursor, event idempotency, archive upgrade and warning counters | Database / Storage | API / Backend | These values must survive restart and be committed atomically with accepted facts.[VERIFIED: backend/src/store/writer.rs][CITED: https://www.sqlite.org/lang_transaction.html] |
| Source health, session lifecycle, lag and partial/offline projection | API / Backend | Browser / Client | Health depends on file, watcher, reconcile, parse and commit evidence; React must consume the projected DTO.[VERIFIED: 02-CONTEXT.md] |
| Committed catalog snapshot and revision polling | API / Backend | Browser / Client | The backend publishes only committed snapshots; the existing client already retains the last snapshot on fetch failure.[VERIFIED: backend/src/store/queries.rs][VERIFIED: frontend/src/hooks/catalogPolling.ts] |
| Focused-session selection | Browser / Client | API / Backend | `recordId` is a UI selection identity; the backend supplies current records but must not silently switch the target.[VERIFIED: 02-CONTEXT.md][VERIFIED: frontend/src/model/catalog.ts] |

## User Constraints (from AGENTS.md)

- 不修改源代码；本阶段只产出研究 artifact。[VERIFIED: AGENTS.md][VERIFIED: user request]
- 不生成测试代码、README、使用说明或额外示例代码；研究文档只能描述验证缺口和计划约束。[VERIFIED: AGENTS.md]
- 只做明确要求的 Phase 02 研究，不扩展 OTLP、五阶段分析、时间线或比较能力。[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md]
- Rust 实现必须遵循 Rust 惯用写法和项目已有 single-writer/allowlist 边界。[VERIFIED: AGENTS.md][VERIFIED: backend/src/store/writer.rs]

## Project Constraints (from AGENTS.md)

- 技术栈固定为 Rust backend + React frontend，完全本地运行，首版只支持 macOS Codex Desktop。[VERIFIED: AGENTS.md]
- 不能让 prompt、reasoning、代码、diff、命令参数或工具输出正文进入队列、日志、数据库或 API；source ingress 必须先做 allowlist 投影。[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md]
- Phase 1 已建立 `SourceAdapter → NormalizedEvent → SQLite single-writer → projection → versioned API → React` 边界；Phase 02 只能增量扩展这些边界。[VERIFIED: 02-CONTEXT.md]
- GSD workflow 要求通过阶段工作流写入规划 artifact；本文件由本次 phase research 流程生成。[VERIFIED: AGENTS.md]

## Standard Stack

### Core

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| Rust | 1.96.0 local | Async source owner, bounded parsing, health projection | 当前后端 toolchain；与项目锁定的 SQLx 0.9.0 兼容。[VERIFIED: local `rustc --version`][VERIFIED: .planning/research/STACK.md] |
| `tokio` | 1.52.3 | Long-lived watcher/reconcile tasks, bounded channels and async store boundary | 已在 backend manifest 中固定，且现有 source owner 使用 Tokio task/channel。[VERIFIED: backend/Cargo.toml][VERIFIED: backend/src/source/mod.rs] |
| `serde` / `serde_json` | 1.0.228 / 1.0.150 | Envelope DTO and allowlist parsing | 已有 parser 使用 typed DTO、`IgnoredAny` 和 unknown fallback；避免把 raw JSON 传入 domain。[VERIFIED: backend/Cargo.toml][VERIFIED: backend/src/source/codex_catalog.rs] |
| SQLx + SQLite | SQLx 0.9.0 | Durable cursor, idempotent events, warnings, projection and revision | 已有 WAL single writer；SQLite transaction gives the required atomic commit boundary。[VERIFIED: backend/Cargo.toml][VERIFIED: backend/src/store/writer.rs][CITED: https://www.sqlite.org/lang_transaction.html] |

### Supporting

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `notify` | 8.2.0 | macOS filesystem change wake-up | 新增 direct dependency；watch `sessions`/`archived_sessions`, debounce and enqueue reconcile. Pin 8.2.0 to the project stack even though crates.io currently lists 9.0.0-rc.4 as latest.[VERIFIED: crates.io][CITED: https://docs.rs/notify/8.2.0/notify/] |
| `zstd` | 0.13.3 | Sequential read of cold `.jsonl.zst` archives | 已在 backend manifest；use only for archive/backfill, never active append tail.[VERIFIED: backend/Cargo.toml][VERIFIED: crates.io][CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| `chrono` | 0.4.45 | RFC3339 source timestamp parsing and UTC comparison | 已有 timestamp parsing；extend with clock-skew/invalid-time classification.[VERIFIED: backend/Cargo.toml][VERIFIED: backend/src/source/codex_catalog.rs] |
| `tracing` / `tracing-subscriber` | 0.1.44 / 0.3.23 | Redacted structured diagnostics | Record counts and identifiers only; never interpolate raw rollout lines.[VERIFIED: backend/Cargo.toml][VERIFIED: AGENTS.md] |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `notify` wake-up plus reconcile | Pure polling | Pure polling misses the low-latency path and scans unnecessarily; use only as a test fallback or if watcher construction fails.[CITED: https://docs.rs/notify/8.2.0/notify/][VERIFIED: 02-CONTEXT.md] |
| Sequential `zstd::stream::read::Decoder` | Decompress the full archive into memory | Full materialization violates bounded ingestion for large history; sequential reader matches the archive-only cold path.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| Project-owned cursor and event tables | Codex `state_5.sqlite` | Codex state schema is outside the profiler contract and lacks the profiler’s normalized event/health boundary; keep it read-only or unused.[VERIFIED: .planning/research/STACK.md] |
| Physical identity plus size/mtime | Path or mtime alone | Path changes during archive/rename and mtime can repeat; path/mtime alone cannot distinguish replacement safely.[VERIFIED: 02-CONTEXT.md][CITED: https://doc.rust-lang.org/stable/std/os/unix/fs/trait.MetadataExt.html] |

**Installation:**

```bash
cargo add notify@=8.2.0
```

`zstd`, `serde`, `serde_json`, `sqlx`, `tokio`, `chrono` and tracing dependencies already exist in `backend/Cargo.toml`; do not add duplicate packages.[VERIFIED: backend/Cargo.toml]

**Version verification:** `notify@8.2.0` and `zstd@0.13.3` were checked with `cargo info` on 2026-07-14; the registry reports `notify` latest as `9.0.0-rc.4`, so the project’s exact pin is intentional.[VERIFIED: crates.io]

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| `notify` | crates.io | about 11 years 7 months; published 2014-12-20 | 2,623,112 weekly | github.com/notify-rs/notify | OK | Approved for new direct dependency.[VERIFIED: package-legitimacy][VERIFIED: cargo info] |
| `zstd` | crates.io | about 10 years 5 months; published 2016-02-22 | 5,062,146 weekly | github.com/gyscos/zstd-rs | OK | Existing dependency; retain.[VERIFIED: package-legitimacy][VERIFIED: cargo info] |

**Packages removed due to [SLOP] verdict:** none.[VERIFIED: package-legitimacy]
**Packages flagged as suspicious [SUS]:** none.[VERIFIED: package-legitimacy]

## Architecture Patterns

### System Architecture Diagram

```text
active sessions/YYYY/MM/DD/*.jsonl ─┐
                                     ├─> notify wake-up ─┐
archived_sessions/*.jsonl[.zst] ─────┘                  │
                                                       v
                                            bounded reconcile request
                                                       │
                                                       v
                              stat identity + size/mtime + durable cursor
                                  │             │                 │
                         append from offset    │                 └─ identity changed/shrunk
                                  │             │                                │
                                  v             v                                v
                         complete JSONL line  archive sequential reader     reset/rebuild
                                  │             │                                │
                                  └──────┬──────┴────────────────────────────────┘
                                         v
                              privacy allowlist + tolerant DTO parser
                                  │                 │
                         known lifecycle event   bad/unknown/oversized line
                                  │                 │
                                  v                 v
                           bounded safe queue   warning counter / partial
                                  │
                                  v
                    SQLite single-writer transaction
              event upsert + cursor + health + projection + revision
                                  │
                                  v
                         committed catalog snapshot
                                  │
                                  v
                       existing atomic React polling
                         ├─ selected session state
                         └─ source health and warnings

unreadable source / watcher failure / reconcile failure ─────────────> offline
valid source with no new event ──────────────────────────────────────> idle
```

The diagram is a responsibility/data-flow model, not a file listing; all browser-visible state must come from a committed backend snapshot.[VERIFIED: 02-CONTEXT.md][VERIFIED: frontend/src/hooks/catalogPolling.ts]

### Recommended Project Structure

```text
backend/src/source/
├── mod.rs                 # existing owner, sink and scan serialization boundary
├── codex_catalog.rs       # existing discovery/allowlist adapter; evolve into rollout reader
├── rollout_tail.rs        # plain-file cursor, complete-line reader and archive handoff
├── source_health.rs       # warning aggregation and backend health semantics
└── watcher.rs             # notify lifecycle, debounce and reconcile wake-up
backend/src/domain/
├── normalized_event.rs    # lifecycle event variants and stable source revision
└── source_health.rs       # serializable health/lag/warning value model
backend/src/store/
├── writer.rs              # single transaction for event/cursor/health/revision
└── queries.rs             # committed catalog/source-health snapshot
backend/migrations/
└── 0002_rollout.sql       # cursor, warning and lifecycle schema evolution
frontend/src/
├── model/catalog.ts       # versioned health/session DTO types
├── hooks/catalogPolling.ts # existing last-snapshot/retry lifecycle
└── ...                    # selected-session status presentation
```

The names above are planning boundaries, not required filenames; preserve the existing adapter, store, projection and API ownership rather than introducing a second ingestion pipeline.[VERIFIED: 02-CONTEXT.md][VERIFIED: backend/src/source/mod.rs][VERIFIED: backend/src/store/writer.rs]

### Pattern 1: Complete-Line Cursor Commit

**What:** Open plain JSONL, verify the saved physical identity and current size, seek to the last committed byte offset, accumulate bytes through `\n`, parse only that complete line, send only the normalized allowlist event, then commit event/cursor/warnings/projection/revision in one transaction.[CITED: https://jsonlines.org/][VERIFIED: 02-CONTEXT.md]

**When to use:** Every active `.jsonl` reconcile and every restart recovery.[VERIFIED: 02-CONTEXT.md]

**Required invariants:**

- The persisted offset is the end byte of the last line whose event and cursor transaction committed; advance neither before the writer ack nor after a failed transaction.[VERIFIED: 02-CONTEXT.md]
- A non-terminated active suffix is not a bad line; retain it for a later append. A bounded oversized line must be consumed through its newline and counted as a warning without entering the queue.[CITED: https://jsonlines.org/][VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: 02-CONTEXT.md]
- On `size < committed_offset`, physical identity change, or a failed identity check, create a rebuild path that starts from zero and relies on event idempotency; never seek beyond the current file size.[VERIFIED: 02-CONTEXT.md]

### Pattern 2: Logical Identity Across Active, Rename and Archive

**What:** Keep logical session identity derived from the source session/thread ID and filename UUID separate from physical file identity. Use physical identity (`st_dev` + `st_ino` or the chosen macOS file-id), byte offset, size and mtime/mtime-ns for cursor safety; use logical identity plus event kind/source revision for deduplication.[CITED: https://doc.rust-lang.org/stable/std/os/unix/fs/trait.MetadataExt.html][VERIFIED: 02-CONTEXT.md]

**When to use:** When a rollout moves from `sessions/YYYY/MM/DD` to `archived_sessions`, when `.jsonl` and `.jsonl.zst` coexist during a transition, or when a path is replaced/truncated.[VERIFIED: .planning/research/STACK.md][VERIFIED: 02-CONTEXT.md]

**Implementation decision:** Store a canonical source key that does not contain the current path. Treat path as a locator; treat physical identity as the current cursor binding; treat source session ID/event kind/source revision as the fact identity.[VERIFIED: 02-CONTEXT.md]

### Pattern 3: Notify as Wake-Up, Reconcile as Authority

**What:** Keep the watcher alive in a dedicated task, watch both source roots recursively when present, debounce/coalesce callbacks into one bounded reconcile request, and run a periodic reconcile even when no callback arrives.[CITED: https://docs.rs/notify/8.2.0/notify/][VERIFIED: 02-CONTEXT.md]

**When to use:** Startup, every watcher event, root creation/removal, watcher error, and a short fixed interval.[VERIFIED: 02-CONTEXT.md]

**Implementation decision:** A watcher error marks source health degraded and triggers reconcile; only a confirmed unreadable/missing source or persistent watcher/reconcile failure maps to `offline`. A no-change successful reconcile maps to `idle`, not offline.[VERIFIED: 02-CONTEXT.md]

### Pattern 4: Tolerant Envelope, Strict Privacy Projection

**What:** Decode only the small envelope and allowlisted lifecycle fields; unknown event discriminants, unknown fields and missing optional fields do not abort the file. The raw line may exist only in the bounded parser buffer and must not be sent to `SafeEventSink`, tracing, SQLite or HTTP.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: 02-CONTEXT.md]

**When to use:** Every rollout line, including known event kinds with new fields and lines that fail JSON/schema parsing.[VERIFIED: 02-CONTEXT.md]

**Implementation decision:** Counters and warnings must identify category and safe source/session identity only: `invalid_json`, `oversized_line`, `unknown_event`, `schema_missing_field`, `clock_anomaly`, `rebuild`, `duplicate`, `archive_upgrade`, `source_offline`. Never include the raw line or sensitive field values.[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md]

### Pattern 5: Orthogonal Lifecycle and Health

**What:** Store lifecycle (`collecting`, `active`, `idle`, `completed`) separately from completeness/availability (`healthy`, `partial`, `offline`) and expose warning/lag fields in the same committed DTO. This preserves useful facts such as a completed session whose source was partial.[VERIFIED: 02-CONTEXT.md]

**When to use:** Session list projection, selected-session detail projection and source-level health panel.[VERIFIED: .planning/REQUIREMENTS.md][VERIFIED: 02-CONTEXT.md]

**Recommended semantics:** `active` requires recent successful evidence; `idle` requires a readable/healthy source with no new event; `partial` requires accepted data plus a completeness/compatibility warning; `offline` requires a hard source/watch/reconcile failure. Never infer offline from silence alone.[VERIFIED: 02-CONTEXT.md][ASSUMED: recommended threshold values remain implementation discretion]

### Anti-Patterns to Avoid

- **Full-file reread on every notification:** duplicates work and makes latency grow with history; read from the committed cursor and let reconcile repair missed events.[VERIFIED: backend/src/source/codex_catalog.rs][CITED: https://docs.rs/notify/8.2.0/notify/]
- **Timestamp-only source revision:** current adapter derives `source_revision` from `occurred_at_ms`, so two valid events can collide in the existing unique key; use ordinal/line order when available and byte offset as the deterministic fallback.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: backend/migrations/0001_phase1.sql][VERIFIED: 02-CONTEXT.md]
- **`INSERT OR IGNORE` without archive upgrade:** current writer rolls back on duplicate and cannot upgrade `archived=false` to `archived=true`; use an explicit conflict update that never changes logical identity.[VERIFIED: backend/src/store/writer.rs][VERIFIED: 02-CONTEXT.md]
- **Treating EOF partial bytes as a permanent parse error:** current bounded reader returns a line-like result at EOF even without newline; active tailing must distinguish transient suffix from malformed complete line.[VERIFIED: backend/src/source/codex_catalog.rs][CITED: https://jsonlines.org/]
- **Using file mtime as event time:** mtime is file activity metadata, not a reliable source event timestamp; preserve source timestamp and return lag `unknown` for invalid/clock-anomalous values.[VERIFIED: 02-CONTEXT.md][CITED: https://doc.rust-lang.org/stable/std/os/unix/fs/trait.MetadataExt.html]
- **Putting health decisions in React:** it breaks snapshot consistency and duplicates source semantics; backend must own state transitions and React renders DTOs.[VERIFIED: 02-CONTEXT.md]

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Filesystem event delivery | A custom macOS FSEvents binding | `notify` 8.2.0 plus reconciliation | The crate provides platform watcher selection and recursive watch API; delivery is still advisory, so pair it with reconcile.[CITED: https://docs.rs/notify/8.2.0/notify/] |
| Zstandard decoding | A custom decompressor or shell subprocess | `zstd::stream::read::Decoder` | Existing dependency provides a Rust `Read` stream for bounded sequential decoding.[VERIFIED: backend/Cargo.toml][CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| Idempotency and atomic commit | In-memory seen sets or a second cache | SQLite UNIQUE constraint + single-writer transaction | In-memory state disappears on restart; SQLite UPSERT is designed around uniqueness conflicts and transaction atomicity.[CITED: https://sqlite.org/lang_upsert.html][CITED: https://www.sqlite.org/lang_transaction.html] |
| Sensitive-field filtering | Persist raw JSON and redact later | Typed allowlist DTO at adapter ingress | Later redaction cannot remove data already copied into queues, logs, WAL or crash artifacts.[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md] |
| Health semantics | Ad-hoc UI booleans | Backend health/lifecycle projection with structured warning counters | State depends on source, watcher, reconcile, parsing and commit evidence across tiers.[VERIFIED: 02-CONTEXT.md] |

**Key insight:** The hard problem is not reading JSON; it is coupling a byte cursor to a durable logical event identity while the same session can be appended, renamed, compressed, replayed and partially corrupted. The storage transaction is the recovery boundary.[VERIFIED: 02-CONTEXT.md][CITED: https://sqlite.org/lang_upsert.html]

## Runtime State Inventory

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | Existing profiler SQLite has `normalized_events`, `session_catalog`, `app_state` and ignored-session data; no cursor, warning or rollout lifecycle tables are present.[VERIFIED: backend/migrations/0001_phase1.sql] | Add a forward migration for cursor/health/lifecycle data; preserve existing records and make restart replay idempotent.[VERIFIED: 02-CONTEXT.md] |
| Live service config | No external service is in scope; Codex rollout files are local filesystem inputs, not a service API.[VERIFIED: AGENTS.md][VERIFIED: .planning/research/STACK.md] | Watch/reconcile `$CODEX_HOME/sessions` and `$CODEX_HOME/archived_sessions`; do not edit Codex files or `state_5.sqlite`.[VERIFIED: .planning/research/STACK.md] |
| OS-registered state | No launchd, systemd, scheduler or global watcher registration was found in the repository.[VERIFIED: codebase search] | Keep watcher lifecycle owned by the profiler process; no OS registration required.[ASSUMED: repository search is complete for tracked project state] |
| Secrets/env vars | `CODEX_HOME`/resolved Codex home is the source locator; no Phase 02 secret key is required.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: .planning/research/STACK.md] | Read the resolved path only; do not log absolute rollout paths together with content or expose raw path details in DTOs.[VERIFIED: AGENTS.md] |
| Build artifacts / installed packages | Rust 1.96, Cargo 1.96, Node 20.20.2, npm 10.8.2 and zstd CLI 1.5.7 are available; `notify` is a planned Cargo dependency, not yet in `backend/Cargo.toml`.[VERIFIED: local environment][VERIFIED: backend/Cargo.toml] | Add only the approved exact `notify` dependency during implementation; no global install.[VERIFIED: package-legitimacy] |

## Common Pitfalls

### Pitfall 1: Cursor advances before the database commit

**What goes wrong:** A crash after the cursor is persisted but before the event transaction commits permanently skips a line.[VERIFIED: 02-CONTEXT.md]

**Why it happens:** File progress and database facts are implemented as separate writes.[VERIFIED: backend/src/store/writer.rs]

**How to avoid:** Treat event upsert, cursor advance, warning counter, projection update and revision update as one SQLite transaction; only acknowledge the line after commit.[CITED: https://www.sqlite.org/lang_transaction.html][VERIFIED: 02-CONTEXT.md]

**Warning signs:** Cursor offset is larger than the last persisted source revision, or a restart test loses an event after forced termination.[VERIFIED: 02-CONTEXT.md]

### Pitfall 2: Partial final line is consumed and forgotten

**What goes wrong:** A writer append split across reads is classified as malformed and its bytes disappear from the next scan.[VERIFIED: backend/src/source/codex_catalog.rs]

**Why it happens:** JSON Lines uses newline as the record boundary, while a file can be observed between writes; a final newline is recommended but not required for a stable file.[CITED: https://jsonlines.org/]

**How to avoid:** For active files, commit only newline-terminated records; retain the suffix and re-read it after size grows. For cold archives, define explicitly whether a valid EOF-delimited final value is accepted, and test that policy separately.[VERIFIED: 02-CONTEXT.md][CITED: https://jsonlines.org/]

**Warning signs:** `partial` count rises during normal streaming, or the first event after a restart is duplicated/absent.[VERIFIED: 02-CONTEXT.md]

### Pitfall 3: Rename/archive creates a second logical session

**What goes wrong:** The same thread appears once under active path and again under archive path or `.zst` path.[VERIFIED: 02-CONTEXT.md]

**Why it happens:** Path is used as the primary identity instead of a locator.[VERIFIED: backend/src/source/codex_catalog.rs]

**How to avoid:** Use source session/thread ID plus event kind/source revision for the unique fact; update archive metadata on conflict and bind cursor state to physical identity separately.[VERIFIED: 02-CONTEXT.md][CITED: https://sqlite.org/lang_upsert.html]

**Warning signs:** Record count increases after moving a rollout without a new source revision, or an archive upgrade creates a new `record_id`.[VERIFIED: backend/migrations/0001_phase1.sql]

### Pitfall 4: Unknown schema is silently green

**What goes wrong:** Codex adds an event or field, the parser skips it, but the UI presents a complete healthy session.[VERIFIED: 02-CONTEXT.md]

**Why it happens:** Current adapter skips unknown/non-session-meta events and parse failures without warning counters.[VERIFIED: backend/src/source/codex_catalog.rs]

**How to avoid:** Keep the source alive, count categorized warnings, mark affected session/source `partial`, and expose parser compatibility status without retaining raw payload.[VERIFIED: 02-CONTEXT.md]

**Warning signs:** Unknown-event count changes after a Codex upgrade but health remains healthy, or all future lifecycle events disappear with no warning.[VERIFIED: 02-CONTEXT.md]

### Pitfall 5: Silence is treated as offline

**What goes wrong:** An idle but readable session is shown as disconnected, or a completed session continues to look active.[VERIFIED: 02-CONTEXT.md]

**Why it happens:** Lifecycle, file activity and source availability are collapsed into one boolean.[VERIFIED: 02-CONTEXT.md]

**How to avoid:** Keep lifecycle and health orthogonal; use explicit successful reconcile/read evidence for idle, and reserve offline for hard source/watch/reconcile failure. Freeze incomplete active data as partial/offline rather than extending it with current wall-clock time.[VERIFIED: 02-CONTEXT.md][ASSUMED: threshold values are implementation discretion]

**Warning signs:** Closing Codex makes duration grow, or a session with no new events flips between idle and offline during normal polling.[VERIFIED: .planning/research/PITFALLS.md]

### Pitfall 6: Lag uses the wrong clock

**What goes wrong:** Negative or implausibly large ingest lag is displayed as a real delay.[VERIFIED: 02-CONTEXT.md]

**Why it happens:** File mtime, source event timestamp, parser observation and SQLite commit time have different meanings.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: backend/src/store/writer.rs]

**How to avoid:** Persist source `occurred_at`, local observation time and commit time separately; compute lag only from reliable source-to-commit timestamps and return `unknown` for invalid/future/skewed values.[VERIFIED: 02-CONTEXT.md]

**Warning signs:** Lag changes when only file metadata changes, or clock rollback creates a negative value.[VERIFIED: 02-CONTEXT.md]

### Pitfall 7: Archive decoder is treated like a seekable active file

**What goes wrong:** Restart seeks to an arbitrary compressed byte offset and produces invalid decompression or skipped records.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]

**Why it happens:** The plain-file cursor model is copied to a sequential zstd stream.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]

**How to avoid:** Treat `.zst` as cold sequential input, replay from the beginning when needed, and deduplicate by logical event identity; if archive ingestion is expensive, persist completion/identity rather than a fake compressed seek offset.[VERIFIED: 02-CONTEXT.md][CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]

**Warning signs:** A compressed cursor has a byte offset that is not reproducible by the decoder, or replaying an archive changes row counts.[VERIFIED: 02-CONTEXT.md]

## Code Examples

Per `AGENTS.md`, this research artifact intentionally contains no implementation code or generated test code. The planner should turn the verified patterns above into Rust tasks using the existing `SafeEventSink`, `CatalogScanHandle`, SQLx transaction and typed DTO conventions.[VERIFIED: AGENTS.md][VERIFIED: backend/src/source/mod.rs][VERIFIED: backend/src/store/writer.rs]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Full scan of active and archived files on every scan | Incremental active tail plus bounded reconcile and cold archive replay | Phase 02 design decision, 2026-07-14.[VERIFIED: 02-CONTEXT.md] | Near-real-time updates without losing restart/reconcile recovery.[VERIFIED: 02-CONTEXT.md] |
| Timestamp-derived session observation revision | Stable source revision from lifecycle/ordinal/line order with offset fallback | Phase 02 design decision, 2026-07-14.[VERIFIED: 02-CONTEXT.md][VERIFIED: backend/src/source/codex_catalog.rs] | Prevents same-millisecond collisions and makes replay deterministic.[VERIFIED: 02-CONTEXT.md] |
| `INSERT OR IGNORE` only | Conflict-aware idempotent upsert with archive upgrade | Phase 02 design decision, 2026-07-14.[VERIFIED: 02-CONTEXT.md][VERIFIED: backend/src/store/writer.rs] | Active/archive duplicates remain one logical fact.[VERIFIED: 02-CONTEXT.md] |
| Single terminal scan state | Orthogonal source health, session lifecycle, warnings and lag | Phase 02 design decision, 2026-07-14.[VERIFIED: 02-CONTEXT.md][VERIFIED: backend/src/domain/session.rs] | UI can distinguish idle, partial, completed and offline without guessing.[VERIFIED: 02-CONTEXT.md] |

**Deprecated/outdated:**

- Treating `CodexCatalogAdapter::scan` as a complete real-time source is outdated for Phase 02 because it rereads files and emits only the existing session observation event.[VERIFIED: backend/src/source/codex_catalog.rs]
- Treating `source_revision = occurred_at_ms` as a stable event identity is outdated once turn/item lifecycle events can share timestamps.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: 02-CONTEXT.md]
- Treating notify callbacks as lossless delivery is unsupported by the watcher documentation for large directory trees.[CITED: https://docs.rs/notify/8.2.0/notify/]

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Idle/retry/reconcile thresholds can be chosen from a short fixed interval and validated with fixtures; no numeric threshold is locked yet.[ASSUMED] | Architecture Patterns / Common Pitfalls | Too short increases I/O; too long weakens near-real-time UX or delays health transitions. |
| A2 | Repository search is sufficient to conclude no OS-registered state is managed by this project.[ASSUMED] | Runtime State Inventory | An external launchd registration could require lifecycle cleanup outside the codebase. |
| A3 | `st_dev` + `st_ino` is sufficient as the macOS physical identity for the supported filesystem, with size/mtime checks and a rescan fallback.[ASSUMED] | Pattern 2 | APFS/provider behavior may require a platform-specific file-id implementation or additional birth/change metadata. |
| A4 | Cold archive ingestion may replay a `.zst` from byte zero because Phase 02 prioritizes correctness over archive seek optimization.[ASSUMED] | Common Pitfalls / Standard Stack | Very large archives may need a later indexed checkpoint design; a fake compressed offset is unsafe. |
| A5 | The existing committed catalog envelope can be extended with health fields without adding a second realtime transport.[ASSUMED] | Architectural Responsibility Map | API compatibility or payload-size constraints may require a new versioned envelope while retaining polling. |

## Open Questions

1. **What exact idle, retry and reconcile intervals should be locked?**
   - What we know: The context leaves them to implementation discretion and requires healthy silence to be `idle`, not `offline`.[VERIFIED: 02-CONTEXT.md]
   - What's unclear: The acceptable local I/O budget and user-visible near-real-time target are not specified.[VERIFIED: 02-CONTEXT.md]
   - Recommendation: Start with a bounded debounce plus a short periodic reconcile, measure fixture latency, and make thresholds named constants covered by state-transition tests.[ASSUMED]

2. **Which physical file-id representation should macOS use?**
   - What we know: Rust Unix metadata exposes device, inode, size and modification metadata; path/mtime alone is insufficient.[CITED: https://doc.rust-lang.org/stable/std/os/unix/fs/trait.MetadataExt.html][VERIFIED: 02-CONTEXT.md]
   - What's unclear: The exact supported filesystem set and whether the project wants a Darwin-specific `stat` file-id wrapper are not locked.[VERIFIED: 02-CONTEXT.md]
   - Recommendation: Use the standard metadata identity first, add a full reconcile/rebuild fallback, and keep this choice behind a small source module.[ASSUMED]

3. **Should an archive `.jsonl` line without a final newline be accepted?**
   - What we know: JSON Lines permits the final newline to be absent, while D-08 requires incomplete active tails to wait.[CITED: https://jsonlines.org/][VERIFIED: 02-CONTEXT.md]
   - What's unclear: Whether archive discovery itself is the completion signal for an EOF-delimited final value.[VERIFIED: 02-CONTEXT.md]
   - Recommendation: Require newline for active files; allow EOF-delimited valid values only for a stable archive reader and record the rule in fixtures.[ASSUMED]

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|-------------|-----------|---------|----------|
| Rust/Cargo | Backend source, migrations and tests | ✓ | rustc/cargo 1.96.0 | —[VERIFIED: local environment] |
| Tokio | Async owner, watcher bridge and reconcile | ✓ | 1.52.3 manifest | —[VERIFIED: backend/Cargo.toml] |
| `notify` crate | macOS filesystem wake-up | Registry ✓; direct dependency ✗ | 8.2.0 approved pin | Pure reconcile polling only if dependency addition is blocked.[VERIFIED: cargo info][VERIFIED: package-legitimacy] |
| `zstd` crate | Cold `.jsonl.zst` archive read | ✓ | 0.13.3 manifest | No compressed archive support; planner should not silently parse compressed files as plain JSONL.[VERIFIED: backend/Cargo.toml] |
| zstd CLI | Local archive fixture generation/inspection | ✓ | 1.5.7 | Use Rust `zstd` crate in tests; CLI is not a runtime dependency.[VERIFIED: local environment] |
| Node/npm | Existing React build and polling UI checks | ✓ | Node 20.20.2 / npm 10.8.2 | —[VERIFIED: local environment] |
| Codex Desktop rollout directory | Real-source manual verification | Not guaranteed in test environment | Resolved at runtime | Use redacted fixtures for automated tests; report missing source as an expected offline state.[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md] |

**Missing dependencies with no fallback:** none for the planned local implementation.[VERIFIED: local environment][VERIFIED: backend/Cargo.toml]

**Missing dependencies with fallback:** `notify` direct dependency is not yet in the manifest; reconcile polling is a functional fallback but does not meet the preferred near-real-time path by itself.[ASSUMED][VERIFIED: 02-CONTEXT.md]

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Rust built-in test harness; no separate backend test framework detected.[VERIFIED: backend/Cargo.toml][VERIFIED: codebase search] |
| Config file | None detected; backend uses Cargo defaults.[VERIFIED: codebase search] |
| Quick run command | `cd backend && cargo test source::` — planner should narrow to the changed module where supported.[VERIFIED: backend/Cargo.toml] |
| Full suite command | `cd backend && cargo test` plus `cd frontend && npm run build` and `npm run lint`.[VERIFIED: backend/Cargo.toml][VERIFIED: frontend/package.json] |

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|-------------|----------|-----------|-------------------|--------------|
| SRC-02 | Appending a complete line causes one committed catalog revision without manual import; repeated notify callbacks do not duplicate it | backend integration + frontend polling | `cd backend && cargo test rollout_tail -- --nocapture` | ❌ Wave 0 gap[VERIFIED: 02-CONTEXT.md][VERIFIED: codebase search] |
| SRC-04 | Health reports active/idle, lag, warning counters and offline causes with stable serialization | backend unit/API snapshot | `cd backend && cargo test source_health -- --nocapture` | ❌ Wave 0 gap[VERIFIED: 02-CONTEXT.md][VERIFIED: codebase search] |
| ANLY-06 | Malformed/oversized/unknown lines, clock anomaly, rebuild and source failure produce redacted structured warnings | backend fixture integration | `cd backend && cargo test rollout_health_warnings -- --nocapture` | ❌ Wave 0 gap[VERIFIED: 02-CONTEXT.md][VERIFIED: codebase search] |
| LIVE-01 | Multiple records remain selectable by `recordId`; selected record stays selected through updates and becomes offline/partial without auto-switch | frontend model/hook + API contract | `cd frontend && npm run build` | ❌ status component tests are a Wave 0 gap[VERIFIED: 02-CONTEXT.md][VERIFIED: frontend/src/hooks/useSessionCatalog.ts] |
| HIST-02 | Crash/restart after event but before cursor commit replays safely; archive rename/compression keeps one logical event | backend crash/replay integration | `cd backend && cargo test cursor_replay -- --nocapture` | ❌ Wave 0 gap[VERIFIED: 02-CONTEXT.md][VERIFIED: codebase search] |

### Sampling Rate

- **Per task commit:** `cd backend && cargo test source::` plus a focused frontend build when DTOs change.[VERIFIED: backend/Cargo.toml][VERIFIED: frontend/package.json]
- **Per wave merge:** `cd backend && cargo test`; `cd frontend && npm run build && npm run lint`.[VERIFIED: backend/Cargo.toml][VERIFIED: frontend/package.json]
- **Phase gate:** Full suite green plus manual fixture verification for append, partial line, truncate, rename/archive, `.zst`, restart, warning and offline transitions before `$gsd-verify-work`.[VERIFIED: 02-CONTEXT.md]

### Wave 0 Gaps

- [ ] Redacted rollout fixture corpus: complete line, split line, malformed JSON, unknown event, schema drift, oversized line, same-millisecond events and clock anomaly.[VERIFIED: 02-CONTEXT.md]
- [ ] Cursor/replay integration fixture: forced interruption at each event/cursor commit boundary, truncate, replacement, rename, active/archive duplicate and `.jsonl`/`.zst` upgrade.[VERIFIED: 02-CONTEXT.md]
- [ ] Source-health transition fixtures: collecting → active → idle, partial warning accumulation, completed, offline and recovery.[VERIFIED: 02-CONTEXT.md]
- [ ] Versioned API/frontend DTO coverage for health, lag, warnings and selected-session retention.[VERIFIED: 02-CONTEXT.md]

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no for loopback single-user phase; still bind only to loopback | Do not add remote auth surface; preserve existing loopback security boundary.[VERIFIED: AGENTS.md][VERIFIED: .planning/research/STACK.md] |
| V3 Session Management | no new browser login/session | Preserve existing server instance/mutation token behavior; health fields are read-only snapshot data.[VERIFIED: backend/src/api/dto.rs] |
| V4 Access Control | yes | Keep source read-only, do not expose arbitrary file paths or raw rollout content; retain existing API route boundary.[VERIFIED: AGENTS.md][VERIFIED: backend/src/source/codex_catalog.rs] |
| V5 Input Validation | yes | Bounded line reader, typed serde DTO, unknown-event fallback, UUID/session validation, allowlisted enum fields and no raw JSON persistence.[VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: 02-CONTEXT.md] |
| V6 Cryptography | no new cryptographic operation | Do not invent hashing as a privacy filter; use existing opaque IDs and local permissions.[VERIFIED: backend/src/domain/normalized_event.rs][VERIFIED: backend/src/store/writer.rs] |

### Known Threat Patterns for Rust + local JSONL ingestion

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Prompt/tool正文 copied into raw event or warning | Information disclosure | Parse only allowlist DTOs; never log raw line or error payload; discard raw buffer after projection.[VERIFIED: AGENTS.md][VERIFIED: 02-CONTEXT.md] |
| Oversized JSONL line or compressed expansion consumes memory | Denial of service | Keep the existing bounded line limit for plain input; stream zstd; enforce bounded queues and archive work limits.[VERIFIED: backend/src/source/codex_catalog.rs][CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| Symlink/path substitution causes unintended reads | Tampering / Information disclosure | Preserve current symlink rejection and real-directory checks; re-stat before opening and do not follow arbitrary user paths.[VERIFIED: backend/src/source/codex_catalog.rs] |
| Duplicate/replayed source line inflates facts | Tampering | UNIQUE logical idempotency key, explicit conflict handling and event+cursor transaction.[VERIFIED: backend/migrations/0001_phase1.sql][CITED: https://sqlite.org/lang_upsert.html] |
| Frontend treats stale snapshot as current health | Information disclosure / Availability | Backend emits committed revision and refresh/error metadata; frontend retains last snapshot but displays stale/refresh failure state.[VERIFIED: 02-CONTEXT.md][VERIFIED: frontend/src/hooks/catalogPolling.ts] |

## Sources

### Primary (HIGH confidence)

- Project context and requirements — locked Phase 02 decisions, scope and requirement IDs.[VERIFIED: .planning/phases/02-rollout/02-CONTEXT.md][VERIFIED: .planning/REQUIREMENTS.md]
- Existing source/store implementation — current concurrency, privacy, scan, schema and transaction boundaries.[VERIFIED: backend/src/source/mod.rs][VERIFIED: backend/src/source/codex_catalog.rs][VERIFIED: backend/src/store/writer.rs]
- SQLite transaction documentation — transaction commit/rollback boundary.[CITED: https://www.sqlite.org/lang_transaction.html]
- SQLite UPSERT documentation — uniqueness conflict and DO NOTHING/DO UPDATE behavior.[CITED: https://sqlite.org/lang_upsert.html]

### Secondary (MEDIUM confidence)

- `notify` 8.2.0 docs — recommended watcher, recursive watching and large-directory delivery caveat.[CITED: https://docs.rs/notify/8.2.0/notify/]
- `zstd` 0.13.3 docs — sequential stream decoder API.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]
- Rust Unix `MetadataExt` docs — size, mtime, mtime-ns, ctime and stat metadata.[CITED: https://doc.rust-lang.org/stable/std/os/unix/fs/trait.MetadataExt.html]
- OpenAI Codex rollout source — current public directory/filename/compression abstraction and tolerant head parsing; treated as an implementation reference rather than a stable third-party API.[CITED: https://github.com/openai/codex/blob/main/codex-rs/rollout/src/list.rs]
- JSON Lines specification — independent values, newline boundaries and optional final newline.[CITED: https://jsonlines.org/]

### Tertiary (LOW confidence)

- Product-specific health threshold recommendation — no universal standard found; thresholds remain implementation discretion and must be validated with fixtures.[ASSUMED]

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — project stack and manifests were checked; `notify`/`zstd` registry and legitimacy checks returned OK.[VERIFIED: .planning/research/STACK.md][VERIFIED: backend/Cargo.toml][VERIFIED: package-legitimacy]
- Architecture: HIGH — locked context and current source/store boundaries directly constrain the recommendation.[VERIFIED: 02-CONTEXT.md][VERIFIED: backend/src/source/mod.rs][VERIFIED: backend/src/store/writer.rs]
- Pitfalls: HIGH — derived from current implementation plus official JSONL, watcher, zstd, SQLite and Rust metadata documentation.[VERIFIED: backend/src/source/codex_catalog.rs][CITED: https://docs.rs/notify/8.2.0/notify/][CITED: https://sqlite.org/lang_upsert.html]
- Health thresholds: LOW — semantics are locked, numeric thresholds are deliberately left to implementation and validation.[VERIFIED: 02-CONTEXT.md][ASSUMED]

**Research date:** 2026-07-14
**Valid until:** 2026-08-13 for stable Rust/SQLite patterns; recheck sooner if Codex rollout format, `notify` major version or project context changes.[ASSUMED]
