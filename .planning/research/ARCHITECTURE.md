# Architecture Research

**Domain:** Codex Desktop 本地 session 实时性能分析器
**Researched:** 2026-07-14
**Confidence:** MEDIUM

## Architecture Decision

采用“只读 rollout 基线 + 本地 OTLP 精确增强”的双源架构：

- rollout JSONL 负责发现 Desktop session、恢复历史、确定 turn 生命周期，并保证未启用遥测时仍可工作。
- OTLP/HTTP logs 负责补充 `codex.api_request`、`codex.sse_event`、`codex.tool_result` 等带 duration 的精确证据。
- 两类输入先经过隐私 allowlist，再进入同一个版本化事件模型；分类、独占时间核算和质量判断只在后端实现一次。
- 浏览器先通过 REST 读取一致快照，再通过 SSE 接收 revision 通知。首版不需要 WebSocket。
- `codex app-server` 保留为未来事件源适配器，不附着或接管当前 Desktop 进程。

这套结构允许页面先显示 rollout 推导出的 provisional 结果，OTLP 批次稍后到达时再幂等修正，而不是要求两个来源严格同时到达。

## Standard Architecture

### System Overview

```text
┌──────────────────────────── Codex Desktop ────────────────────────────┐
│                                                                      │
│  app-server/core ──append──> $CODEX_HOME/sessions/**/rollout-*.jsonl │
│         │                                                            │
│         └──OTLP/HTTP logs──> 127.0.0.1:<otel-port>/v1/logs           │
└─────────────────────────────────┬────────────────────────────────────┘
                                  │
┌─────────────────────────────────▼────────────────────────────────────┐
│                    Rust Local Profiler Process                       │
│                                                                      │
│  Rollout watcher/tailer       OTLP receiver                          │
│          │                         │                                  │
│          └────────────┬────────────┘                                  │
│                       ▼                                               │
│          Privacy allowlist + Event normalizer                        │
│                       │                                               │
│                       ▼                                               │
│          Correlator + Phase projection engine                        │
│                       │                                               │
│                       ▼                                               │
│    Single-writer SQLite ──commit revision──> bounded broadcaster      │
│              │                                  │                    │
│              └──────── REST snapshot ───────────┤                    │
│                                                 └── SSE              │
└──────────────────────────────────────────────────────┬───────────────┘
                                                       │
┌──────────────────────────────────────────────────────▼───────────────┐
│                         React Dashboard                              │
│  session history | source health | phase summary | live timeline     │
└──────────────────────────────────────────────────────────────────────┘
```

### Component Responsibilities

| Component | Responsibility | Boundary |
|-----------|----------------|----------|
| Source discovery | 解析 `CODEX_HOME`，发现 active、archived、压缩 rollout | 只返回候选文件，不解析业务事件 |
| Rollout watcher/tailer | 增量读取完整 JSONL 行、维护 byte cursor、周期补扫 | 只读 Codex 文件，不修改或锁定 rollout |
| OTLP receiver | 接收本机 OTLP/HTTP protobuf 或 JSON batch，执行大小和鉴权检查 | 只监听 loopback；不向外转发 |
| Privacy projector | 从原始记录中只提取允许字段 | 原始 prompt、reasoning、命令、diff、参数、输出不得越过此边界 |
| Event normalizer | 把来源专有记录转换为版本化 `NormalizedEvent` | 容忍未知字段和未知事件类型 |
| Session correlator | 用 `conversation.id`、rollout session metadata 和活动时间窗关联 session/turn/call | 不做阶段含义判断 |
| Phase engine | 从标准事件投影 raw intervals、exclusive segments、quality state | 纯确定性、可重放、带规则版本 |
| Store writer | 串行执行事件插入、游标推进、投影更新和 revision 提交 | SQLite 唯一写入入口 |
| Query API | 返回 session、turn、timeline、汇总和来源健康快照 | 永不返回原始上游 payload |
| Live broadcaster | 提交后广播 revision/invalidation | UI 慢客户端不能阻塞采集 |
| React dashboard | 展示后端已分类的数据并管理视口状态 | 不在浏览器重复解析或分类 Codex 事件 |

## Event Source Architecture

### Source Priority

