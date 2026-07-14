# Phase 2: 实时 Rollout 与来源健康 - Research

**Researched:** 2026-07-14
**Domain:** macOS Codex Desktop rollout JSONL 增量采集、归档恢复与来源健康
**Confidence:** MEDIUM

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

- **D-01:** 未知事件跳过，不阻断来源；来源继续工作并显示兼容性告警。
- **D-02:** Phase 2 采集 session、turn、item 生命周期，以及工具类型、状态、时间戳等 allowlist 元数据；提示词、reasoning、代码、diff、命令参数和工具输出正文不得进入队列、日志、数据库或 API。
- **D-03:** 保留来源时间戳；使用文件路径、byte offset 和读取顺序作为稳定排序依据，并标记时钟异常。
- **D-04:** 坏行、未知事件和 schema 漂移累计结构化告警与计数，但不因单个解析问题阻断仍可用的来源。只有来源无法读取或整体不可用时才进入不可用状态。
- **D-05:** 文件系统通知负责唤醒，短周期 reconcile 负责补漏、发现新文件，并处理 truncate、rename 和漏通知。
- **D-06:** 采集游标保存物理文件身份、byte offset、size/mtime；物理身份变化或 truncate 时安全重建，不能只依赖路径或修改时间。
- **D-07:** 使用稳定的 source session、event kind、source revision 生成幂等键；重复事件不新增，活跃文件与归档文件重复出现时保持单份事实，并允许归档状态安全升级。
- **D-08:** 只提交完整 JSONL 行及对应游标；不完整末行留待后续 append，应用中途退出或重启后从最后一次已提交位置继续。
- **D-09:** 活跃 `.jsonl` 按增量读取，冷归档 `.jsonl.zst` 顺序解压读取；归档和压缩不能改变事件身份或造成重复记录。
- **D-10:** session 和来源状态由后端根据 rollout 事件、文件活动时间、watcher/reconcile 结果和解析健康统一计算；React 只消费投影后的状态。
- **D-11:** 健康但暂时没有新事件显示 `idle`；只有文件不可读、watcher/reconcile 失败或来源消失才显示 `offline`。状态转换使用后端固定语义，具体阈值由实现和验证决定。
- **D-12:** 面板展示来源事件时间到本地提交时间的 ingest lag；无法可靠计算时显示 `unknown`，不能用不可靠时间猜测延迟。
- **D-13:** 后端提供结构化健康状态、告警类型和计数；单个 session 可以标记 `partial`，前端逐项展示数据可能不完整的原因。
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
| SRC-02 | 用户可以近实时看到 rollout 新事件，无需手动刷新或重新导入 session | 完整行 tail、notify 唤醒、reconcile 补漏、commit 后 atomic polling |
| SRC-04 | 用户可以看到每个数据源的启用状态、采集延迟、断流和兼容性状态 | 后端 source-health 投影、lag 语义、结构化 warning counters、offline/partial 状态 |
| ANLY-06 | 数据延迟、缺失、重建、未知 schema、时钟异常或来源离线时，用户会看到明确警告 | warning taxonomy、clock validation、cursor rebuild 和健康状态优先级 |
| LIVE-01 | 用户可以在多个 session 中选择目标，并看到 collecting、active、idle、completed、partial 或 offline 状态 | recordId 稳定选择、session 状态机、后端快照 DTO 和前端保留最后快照 |
| HIST-02 | 应用重启后可以恢复采集进度，历史与实时事件不会重复 | 物理文件身份、事务 cursor、稳定 source revision、唯一约束和归档升级 |
</phase_requirements>

## Project Constraints (from AGENTS.md)

- 技术栈固定为 Rust 后端与 React 前端；首版只支持 macOS Codex Desktop。[VERIFIED: AGENTS.md]
- 运行必须完全本地，session 内容不能离开设备；提示词、reasoning、代码、diff、命令参数和工具输出正文默认不得存储。[VERIFIED: AGENTS.md]
- 所有来源必须沿用 `SourceAdapter → PrivacyProjector → NormalizedEvent → SingleWriterStore → Projection → Versioned API → React` 边界。[VERIFIED: AGENTS.md]
- 工程初始化必须使用 Cargo 和官方 React 脚手架；本阶段不改变工程初始化边界。[VERIFIED: AGENTS.md]
- 研究阶段不修改源代码；本文件是本次唯一仓库输出。[VERIFIED: user request]
- GSD 文件变更应通过阶段工作流进入；本研究已先执行 `init.phase-op 2`。[VERIFIED: AGENTS.md + command output]

## Summary

Phase 1 的 `SourceAdapter`、有界 `SafeEventSink`、managed scanner owner、SQLite single-writer、revision snapshot 和 500ms polling 已提供可复用边界；但当前 Codex adapter 仍枚举目录、逐文件读取，并且每个 rollout 只返回首个 `session_meta` 事实，`source_revision` 目前由时间戳派生，数据库也只有 session catalog 级别幂等事实。[VERIFIED: backend/src/source/mod.rs, backend/src/source/codex_catalog.rs, backend/src/store/writer.rs, backend/src/domain/normalized_event.rs, backend/migrations/0001_phase1.sql]