| Source | Role | Timing Quality | Limitation |
|--------|------|----------------|------------|
| rollout JSONL | 必选基线、历史回放、session/turn 生命周期 | turn 总耗时和部分边界可精确；细分阶段通常为 derived/estimated | 内部格式可演进，legacy history 不持久化全部 item/delta |
| OTLP/HTTP logs | 可选但推荐的精确增强 | API、stream poll、tool duration 可 measured | 需修改用户级 `config.toml` 并重启 Desktop；异步批量发送有延迟 |
| Codex hooks | 诊断或未来 fallback | 支持的工具可由 Pre/Post 边界推导 | 覆盖不完整、会增加 agent loop 开销，不作为 v1 主源 |
| app-server notifications | 未来适配器 | `turn/*`、`item/started`、`item/completed` 边界最完整 | 当前 Desktop 的 app-server 由宿主通过私有 stdio 持有，独立进程不能假设可订阅 |
| Codex state SQLite | 不使用 | 适合索引而非阶段时间线 | 内部 schema 耦合且缺少完整阶段事件 |

OpenAI 当前 App Server 文档说明默认 transport 是 stdio，WebSocket transport 仍是 experimental/unsupported；单独启动另一个 app-server 也不会镜像已运行 Desktop 进程的实时通知。因此 v1 不应围绕“附着 app-server”设计。

### OTLP Receiver Contract

OTLP 接收器只实现本项目需要的 `/v1/logs`，并执行以下顺序：

1. 验证 loopback、Content-Type、body 上限和安装时生成的本地 bearer header。
2. 解码 OTLP batch，但不记录 request body。
3. 立即投影 allowlist 字段；拒绝把未识别 attributes 直接序列化入库。
4. 将脱敏事件送入有界 ingest queue。
5. 数据持久化成功后返回成功；过载时返回可重试错误，而不是无限占用内存。

允许字段应限制为：`event.name`、`event.timestamp`、`conversation.id`、`duration_ms`、`event.kind`、`tool_name`、`call_id`、`success`、HTTP status、`model`、`originator`、`app.version` 和必要的 token 数量。

必须丢弃：`prompt`、`arguments`、`output`、reasoning 内容、message 内容、命令、diff、文件正文、账户 email/account id 以及未知 attribute。官方 Codex 源码显示 OTel log 版 `codex.tool_result` 可包含 arguments 和 output，因此“入库后再删除”不满足隐私约束。

### Rollout Incremental Tail

文件通知只作为“可能有变化”的唤醒信号，不能作为事实来源：

- 启动时递归扫描 active/archived rollout；活跃 `.jsonl` 增量读取，冷态 `.jsonl.zst` 只做完整导入。
- macOS 使用 `notify` 的 FSEvents backend 监控目录，同时定时 reconciliation，补偿事件合并、漏报、启动前写入和 rename。
- 每个 source 保存 `source_instance`、最后已提交的完整行 byte offset、文件 identity、大小、mtime 和 session id。
- 每次从 committed offset 重新打开文件并 seek；只提交以换行结束的完整记录。EOF 的半行不推进 cursor，下次继续读取。
- 文件缩短或 identity 改变时进入 truncate/replace 分支，重新确认首个 `session_meta` 并依靠 event identity 去重。
- archive 或日期目录移动通过 session id 识别为同一 source，更新路径而非新建重复 session。
- malformed 完整行记录 parse error 和 offset 后继续；未知类型只增加 schema-unknown 计数并保留最小 metadata，不保存 raw payload。
- byte cursor 与对应事件在同一事务提交。崩溃发生在提交前时允许重读，唯一约束负责消重。

### Desktop Source Identification

不要只按文件目录或单个固定字符串判断 Desktop。使用版本化 source policy 综合 `originator`、`source`、`thread_source`、CLI/app version 和 session metadata：

- 已知 Desktop 组合标记为 included。
- 明确 CLI/IDE/subagent 来源在 v1 标记为 excluded。
- 新值标记为 unknown，并在来源健康页显示；不要静默丢弃。

这样可避免 Codex 版本调整 originator 名称后整个采集器看似“没有 session”。

## Normalized Event Model

### Canonical Envelope

| Field | Meaning |
|-------|---------|
| `event_id` | 稳定去重 ID，由 source identity 和 source sequence 生成 |
| `schema_version` | 标准事件模型版本 |
| `source_kind` | `rollout`、`otlp_log`、未来 `hook`/`app_server` |
| `source_instance` | rollout session id 或 OTLP batch/process identity |
| `source_sequence` | byte offset、OTLP record index 或上游 event id |
| `observed_at_ms` | profiler 收到事件的时间 |
| `occurred_at_ms` | 上游事件的 UTC 时间 |
| `conversation_id` | Codex thread/conversation id |
| `turn_key` | 明确 turn id；没有时由 correlator 给出的稳定 turn ordinal |
| `call_id` | 可选 item/tool correlation id |
| `kind` | 标准事件判别值 |
| `duration_ms` | 上游明确给出的 duration；不可猜测 |
| `attributes` | 经过 allowlist 的有限 metadata |
| `precision` | `measured`、`derived`、`estimated`、`unknown` |

优先使用上游 `event.timestamp`，没有时使用 OTLP record timestamp。`occurred_at_ms` 只表示业务事件时间，不能参与 rollout 采集延迟计算；rollout 延迟固定使用本机 `observed_at_ms → committed_at_ms`，历史事件年龄绝不能写入 `lag_ms`。OTLP 批次延迟使用独立接收口径。

### Initial Mapping

| Input | Normalized Kind | Notes |
|-------|-----------------|-------|
| `session_meta` | `SessionObserved` | 建立 thread、来源、版本和 rollout path 关联 |
| `task_started` | `TurnStarted` | 打开活动 turn |
| `task_complete` | `TurnCompleted` | 使用上游 duration/TTFT；结束活动 turn |
| reasoning response item | `ReasoningObserved` | 只保留 item type/id/timestamp，不保留内容 |
| agent message/output item | `OutputObserved` | 只保留生命周期 metadata |
| function/custom tool call | `ToolRequested` | 用 call id 关联 result |
| function/custom tool output | `ToolFinishedObserved` | 不保留 output |
| `codex.api_request` | `ApiIntervalMeasured` | interval 为 `[timestamp-duration, timestamp]` |
| `codex.sse_event` | `StreamIntervalMeasured` | duration 是等待下一条 SSE event 的 poll 时间；按 event kind 再分类 |
| `codex.tool_result` | `ToolIntervalMeasured` | interval 为 `[timestamp-duration, timestamp]` |
| 未知关键类型 | `SchemaUnknown` | 触发兼容性状态，不进入猜测性分类 |

OTLP 可能早于 rollout metadata 到达。此时用 `conversation.id` 建立 provisional session，rollout 到达后合并；禁止以时间接近为由合并两个不同 conversation id。

### Idempotency and Ordering

- rollout 唯一键：`(conversation_id, source_kind, source_sequence)`，其中 sequence 使用已提交完整行 offset。
- OTLP 优先使用 `(conversation_id, event.name, call_id, event timestamp, batch ordinal)`；缺 call id 时加入 duration 和稳定 attribute hash。
- 所有事件按 `(occurred_at_ms, source_priority, source_sequence)` 重放，ingest 顺序不决定业务顺序。
- OTLP 是异步批量导出，迟到事件必须允许重算已经显示的 turn；页面显示 revision，而不是假设结果只增不改。
- 负 duration、结束早于开始或超出所属 turn 的 interval 不进入汇总，改为 `ClockAnomaly`。

## Phase Classification

### Semantic Rule

“思考”只能表示可观察到的模型/reasoning 活动区间，不代表读取或展示隐藏 chain-of-thought。UI 和 API 都应使用这一限定语义。

| Phase | Preferred Evidence | Fallback | Precision |
|-------|--------------------|----------|-----------|
| API 请求 | `codex.api_request` / websocket request duration | 同一请求的明确 start/end | measured 或 derived |
| 思考 | reasoning stream/item 边界；function-call argument generation 属于模型活动 | active model 区间扣除已知 API/tool/output/wait 后的剩余 | derived/estimated；不能伪装 measured |
| 工具调用 | `codex.tool_result` duration；未来 app-server item start/completed | tool call 到 matching output 的差值 | measured 或 derived |
| 等待 | approval request→decision、retry/backoff、sleep 等明确边界 | active turn 中仍无法归属的残差 | measured/derived；纯残差优先保留 unknown |
| 输出 | output-text/agent-message delta 或 item lifecycle | 最后模型/tool 事件到 agent message 完成 | measured/derived/estimated |

### Interval and Exclusive Segment Model

必须同时保留两层数据：