Phase 2 应把 rollout 读取变成一个可恢复的文件状态机：active `.jsonl` 从已提交 byte offset 继续读取，只把完整换行行送入 allowlist parser；EOF 半行留在下一轮；物理身份改变或 size 变小触发重建；`.jsonl.zst` 只顺序解压并通过同一事件身份去重。`notify` 只负责尽快唤醒，reconcile 才是发现新文件、漏通知、rename 和 truncate 的事实扫描。[CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html] [CITED: https://developer.apple.com/documentation/coreservices/file_system_events] [VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

健康状态必须与事件事实一起由后端提交：事件、cursor、source health、projection 和 revision 在同一 writer transaction 内形成一个已提交快照；前端只依据快照和 `recordId` 选择，不从原始行推断 active、idle、partial 或 offline。[VERIFIED: CONTEXT.md + backend/src/store/writer.rs + frontend/src/hooks/catalogPolling.ts]

**Primary recommendation:** 以 `notify` 唤醒的单 owner reconcile/tailer 为入口，按 `(source_session, event_kind, source_revision)` 做数据库幂等，按 `(device, inode, generation)` 加 size/mtime 校验文件身份，并把每个完整行的事件、游标、健康计数和 revision 原子提交。

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| rollout discovery、active tail、archive read | API / Backend | — | 文件读取、DTO allowlist 和来源兼容策略属于 `SourceAdapter`，不能由 React 解析。[VERIFIED: codebase grep + CONTEXT.md] |
| notify lifecycle 与 reconcile scheduling | API / Backend | — | watcher 是唤醒信号，串行 owner 负责合并请求、避免并发扫描。[VERIFIED: backend/src/source/mod.rs + CONTEXT.md] |
| physical file identity、cursor、event idempotency | Database / Storage | API / Backend | cursor 与事实必须在 single-writer transaction 内提交，崩溃恢复依赖持久化边界。[VERIFIED: backend/src/store/writer.rs + CONTEXT.md] |
| session/turn/item lifecycle normalization | API / Backend | Database / Storage | 原始 rollout 记录在 ingress allowlist 后转为版本化 `NormalizedEvent`，数据库只接收标准化事实。[VERIFIED: backend/src/domain/normalized_event.rs + AGENTS.md] |
| source health、lag、partial/offline warnings | API / Backend | Database / Storage | 状态需要事件时间、提交时间、文件活动、解析计数和 watcher/reconcile 结果，必须由后端统一计算。[VERIFIED: CONTEXT.md] |
| atomic snapshot polling 与 session selection | Browser / Client | API / Backend | Phase 1 已有 500ms non-terminal polling、last snapshot 保留和 abort/retry；后端只发布 committed snapshot。[VERIFIED: frontend/src/hooks/catalogPolling.ts + CONTEXT.md] |

## Standard Stack

### Core

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| Rust | 1.96.0 | file IO、tail state machine、health projection | 当前机器 toolchain；满足项目已锁定的 Rust/SQLx 组合。[VERIFIED: `rustc --version` + STACK.md] |
| Tokio | 1.52.3 | bounded channels、task owner、timer、blocking file work | 已在 backend 中精确锁定；现有 scanner owner 和 store handle 使用 Tokio channels/tasks。[VERIFIED: Cargo.toml + codebase grep] |
| SQLx + SQLite | SQLx 0.9.0 | cursor、event facts、health、projection 的 single writer | 已有 WAL、migration、busy timeout、`INSERT OR IGNORE` 与 revision 事务边界。[VERIFIED: Cargo.toml + writer.rs + migration] |
| `notify` | 8.2.0 | macOS FSEvents watcher，仅作 wake-up | `Watcher` 提供 watch/unwatch 和递归目录模式；官方文档同时警告 rename/remove 行为可能异常，适合与 reconcile 配合。[VERIFIED: `cargo info notify@8.2.0`] [CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html] |
| `zstd` | 0.13.3 | `.jsonl.zst` 顺序解压 | 现有 adapter 已使用 `zstd::stream::read::Decoder`；Decoder 以 `Read` 为输入并实现 pull-based `Read`。[VERIFIED: Cargo.toml + codex_catalog.rs] [CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |

### Supporting

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `serde` / `serde_json` | 1.0.228 / 1.0.150 | 宽松 rollout envelope 与 allowlist DTO | 只反序列化必需字段；未知字段忽略，未知 discriminator 进入 warning 分支，不存 raw payload。[VERIFIED: Cargo.toml + CONTEXT.md] [CITED: https://serde.rs/attributes.html] |
| `chrono` | 0.4.45 | RFC3339 source time 与 UTC millisecond | source time、observed time、ingested/committed time 分开保存，无法可靠转换时返回 unknown lag。[VERIFIED: Cargo.toml + STACK.md] |
| `tracing` / `tracing-subscriber` | 0.1.44 / 0.3.23 | 结构化采集诊断 | 只记录脱敏的 source/session hash、warning kind、offset 和计数，不记录 JSONL 行。[VERIFIED: Cargo.toml + AGENTS.md] |
| `uuid` | 1.23.5 | source session identity 与 local record identity | 当前 `SourceSessionId` 只接受 UUID；继续使用它作为 session 归属键。[VERIFIED: Cargo.toml + normalized_event.rs] |

**Installation:**

```bash
cargo add notify@=8.2.0
```

`zstd` 已存在于 backend manifest，不应重复添加。[VERIFIED: backend/Cargo.toml]

**Version verification:** `cargo search notify --limit 1` returned stable package metadata with current release line `9.0.0-rc.4`; `cargo info notify@8.2.0` confirmed the locked stable version, repository, features, and Rust 1.77 minimum. `cargo search zstd --limit 1` and `cargo info zstd@0.13.3` confirmed the existing locked version.[VERIFIED: cargo search/info command output]

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `notify` + periodic reconcile | pure polling | pure polling misses the responsiveness benefit; `notify` documentation and Apple FSEvents model both support notification as a change signal followed by a scan.[CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html] |
| `zstd::stream::read::Decoder` | decompress whole archive into memory | whole-file buffering violates bounded ingestion and is unnecessary for a sequential `Read` decoder.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| Rust `MetadataExt` composite identity | path + mtime only | path survives neither rename nor replacement identity; mtime alone cannot distinguish same-timestamp rewrites. Use device/inode/generation plus size/mtime.[CITED: https://doc.rust-lang.org/std/os/darwin/fs/trait.MetadataExt.html] |
| backend health projection | React-derived status | frontend-derived status diverges from committed facts and violates D-10/D-15.[VERIFIED: CONTEXT.md + frontend code] |

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| `notify` | crates.io | published 2014-12-20 | 2,623,112 weekly | github.com/notify-rs/notify | OK | Approved for exact `8.2.0` |
| `zstd` | crates.io | published 2016-02-22 | 5,062,146 weekly | github.com/gyscos/zstd-rs | OK | Existing dependency; retain exact `0.13.3` |

The legitimacy seam returned `OK`, with repository, non-deprecated status, and no postinstall signal for both packages; `cargo search`/`cargo info` confirmed the correct crates.io ecosystem. `[VERIFIED: package-legitimacy seam + cargo registry]`

**Packages removed due to [SLOP] verdict:** none.

**Packages flagged as suspicious [SUS]:** none.

## Architecture Patterns

### System Architecture Diagram

```text
active rollout-*.jsonl ─────┐
archived rollout-*.jsonl.zst ├─> discovery/reconcile ─> file identity + cursor lookup
notify event ───────────────┘             │
                                          v
                             complete-line bounded reader
                                          │
                           ┌──────────────┴──────────────┐
                           │                             │
                    malformed/unknown              allowlisted event
                    warning counter                 normalized event
                           │                             │
                           └──────────────┬──────────────┘
                                          v
                           single-writer transaction
                    event + cursor + health + projection + revision
                                          │
                                        COMMIT
                                          │
                         read-only catalog/health snapshot
                                          │
                             existing atomic polling
                                          v
                                      React UI
```

The watcher has no direct write path to the browser; it only causes the same serialized reconcile/tail path to run.[VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

### Recommended Project Structure

```text
backend/src/
├── source/
│   ├── codex_catalog.rs       # discovery and source policy boundary
│   ├── rollout_tail.rs        # complete-line active reader and archive reader
│   ├── file_cursor.rs         # identity, offset, truncate/rename decisions
│   └── watcher.rs             # notify lifecycle and reconcile wake-up
├── domain/
│   ├── normalized_event.rs    # lifecycle allowlist and source revision
│   └── source_health.rs       # status, lag, warnings, partial/offline reasons
├── store/
│   ├── writer.rs               # event/cursor/health/revision transaction
│   └── queries.rs              # committed snapshot only
└── migrations/
    └── 0002_rollout.sql       # source files, cursors, warnings, lifecycle facts
```

The existing modules are verified; the new filenames are a prescriptive organization recommendation and can be folded into existing modules if the planner keeps the same boundaries.[VERIFIED: codebase grep] [ASSUMED]

### Pattern 1: Complete-Line Transactional Tail

**What:** Open the file, validate physical identity and current length, seek to the last committed offset, read with a bounded line reader, and emit only newline-terminated lines. Do not advance the durable cursor for a partial EOF fragment, parse error that has not been explicitly accounted for, or event that has not reached the writer transaction.[CITED: https://jsonlines.org/] [VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

**When to use:** Every active `.jsonl` scan and every restart/reconcile pass.[VERIFIED: CONTEXT.md]

**Example:**

```rust
let mut watcher = notify::recommended_watcher(|result| {
    let _ = result;
})?;
watcher.watch(&sessions_root, notify::RecursiveMode::Recursive)?;
```

This is only the wake-up registration; the callback must enqueue a reconcile request, not parse the event or mutate SQLite.[CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html] [VERIFIED: CONTEXT.md]

### Pattern 2: Sequential Archive Replay with Shared Identity

**What:** Open `.jsonl.zst` with `zstd::stream::read::Decoder`, read sequentially through the same allowlist parser, and use the same source event identity as active files. Archive replay may start at byte zero because compressed byte offsets are not a safe logical JSONL cursor.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] [VERIFIED: D-09 + .planning/research/ARCHITECTURE.md]

**When to use:** Cold archived files and archive transitions; never use it as the active append tail.[VERIFIED: STACK.md + CONTEXT.md]

### Pattern 3: Backend Health State Machine

**What:** Track reachability, freshness, completeness, and compatibility independently, then project the user-facing state. Recommended precedence is `offline > partial > collecting/active/idle/completed`, with warning counts preserved even when the session remains usable.[VERIFIED: CONTEXT.md] [ASSUMED]

**State semantics:**

| State | Enter when | Leave when |
|-------|------------|------------|
| `collecting` | startup or reconcile is reading files | first committed usable event or terminal source result |
| `active` | a usable event was committed within the activity window | no new usable event for idle threshold, terminal lifecycle, or source failure |
| `idle` | source remains readable and no new event is available | next committed event or source failure |
| `completed` | a terminal session/turn lifecycle event is observed and source is readable | a later valid event reopens the lifecycle or a warning changes quality |
| `partial` | missing boundary, cursor rebuild, parse/schema warning affecting usable completeness, or clock anomaly | reconciliation proves complete health; warnings remain auditable |
| `offline` | source disappears/unreadable or watcher/reconcile cannot successfully inspect it | successful reconcile/read restores source reachability |

The selected project thresholds are a project policy: reconcile every 2 seconds, enter `idle` after 5 seconds without a committed event while readable, and enter `offline` after 3 failed reconciles or 15 seconds without a successful source observation.[VERIFIED: D-11 + 02-07-PLAN.md]

### Pattern 4: Stable Selection over Atomic Snapshots

**What:** Keep the selected `recordId` in the frontend and replace catalog snapshots atomically. If the target remains in the snapshot, keep it selected even when its status changes; clear only after the record is deleted.[VERIFIED: CONTEXT.md + frontend/src/hooks/useSessionCatalog.ts]

**When to use:** Every polling update and source health transition.[VERIFIED: CONTEXT.md]

### Anti-Patterns to Avoid

- **Treating notify events as a durable event log:** macOS FSEvents reports directory changes and notify warns about rename/removal behavior; always reconcile current filesystem state.[CITED: https://developer.apple.com/documentation/coreservices/file_system_events] [CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html]
- **Advancing cursor before event commit:** a crash can lose the line permanently; commit event and cursor in one SQLite transaction.[VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]
- **Using timestamp as source revision:** multiple lines can share a timestamp and active/archive copies need the same logical identity.[VERIFIED: backend/src/source/codex_catalog.rs + CONTEXT.md]
- **Failing the entire source on one unknown event:** D-01/D-04 require structured warning and continued ingestion.[VERIFIED: CONTEXT.md]
- **Letting frontend infer health or lag:** this creates status that is not tied to committed source facts.[VERIFIED: CONTEXT.md]

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| macOS file notifications | custom FSEvents bindings | `notify` 8.2.0 plus reconcile | platform watcher lifecycle and rename behavior have OS-specific edge cases.[CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html] |
| zstd decompression | custom frame decoder or whole-file buffer | `zstd::stream::read::Decoder` | existing dependency already provides sequential `Read` decoding.[VERIFIED: codebase grep] [CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html] |
| file identity | path/mtime-only identity | macOS `MetadataExt` fields plus size/mtime validation | rename and replacement must be distinguishable from append.[CITED: https://doc.rust-lang.org/std/os/darwin/fs/trait.MetadataExt.html] |
| JSON parsing | string splitting or raw payload retention | bounded `BufRead` + `serde_json` allowlist DTO | JSON Lines values can contain arbitrary whitespace and nested data; raw content violates privacy.[CITED: https://jsonlines.org/] [VERIFIED: AGENTS.md]
| duplicate suppression | in-memory seen set | SQLite unique idempotency key and transaction | restart, archive replay and process crashes outlive memory.[VERIFIED: migration + writer.rs + CONTEXT.md]
| health calculation | React timers and local heuristics | backend projection with persisted timestamps/counters | only backend sees source, commit, reconcile and parser signals together.[VERIFIED: CONTEXT.md]

**Key insight:** the hard problem is not reading JSON; it is making the filesystem observation, cursor, event identity, warning state and committed UI snapshot agree after partial writes, replacement, archive replay and process restart.[VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

## Common Pitfalls

### Pitfall 1: Partial final line becomes a permanent parse error

**What goes wrong:** a writer sees an unterminated JSON fragment, records a parse error, advances offset, and loses the remainder when the next append completes it.[VERIFIED: CONTEXT.md + .planning/research/PITFALLS.md]

**How to avoid:** keep the fragment in the reader state, commit only complete newline-terminated lines, and test exit/restart between fragment and completion.[VERIFIED: D-08 + JSON Lines specification]

### Pitfall 2: Path or mtime is mistaken for file identity

**What goes wrong:** a renamed file is treated as new, or a replacement reuses the old cursor and skips bytes.[VERIFIED: CONTEXT.md + .planning/research/PITFALLS.md]

**How to avoid:** use device/inode/generation where available and validate size/mtime; when identity changes or size decreases, rebuild from a known logical boundary and let idempotency absorb replay.[CITED: https://doc.rust-lang.org/std/os/darwin/fs/trait.MetadataExt.html] [VERIFIED: D-06/D-07]

### Pitfall 3: Cursor is committed separately from facts

**What goes wrong:** crash between cursor write and event write loses data, while crash before cursor write causes only a duplicate that should have been harmless.[VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

**How to avoid:** one writer transaction must contain normalized facts, cursor advancement, warning deltas, health projection, and revision; retrying an uncommitted line must be safe.[VERIFIED: D-08 + writer.rs]

### Pitfall 4: Active and archive copies create two facts

**What goes wrong:** the same thread is read once from active `.jsonl` and again from archive `.jsonl.zst`, duplicating lifecycle events or changing counts.[VERIFIED: CONTEXT.md + .planning/research/PITFALLS.md]

**How to avoid:** persist a logical source identity independent of path; use stable event revision; treat `archived=true` as an idempotent state upgrade, not a new event family.[VERIFIED: D-07/D-09]

### Pitfall 5: Unknown schema is silently green or globally fatal

**What goes wrong:** strict whole-record decoding stops all collection, or unknown events are discarded without a compatibility signal.[VERIFIED: CONTEXT.md + .planning/research/PITFALLS.md]

**How to avoid:** parse a small envelope, allow unknown fields, count unknown event kinds and malformed lines by source/session, continue safe events, and mark `partial` only when completeness is affected.[CITED: https://serde.rs/attr-flatten.html] [VERIFIED: D-01/D-04]

### Pitfall 6: Notify lifecycle is trusted instead of reconciled

**What goes wrong:** coalesced, delayed, dropped, or rename-related notifications leave new files or append data unseen.[CITED: https://developer.apple.com/documentation/coreservices/file_system_events] [CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html]

**How to avoid:** watch the stable sessions root, enqueue a single reconcile request, run a short periodic reconcile even without notifications, and expose watcher/reconcile errors separately from an idle readable source.[VERIFIED: D-05/D-11]

### Pitfall 7: Lag is calculated from an unreliable clock

**What goes wrong:** future source timestamps produce negative lag, writer clock skew produces misleading delay, or missing source time is replaced with arrival time and shown as precise.[VERIFIED: D-03/D-12 + .planning/research/PITFALLS.md]

**How to avoid:** preserve source timestamp and commit timestamp separately; calculate lag only when both are reliable and non-anomalous; otherwise return `unknown` and increment a clock warning.[VERIFIED: D-03/D-12]

### Pitfall 8: Idle, partial and offline are conflated

**What goes wrong:** a quiet but readable session is shown offline, or a missing source is presented as an active wait; a terminal session keeps growing after process exit.[VERIFIED: D-11/D-13 + .planning/research/PITFALLS.md]

**How to avoid:** use separate evidence for readability, last event, last successful reconcile, warning counters and terminal lifecycle; freeze incomplete sessions on the last trustworthy fact.[VERIFIED: CONTEXT.md + .planning/research/ARCHITECTURE.md]

### Pitfall 9: Line size and queue size are unbounded

**What goes wrong:** a malformed or malicious line consumes memory, or a long historical scan starves live events.[VERIFIED: AGENTS.md + .planning/research/PITFALLS.md]

**How to avoid:** retain the existing 1 MiB line bound, use bounded channels, batch history work, and prioritize active tail work over archive backfill.[VERIFIED: codex_catalog.rs + STACK.md]

## Code Examples

Verified patterns from official sources:

### Watch a directory recursively

```rust
let mut watcher = notify::recommended_watcher(|result| {
    let _ = result;
})?;
watcher.watch(path, notify::RecursiveMode::Recursive)?;
```

The official trait documents `watch`, recursive directory delivery, and rename/removal caveats.[CITED: https://docs.rs/notify/8.2.0/notify/trait.Watcher.html]

### Decode a cold archive as a stream

```rust
let file = std::fs::File::open(path)?;
let decoder = zstd::stream::read::Decoder::new(file)?;
let reader = std::io::BufReader::new(decoder);
```

`Decoder` is a pull-based `Read` wrapper over compressed input.[CITED: https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html]

### Read macOS physical identity fields

```rust
use std::os::darwin::fs::MetadataExt;

let metadata = file.metadata()?;
let identity = (metadata.st_dev(), metadata.st_ino(), metadata.st_gen());
```

The fields are Apple-only metadata accessors; use them internally and do not expose raw paths or identities in the browser DTO.[CITED: https://doc.rust-lang.org/std/os/darwin/fs/trait.MetadataExt.html] [VERIFIED: AGENTS.md]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Phase 1 full directory scan and first `session_meta` | active complete-line tail plus archive replay | Phase 2 | near-real-time lifecycle facts without manual re-import.[VERIFIED: codebase + ROADMAP.md] |
| timestamp-derived `source_revision` | stable source revision tied to source identity/ordinal/offset policy | Phase 2 | same event can be replayed across restart and archive transition.[VERIFIED: codex_catalog.rs + CONTEXT.md] |
| notify or polling treated as scan result | notify wake-up plus periodic reconcile | Phase 2 | covers coalesced events, new files, truncate and rename.[CITED: https://developer.apple.com/documentation/coreservices/file_system_events] |
| scan terminal state only | source health with lag, warnings, partial and offline | Phase 2 | users can distinguish quiet, incomplete and unreachable sources.[VERIFIED: CONTEXT.md] |
| session-only normalized fact | session/turn/item lifecycle allowlist | Phase 2 | later phase analysis has replayable event boundaries without storing正文.[VERIFIED: CONTEXT.md + ROADMAP.md] |

**Deprecated/outdated:**

- Treating the current `state_5.sqlite` or private app-server transport as the profiler's primary event source is outside the locked Phase 2 source boundary.[VERIFIED: STACK.md + CONTEXT.md]
- Storing full rollout rows or a `raw_payload` escape column violates the privacy boundary and is not a Phase 2 fallback.[VERIFIED: AGENTS.md + .planning/research/ARCHITECTURE.md]

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | New implementation files may be split into `rollout_tail.rs`, `file_cursor.rs`, `watcher.rs` and `source_health.rs` while preserving current module boundaries. | Recommended Project Structure | Planner may create unnecessary modules or duplicate existing owner logic. |
| A2 | Recommended health precedence is `offline > partial > collecting/active/idle/completed`. | Pattern 3 | UI could hide a stronger warning or require a separate status/quality pair. |
| A3 | Phase 2 uses a 2-second reconcile, 5-second readable idle threshold, and offline after 3 failed reconciles or 15 seconds without a successful observation. | Pattern 3 | These are project policy values and remain subject to manual macOS validation. |
| A4 | Where Codex lacks a durable event ordinal, a versioned logical complete-line ordinal can be replayed from zero for both active and archive content. | Summary, Pattern 2, Pitfalls | The overlap fixture must prove identical content produces one fact. |
| A5 | Existing frontend polling can carry the new source-health fields without introducing a new real-time transport. | Architectural Responsibility Map | API envelope or UI state changes may require a small polling model extension. |
| A6 | The installed Codex Desktop rollout directory and lifecycle fixture corpus are unavailable in this session, so redacted fixtures are an acceptable fallback until manual validation. | Environment Availability, Wave 0 Gaps | Parser compatibility may be incomplete for the target Desktop build. |
| A7 | The proposed cursor/reconcile harness and source-health contract fixture are required Wave 0 additions rather than existing infrastructure. | Wave 0 Gaps | Plans may otherwise omit the failure-injection coverage needed for HIST-02 and ANLY-06. |
| A8 | The stated validity windows are estimates: filesystem/library guidance is stable longer than Codex rollout schema assumptions. | Metadata | Research may become stale sooner if Desktop changes its persistence format. |
| A9 | The target Desktop either exposes a durable ordinal/event sequence or can be assigned a versioned logical complete-line ordinal from the rollout stream. | Resolved source-revision contract | The fallback is path-independent and is verified by active/archive overlap fixtures. |

## Open Questions (RESOLVED)

1. **Which durable rollout field is available as `source_revision` for the target Desktop build? — RESOLVED**
   - Evidence: the local adapter currently sees the outer `session_meta` timestamp only, while the architecture and pitfalls research identify a durable ordinal when present and require a canonical source id plus available ordinal.[VERIFIED: backend/src/source/codex_catalog.rs; .planning/research/ARCHITECTURE.md; .planning/research/PITFALLS.md]
   - Decision: `source_revision` is a bounded versioned logical revision, never a path or byte offset. Use `o1:<ordinal>` when the rollout exposes an ordinal/event sequence; otherwise use `l1:<complete-line-ordinal>`, counting complete lines from the logical session start. The active tail persists the logical line ordinal with its cursor; archive replay starts at zero, so overlapping active/archive content produces the same revision. File path, physical identity, and byte offset remain cursor metadata only.[VERIFIED: D-03/D-06/D-07/D-09]

2. **What thresholds should define idle and offline? — RESOLVED**
   - Evidence: D-11 separates readable silence from source loss and leaves the numeric policy to implementation; the plan already selects a short reconcile period and hysteresis.[VERIFIED: D-11; 02-03-PLAN.md]
   - Decision: reconcile every 2 seconds; enter `idle` after 5 seconds without a committed event while the source remains readable; enter `offline` after 3 failed reconciles or 15 seconds without a successful source observation. Tests cover each boundary and sleep/rename recovery remains a manual macOS validation step.[VERIFIED: D-10/D-11/D-13]

3. **Which rollout lifecycle variants are required for `session`, `turn`, and `item`? — RESOLVED**
   - Evidence: local validation of Codex 0.144.2 found the rollout outer discriminators `session_meta`, `task_started`, `task_complete`, and `response_item`; the architecture mapping assigns them to session observation, turn start/end, and redacted item lifecycle metadata. The rollout format is internal and history mode can omit item details.[VERIFIED: .planning/research/ARCHITECTURE.md; .planning/research/PITFALLS.md]
   - Decision: the allowlist covers `session_meta`; `task_started`; `task_complete` including terminal, interrupted, failed, and cancelled status values when present; and `response_item` with safe item type/status/timestamp/id fields. Legacy or newly introduced discriminators remain an unknown-event warning and do not enter the normalized DTO. The fixture matrix includes every accepted variant plus missing/unknown status and schema-drift cases, so the DTO remains open-world without silently treating unsupported variants as complete.[VERIFIED: D-01/D-02/D-04]

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|-------------|-----------|---------|----------|
| macOS | FSEvents and Darwin metadata identity | ✓ | Darwin 26.4.1 | None for supported target |
| Rust/Cargo | backend tailer, notify, SQLx | ✓ | rustc/cargo 1.96.0 | None required |
| Node.js/npm | frontend build and polling model | ✓ | Node 20.20.2 / npm 10.8.2 | Existing frontend build remains available |
| `zstd` CLI | local archive fixture inspection | ✓ | installed at `/opt/homebrew/bin/zstd` | Rust `zstd` crate for runtime |
| Codex Desktop rollout directory | real-source compatibility fixtures | not verified in this session | — | Use redacted fixtures; planner must add a human verification step |

**Missing dependencies with no fallback:** none for code execution; real Codex Desktop fixture coverage is a validation dependency, not a build dependency.[VERIFIED: command output]

**Missing dependencies with fallback:** installed Desktop fixtures are not confirmed; use committed redacted fixture corpus and require manual validation on the target Desktop build.[ASSUMED]

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Rust built-in test harness + Tokio tests; frontend currently has no test runner |
| Config file | none; backend uses Cargo conventions, frontend uses `package.json` scripts |
| Quick run command | `cargo test --manifest-path backend/Cargo.toml rollout -q` |
| Full suite command | `cargo test --manifest-path backend/Cargo.toml --all-targets` and `npm --prefix frontend run build` |

The repository already has backend unit/integration tests and frontend build/lint scripts, but no frontend test framework or Phase 2 fixture files were found.[VERIFIED: cargo metadata, backend/tests, frontend/package.json]

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| SRC-02 | appending a complete JSONL line is ingested without manual rescan; partial line waits for completion | integration | `cargo test --manifest-path backend/Cargo.toml rollout_tail_complete_line -q` | ❌ Wave 0 |
| SRC-04 | source health exposes enabled/readable state, lag, warning counts and offline transition | integration/API | `cargo test --manifest-path backend/Cargo.toml source_health_snapshot -q` | ❌ Wave 0 |
| ANLY-06 | malformed/unknown line, cursor rebuild and clock anomaly produce structured warnings without leaking payload | integration/privacy | `cargo test --manifest-path backend/Cargo.toml rollout_warning_privacy -q` | ❌ Wave 0 |
| LIVE-01 | multiple records remain selectable by `recordId`; status changes do not auto-switch selection | frontend unit/manual smoke | `npm --prefix frontend run build` plus browser smoke | ❌ Wave 0 |
| HIST-02 | restart resumes committed cursor; repeated active/archive scans produce one fact and safe archived upgrade | integration/recovery | `cargo test --manifest-path backend/Cargo.toml rollout_restart_dedup -q` | ❌ Wave 0 |

### Sampling Rate

- **Per task commit:** `cargo test --manifest-path backend/Cargo.toml rollout -q`
- **Per wave merge:** `cargo test --manifest-path backend/Cargo.toml --all-targets`
- **Phase gate:** full backend suite and `npm --prefix frontend run build`; manually exercise real macOS rename/archive/sleep behavior before `$gsd-verify-work`.[VERIFIED: config.json + environment audit]

### Wave 0 Gaps

- [ ] Redacted fixtures for active JSONL, partial final line, malformed line, unknown event, turn/item lifecycle, terminal/interrupted state, archive `.jsonl.zst` and active-to-archive transition.[VERIFIED: no Phase 2 fixtures found]
- [ ] Cursor/reconcile integration harness that can simulate append, truncate, replacement, rename and restart without touching the user's real Codex directory.[ASSUMED]
- [ ] Source-health DTO and API contract fixture covering lag `unknown`, warning counts, partial and offline.[ASSUMED]
- [ ] Frontend polling/selection tests or an explicitly documented browser smoke path; no frontend test runner currently exists.[VERIFIED: frontend/package.json]

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | limited | no remote account auth; retain loopback-only binding and existing mutation token for state-changing API calls.[VERIFIED: AGENTS.md + existing API security] |
| V3 Session Management | limited | do not add a browser session; keep atomic snapshots and server instance/revision identity for stale refresh handling.[VERIFIED: existing frontend/API model] |
| V4 Access Control | yes | only local loopback clients, existing mutation token, no arbitrary source path from request, and no API for raw rollout content.[VERIFIED: AGENTS.md + CONTEXT.md] |
| V5 Input Validation | yes | bounded line reader, regular-file/symlink checks, strict allowlist DTOs, UUID validation, unknown-event fallback, and structured errors without payload text.[VERIFIED: codex_catalog.rs + AGENTS.md] |
| V6 Cryptography | limited | do not hand-roll cryptography; retain existing UUID/token generation and filesystem permissions. No new cryptographic primitive is required for file identity.[VERIFIED: Cargo.toml + security boundary] |

### Known Threat Patterns for Rust + local JSONL ingestion

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| symlink or path replacement during scan | Tampering / Elevation | reject symlink candidates, open and re-check metadata, never accept a user-supplied arbitrary path.[VERIFIED: existing codex_catalog.rs + AGENTS.md] |
| oversized/deep/malformed JSONL | Denial of Service | hard line bound, bounded channels, per-line failure isolation, no raw logging.[VERIFIED: existing 1 MiB bound + STACK.md] |
| prompt/tool output enters DTO or warning | Information Disclosure | allowlist before channel, typed warning without source line, payload is dropped immediately.[VERIFIED: D-02 + PRIV-01] |
| cursor ahead of committed fact | Tampering / Data Loss | event, cursor, health and revision in one SQLite transaction.[VERIFIED: D-08 + writer.rs] |
| SQL-derived idempotency key collision or unbounded raw key | Tampering | canonical bounded key from validated source identity, event kind and source revision; SQLite unique constraint.[VERIFIED: D-07 + migration] |
| watcher callback blocks or floods writer | Denial of Service | callback only enqueue/coalesce wake-up; bounded owner channel and reconcile backoff.[VERIFIED: source/mod.rs + D-05] |

## Sources

### Primary (HIGH confidence)

- `backend/src/source/mod.rs`, `backend/src/source/codex_catalog.rs`, `backend/src/store/writer.rs`, `backend/src/domain/normalized_event.rs`, `backend/migrations/0001_phase1.sql` — current adapter, sink, generation, writer transaction, current idempotency and schema boundaries.[VERIFIED: codebase grep]
- `.planning/phases/02-rollout/02-CONTEXT.md`, `.planning/REQUIREMENTS.md`, `.planning/ROADMAP.md`, `.planning/research/STACK.md` — locked decisions, requirements, scope and existing stack.[VERIFIED: project artifacts]
- `.planning/research/ARCHITECTURE.md`, `.planning/research/PITFALLS.md` — project architecture and failure-mode research used to narrow Phase 2 recommendations.[VERIFIED: project artifacts]
- `cargo info notify@8.2.0`, `cargo info zstd@0.13.3`, package-legitimacy seam — registry/version/repository/legitimacy checks.[VERIFIED: command output]

### Secondary (MEDIUM confidence)

- [notify Watcher documentation](https://docs.rs/notify/8.2.0/notify/trait.Watcher.html) — watcher lifecycle, recursive mode, and rename/removal caveats.[CITED]
- [Apple File System Events](https://developer.apple.com/documentation/coreservices/file_system_events) — directory hierarchy notifications and rescan model.[CITED]
- [Rust macOS MetadataExt](https://doc.rust-lang.org/std/os/darwin/fs/trait.MetadataExt.html) and [Rust Metadata](https://doc.rust-lang.org/std/fs/struct.Metadata.html) — device/inode/generation, size and mtime accessors.[CITED]
- [zstd stream Decoder](https://docs.rs/zstd/0.13.3/zstd/stream/read/struct.Decoder.html) — sequential decoder over `Read`.[CITED]
- [JSON Lines specification](https://jsonlines.org/) — valid per-line JSON and final newline semantics.[CITED]
- [Serde attributes](https://serde.rs/attributes.html) and [Serde flatten](https://serde.rs/attr-flatten.html) — forward-compatible DTO strategies.[CITED]
- [Prometheus jobs and instances](https://prometheus.io/docs/concepts/jobs_instances/) — reachability separated from freshness/staleness as a health-model analogy.[CITED]

### Tertiary (LOW confidence)

- Retry hysteresis and the target Desktop's exact schema remain project-specific validation concerns; source-revision and health thresholds are fixed by the resolved Phase 2 contract.[ASSUMED]

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — locked manifest, cargo registry checks, and official crate docs.[VERIFIED: Cargo.toml + cargo info + official docs]
- Architecture: HIGH — aligned with locked CONTEXT decisions and existing writer/adapter boundaries.[VERIFIED: project artifacts + codebase grep]
- Pitfalls: MEDIUM — current code and project research are strong; target Desktop lifecycle variants and source ordinal availability still need real fixtures.[VERIFIED: project artifacts] [ASSUMED]

**Research date:** 2026-07-14
**Valid until:** 2026-08-13 for stable Rust/filesystem patterns; 2026-07-21 for Codex Desktop rollout schema assumptions.[ASSUMED]