1. `raw_intervals`：按来源记录真实证据，允许嵌套和并行。
2. `exclusive_segments`：把 active turn 切成互斥墙钟区间，用于占比和总耗时。

直接相加 raw intervals 会在 API、reasoning、output 或并行工具重叠时超过 100%。exclusive projection 应执行 sweep-line union，并使用稳定优先级处理重叠：明确 approval/sleep waiting、tool、output、thinking、API、unknown。每个 segment 保留采用该类别的证据 ID 和规则版本。

并行同类 interval 计算墙钟 union，而不是把每个 worker/tool duration 全部累加。另提供 `work_duration_ms` 作为非独占工作量，但默认汇总只显示 wall-clock duration。

### Turn and Session Duration

- session 对应 Codex thread，可包含多个 turn。
- turn active duration 从 `TurnStarted` 到 `TurnCompleted`；运行中 turn 的 end 使用当前时间，仅用于 live display。
- session 汇总是各 turn active duration 之和，不包含用户在两个 turn 之间的空闲时间。
- 页面本地 tick 更新 open segment 的视觉长度，后端不需要每秒写库或广播。
- turn 完成后等待 OTLP lateness window；来源健康稳定后从 provisional 转为 final。迟到事件仍可产生新 revision。

### Quality State

| State | Meaning |
|-------|---------|
| `complete` | 关键生命周期完整，精确增强源无明显缺口 |
| `live_delayed` | rollout 已前进但 OTLP batch 落后 |
| `reconstructed` | 历史 session 只有 rollout，可回看但细分为估算 |
| `partial` | 缺失边界、进程异常、drop 或不可恢复 parse error |
| `schema_unknown` | 新 Codex 类型影响关键分类 |
| `clock_anomaly` | 来源时间不一致或产生非法 interval |
| `source_offline` | receiver 或 rollout 长时间无更新；断流时间不能记为等待 |

## Data Flow

### Live Ingestion Flow

```text
FSEvents/reconcile                    OTLP batch
        │                                 │
        ▼                                 ▼
complete JSONL lines                  bounded HTTP body
        │                                 │
        └──────────────┬──────────────────┘
                       ▼
             privacy projection
                       ▼
             normalized event batch
                       ▼
       correlate session/turn/call + dedupe
                       ▼
        recompute affected turn projection
                       ▼
    transaction: events + segments + cursor + revision
                       ▼
                    COMMIT
                       ▼
       broadcast revision → SSE → React invalidation
```

发布顺序必须是 commit 后 broadcast。否则浏览器收到 revision 后查询不到对应快照，会产生难以复现的闪烁和回退。

### Restart Recovery Flow

1. 打开 SQLite，校验 migration 和分类规则版本。
2. 恢复 committed source cursors 和尚未 final 的 turns。
3. reconciliation 扫描新文件、移动文件、变短文件和未导入历史。
4. 重读 cursor 后的完整行；唯一约束吸收崩溃前后的重复。
5. 对规则版本过旧或新增迟到事件的 turn 重放 projection。
6. 启动 HTTP/SSE 后发布当前 source health revision。

## Persistence Design

### SQLite Tables

| Table | Purpose |
|-------|---------|
| `sessions` | thread identity、来源、版本、创建/更新时间、quality state |
| `turns` | turn ordinal/id、start/end、status、TTFT、projection version |
| `source_files` | rollout path、identity、committed offset、mtime、parse 状态 |
| `events` | 仅存脱敏 NormalizedEvent，按 conversation/turn/time 索引 |
| `raw_intervals` | measured/derived evidence intervals |
| `exclusive_segments` | UI 和汇总使用的互斥阶段区间 |
| `phase_summaries` | session/turn 分类 union 和慢片段缓存 |
| `source_health` | 最后事件、lag、drop、schema unknown、receiver 状态 |
| `revisions` | commit 后 SSE catch-up/invalidation 序列 |
| `schema_migrations` | 数据库和 projection 版本 |

优先使用明确列和受限枚举；只给确有演进需要的脱敏 metadata 使用 JSON。不要建立“raw_payload”逃生列。

### Write Discipline

- 一个 Tokio writer actor 拥有所有写事务和 checkpoint 调度；采集器通过有界 MPSC 发送 batch。
- API 使用只读连接池；设置 busy timeout，短事务，避免长查询阻塞 checkpoint。
- WAL 适合本地读写并发，但 SQLite 官方在 2026 年披露并修复 WAL-reset race；应绑定已修复版本并确保只有 writer actor 执行写入/checkpoint。
- history backfill 按 batch 提交，不能把全量历史放进一个事务。
- 删除 session 时级联删除 profiler 数据，不触碰原始 Codex rollout。
- 数据目录使用 owner-only 权限；数据库、WAL、SHM 和本地 token 都位于 profiler 自己的应用数据目录。

## API and Realtime Delivery

### REST Boundary

推荐只暴露版本化的本地 API：

| Endpoint Class | Result |
|----------------|--------|
| sessions collection | 分页历史、active 状态、质量与阶段汇总 |
| session detail | metadata、turn 列表、来源健康、最新 revision |
| turn timeline | viewport 范围内的 exclusive segments 和必要 raw interval metadata |
| source health | rollout/OTLP 状态、lag、schema compatibility |
| privacy inventory | 实际保存字段列表和计数，不返回正文 |
| delete | 删除单个或全部 profiler 记录 |

时间线必须支持 range/level-of-detail 参数，避免大型 session 每次都传输全部事件。

### SSE over WebSocket

首版选 SSE：

- 数据方向只有 server→browser；控制、删除和查询继续用 HTTP。
- 浏览器原生 `EventSource` 支持重连，Axum 原生 SSE 支持 keep-alive。
- 事件只携带 `revision`、`session_id`、`change_kind`，不推送整条 timeline。
- 页面收到 revision 后拉取增量或使对应 query 失效，后端保持唯一事实源。

使用有容量上限的 Tokio broadcast channel。慢客户端出现 `Lagged` 时发送 `resync_required` 或关闭连接；客户端用 REST 读取最新 snapshot。绝不能让慢浏览器反压 SQLite writer。

SSE event id 使用数据库 revision。若 `Last-Event-ID` 已超出短期 revision 保留范围，返回 resync 指示而不是伪造连续性。15 秒 keep-alive 足以检测失效连接。

只有未来需要浏览器主动控制采集、双向过滤订阅或高频二进制帧时才引入 WebSocket。

## React Visualization Architecture

### Frontend Boundaries

```text
AppShell
├── SourceHealthBanner
├── SessionListPage
│   └── SessionList / Filters / QualityBadge
└── SessionDetailPage
    ├── LiveHeader / TurnSelector
    ├── PhaseSummary
    ├── TimelineViewport
    │   ├── TimeAxis
    │   ├── PhaseLanes
    │   └── SegmentInspector
    └── SlowestSegments / ErrorSummary
```

- Server state：REST snapshot + query cache；SSE 只驱动 revision invalidation。
- View state：缩放、平移、选中 segment、跟随/暂停由页面本地维护，不写回后端。
- Timeline 数据：后端给出已分类 segment；前端只做像素映射、裁剪和交互。
- Active segment：使用浏览器时钟从最后 snapshot 平滑延长，收到 revision 后校正。
- 大数据量：按时间窗口请求并虚拟化 lane；不要为每条 delta 创建 React component。
- Segment inspector：只展示类别、时间、duration、precision、evidence type、success/error metadata，不展示 prompt/tool body。

生产环境由 Rust 服务 Vite build，保持同一 loopback origin；开发环境才允许严格限定的 Vite origin。

## Recommended Project Structure

```text
codex-session-profiler/
├── backend/                     # cargo new --bin backend 创建
│   ├── migrations/
│   └── src/
│       ├── main.rs              # composition root / shutdown
│       ├── config/              # CODEX_HOME、ports、privacy policy
│       ├── domain/              # normalized events、intervals、quality
│       ├── ingest/
│       │   ├── rollout/         # discovery、watch、tail、parser
│       │   └── otlp/            # HTTP decode、auth、projection
│       ├── normalize/           # source DTO → canonical event
│       ├── correlate/           # session、turn、call identity
│       ├── classify/            # versioned phase projection
│       ├── store/               # writer actor、queries、migrations
│       ├── api/                 # REST、SSE、static assets
│       └── privacy/             # compile-time allowlist、redaction guard
├── frontend/                    # create-vite react-ts 创建
│   └── src/
│       ├── app/
│       ├── api/
│       ├── features/sessions/
│       ├── features/timeline/
│       ├── features/source-health/
│       └── shared/
└── .planning/
```

### Structure Rationale

- `ingest` 只理解来源协议，`domain` 和 `classify` 不依赖 JSONL/OTLP DTO。
- `privacy` 位于 normalize 之前，避免敏感字段通过 debug、queue 或通用 raw JSON 泄漏。
- `classify` 是纯投影模块，可对已存 normalized events 重放和升级。
- `api` 只查询 store，不读取 rollout 或重新分类。
- 前端按用户功能分区，timeline 组件不拥有 session 数据规则。

## Architectural Patterns

### Ports and Adapters

每个事件源实现统一 ingest port，核心只接收 NormalizedEvent。这样 app-server、hooks 或未来 CLI 支持可以增加 adapter，而不改分类和 UI。

**Trade-off:** 初期类型较多，但隔离 Codex 内部 schema 演进带来的重写范围。

### Event Log + Deterministic Projection

脱敏 normalized events 是事实，interval/summary 是可重建 projection。分类规则升级、迟到 OTLP 和 bug 修复都通过重放 affected turn 解决。

**Trade-off:** 比只保存最终 duration 多占少量本地空间，但提供可解释性和迁移能力。

### Single Writer + Commit Notification

所有状态变更串行入库，transaction 生成单调 revision，commit 后才通知页面。

**Trade-off:** 写吞吐不是最大化，但本机 Codex 事件量远低于 SQLite 单 writer 能力，正确性收益更高。

### Capability-Driven Precision

每个 session 根据实际收到的 evidence 计算 capability：rollout lifecycle、API duration、stream events、tool duration、item lifecycle。分类器依据 capability 降级，而不是依据 Codex 版本硬猜。

**Trade-off:** UI 必须展示 precision/quality，但可以避免升级 Codex 后静默产生假数据。

## Failure Handling

| Failure | Behavior |
|---------|----------|
| FSEvents 漏报 | 周期 reconciliation 从 committed cursor 补读 |
| JSONL 半行 | 保留 offset，不报 malformed，等待后续 append |
| JSONL malformed 完整行 | 记录 parse error，继续下一行，session 标 partial |
| rollout move/archive | 按 session id 更新 source path |
| OTLP receiver 未启动 | Desktop exporter 重试；rollout 基线继续，UI 标 source offline |
| OTLP batch 迟到/乱序 | 事件幂等插入并重算 affected turn |
| ingest queue 满 | OTLP 返回可重试错误；tailer保留 cursor；不丢弃后伪装完整 |
| SSE 客户端落后 | resync_required + REST snapshot |
| SQLite busy/corrupt | 停止推进 source cursor，健康页报错；不确认未持久化事件 |
| 未知 Codex event | 保留类型计数，受影响片段为 unknown，显示兼容警告 |
| profiler 崩溃 | committed cursor + unique key 实现 at-least-once 重放 |

## Security Boundary

- 所有 HTTP 监听只绑定 `127.0.0.1`/`::1`，不使用 `0.0.0.0`。
- Rust 后端同时服务静态前端；校验 Host/Origin，设置严格 CSP，不加载 CDN、远程字体或分析脚本。
- OTLP endpoint 使用随机本地 token header、body 上限、content-type allowlist 和请求超时。
- 只允许读取 canonical `CODEX_HOME` 下的已知 sessions/archive 路径；浏览器不能提交任意文件路径。
- profiler 绝不写 Codex rollout、state DB 或 app-server socket。
- 对 `config.toml` 的遥测配置必须显式确认、原子修改并保留备份；不能覆盖其他现有 OTel exporter 配置。
- 诊断日志只记录 event type、数量、offset、duration 和错误类别，不记录原始行或 OTLP attributes。
- owner-only 应用数据目录；删除分析数据时同时清理 SQLite WAL/SHM 中的 profiler 数据，但不删除 Codex 原始记录。
- 不进行任何网络 egress。未来导出功能也必须输出脱敏标准事件，而不是 rollout 原文。

## Scaling Considerations

| Local Scale | Architecture Adjustment |
|-------------|-------------------------|
| <10k sessions / 单个活跃 session | 单进程、单 writer、直接 range query 足够 |
| 10k–100k sessions / 大型 timeline | 历史 backfill 限流、分页、viewport query、summary materialization |
| 超大 rollout 或多年历史 | 冷数据按 turn 分区导入、后台 compaction、可配置 retention；仍无需分布式服务 |

### Scaling Priorities

1. **首个瓶颈：** 页面请求整条大型 timeline。先做 range/LOD 和 lane virtualization。
2. **第二个瓶颈：** 首次历史导入与 live 采集争用 writer。给 live batch 更高优先级并限制 backfill batch。
3. **第三个瓶颈：** 规则升级全库重算。按 projection version 懒重算被访问或 active 的 turns。

## Anti-Patterns

### 直接把 rollout JSON 传给 React

**Why bad:** 泄漏正文、把兼容逻辑复制到浏览器、无法统一 OTLP 与 rollout。

**Instead:** 后端在隐私边界内转换为稳定、脱敏的 NormalizedEvent 和 segment DTO。

### 把相邻事件时间差全部叫“思考”

**Why bad:** 差值可能包含网络、审批、重试、工具排队或采集延迟。

**Instead:** 保留 precision 和 unknown，只在存在 reasoning/model evidence 时归类。

### 依赖文件通知推进 offset

**Why bad:** FSEvents 可以合并、延迟或漏掉细粒度 append；重启也没有旧通知。

**Instead:** 通知负责唤醒，文件内容和 committed cursor 负责事实，周期扫描负责收敛。

### 在 commit 前推送 live update

**Why bad:** UI 看到不存在或随后回滚的状态。

**Instead:** transaction 生成 revision，commit 成功后广播。

### 无界 channel 或每秒持久化 running duration

**Why bad:** 慢客户端或长 session 会放大内存和写放大。

**Instead:** 有界 channel、lag/resync、前端本地 tick、仅在状态变化时提交。

### 强行附着现有 Desktop app-server

**Why bad:** transport 属于宿主，版本和启动方式不保证可旁路订阅；另起进程还可能造成同一 rollout 的并发控制风险。

**Instead:** v1 使用官方 OTel 路由和只读 rollout；未来仅在 Desktop 明确暴露受支持 socket 时增加 adapter。

## Build Order

1. **脚手架与 composition root**
   - 后端用 `cargo new --bin backend`。
   - 前端用 create-vite `react-ts` 模板。
   - 建立同源静态服务、应用数据目录和 shutdown 边界。

2. **隐私与标准事件契约**
   - 定义 allowlist、NormalizedEvent、precision、quality、interval 和 projection version。
   - 准备只含 metadata 的 sanitized fixtures；先阻止 raw payload 入库。

3. **SQLite 与可重放 writer**
   - migrations、唯一键、single writer、source cursor、revision/outbox。
   - 先验证 crash/replay/idempotency，再接实时来源。

4. **Rollout 基线采集**
   - discovery、Desktop source policy、完整行 tail、FSEvents + reconciliation、历史 backfill。
   - 交付 session/turn 生命周期和 reconstructed 历史。

5. **OTLP 精确增强**
   - loopback `/v1/logs`、protobuf/JSON decode、token、body limit、严格 projection。
   - 双源 correlation、迟到修正和 source health。

6. **阶段投影与独占核算**
   - raw intervals、五阶段规则、unknown、sweep-line exclusive segments、质量状态。
   - 先以离线重放验证总时长和 evidence，再连接 UI。

7. **REST + SSE 交付层**
   - 快照、分页、timeline range、source health、delete。
   - bounded broadcast、keep-alive、revision catch-up 和 lag resync。

8. **React 实时面板**
   - 历史列表、单 session timeline、阶段汇总、precision/quality、跟随/暂停。
   - viewport/virtualization 和 active segment 本地 tick。

9. **兼容与安全加固**
   - Codex 版本未知事件、truncate/archive、OTLP 断流、SQLite 恢复、权限、CSP、配置备份。
   - 最后再增加比较、subagent 泳道或导出，避免扩大 v1 核心边界。

## Integration Points

### External Interfaces

| Interface | Integration Pattern | Notes |
|-----------|---------------------|-------|
| Codex user config | 用户确认后写入 user-level OTel exporter | 项目级 config 不能覆盖 telemetry routing；需重启 Desktop |
| Codex rollout | canonical path 下只读 scan/tail | 不持有写锁，不依赖 state DB schema |
| OTLP/HTTP | loopback receiver，protobuf/JSON | 异步批量到达，必须支持迟到和重试 |
| Browser | 同源 REST + SSE | 生产无 CORS；开发只允许 Vite origin |
| App Server | future adapter | 使用当前安装版本生成 schema；不作为 v1 Desktop 来源 |

### Internal Boundaries

| Boundary | Communication | Invariant |
|----------|---------------|-----------|
| ingest → privacy | 原始来源 DTO | 原始 payload 生命周期止于此 |
| privacy → normalize | allowlisted DTO | 未知字段默认丢弃 |
| normalize → writer | bounded MPSC batch | event identity 已稳定 |
| writer → classifier | transaction-local affected turn | projection 可重复执行 |
| writer → live | committed revision | 不发布未提交状态 |
| API → React | versioned sanitized DTO | React 不解析 Codex schema |

## Sources

### Primary / Official

- [OpenAI Codex Advanced Configuration — Observability and telemetry](https://learn.chatgpt.com/docs/config-file/config-advanced) — OTel exporters、事件和 duration；MEDIUM confidence
- [OpenAI Codex Configuration Reference](https://learn.chatgpt.com/docs/config-file/config-reference) — user-level telemetry routing 与 exporter 配置范围；MEDIUM confidence
- [OpenAI Codex App Server README](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md) — transport、lifecycle、item/turn event 与 backpressure；MEDIUM confidence
- [OpenAI Codex App Server protocol v2](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/src/protocol/v2.rs) — 当前 typed notification 和 item duration 字段；MEDIUM confidence
- [OpenAI Codex session telemetry source](https://github.com/openai/codex/blob/main/codex-rs/otel/src/events/session_telemetry.rs) — `conversation.id`、API/SSE/tool duration 与敏感 log attributes；MEDIUM confidence
- [OpenAI Codex SSE polling source](https://github.com/openai/codex/blob/main/codex-rs/codex-api/src/sse/responses.rs) — SSE poll duration 的测量边界；MEDIUM confidence
- [OpenAI Codex rollout recorder](https://github.com/openai/codex/blob/main/codex-rs/rollout/src/recorder.rs) — rollout JSONL 持久化机制；MEDIUM confidence
- [OpenAI Codex Hooks](https://learn.chatgpt.com/docs/hooks) — Pre/Post tool 覆盖范围与限制；MEDIUM confidence
- [Axum SSE documentation](https://docs.rs/axum/latest/axum/response/sse/) — SSE stream 与 keep-alive；MEDIUM confidence
- [Tokio broadcast documentation](https://docs.rs/tokio/latest/tokio/sync/broadcast/) — bounded fan-out 与 lag handling；MEDIUM confidence
- [notify documentation](https://docs.rs/notify/latest/notify/) — macOS FSEvents watcher；MEDIUM confidence
- [SQLite WAL documentation](https://sqlite.org/wal.html) — WAL concurrency、checkpoint 和 2026 WAL-reset 修复；MEDIUM confidence

### Direct Local Validation

- 2026-07-14 本机内置 `codex-cli 0.144.2` 生成的 App Server JSON Schema：`item/started.startedAtMs`、`item/completed.completedAtMs` 和工具 `durationMs` 可用，但运行中的 Desktop app-server 未暴露独立 observer transport。
- 本机 rollout 外层为带毫秒 UTC timestamp 的 JSONL，包含 `session_meta`、`task_started`、`task_complete`、`response_item` 等；具体持久化事件受 history mode 和 Codex 版本影响。

## Confidence and Open Questions

| Area | Confidence | Reason |
|------|------------|--------|
| OTel API/tool duration | MEDIUM | 官方文档与源码交叉验证，但 Desktop transport/版本可改变可用事件集合 |
| rollout lifecycle tail | MEDIUM | 本机和官方源码均验证；格式是内部持久化模型，需宽松解析 |
| App Server 非主源决策 | MEDIUM | 官方 transport 文档加本机进程验证；未来 Desktop 可能开放 socket |
| SSE delivery architecture | MEDIUM | Axum/Tokio 官方模式成熟，需求是单向更新 |
| thinking/output 精确划分 | MEDIUM/LOW | 依赖 stream event 可用性；没有 delta 时必须降级为 estimated/unknown |

实施阶段仍需验证：Desktop 当前启用 SSE 还是 Responses WebSocket transport、OTLP batch 实际延迟、同一 thread 多 turn 的 correlation 字段、压缩 rollout 的生命周期，以及 `config.toml` 已存在其他 exporter 时的共存策略。

---
*Architecture research for: Codex Session Profiler*
*Researched: 2026-07-14*
