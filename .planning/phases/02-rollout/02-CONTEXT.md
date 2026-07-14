# Phase 2: 实时 Rollout 与来源健康 - Context

**Gathered:** 2026-07-14
**Status:** Ready for planning

<domain>
## Phase Boundary

在 Phase 1 已建立的 `SourceAdapter → NormalizedEvent → SQLite single-writer → projection → versioned API → React` 管线上，加入 Codex Desktop rollout 的增量采集、重启恢复、去重和来源健康信息。用户可以近实时观察多个本地 session 的变化，并知道数据是否延迟、缺失、部分可用或离线。

OTLP 精确增强、五阶段耗时分析、可交互时间线和历史详情属于后续阶段，不在本阶段扩展。

</domain>

<decisions>
## Implementation Decisions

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

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Product and phase requirements
- `.planning/PROJECT.md` — 核心价值、完全本地运行、隐私边界和长期架构边界。
- `.planning/REQUIREMENTS.md` — SRC-02、SRC-04、ANLY-06、LIVE-01、HIST-02 及其验收追踪。
- `.planning/ROADMAP.md` — Phase 2 目标、成功标准和架构边界。
- `.planning/phases/01-session/01-CONTEXT.md` — Phase 1 已锁定的单写者、allowlist、revision snapshot、API 和 React 边界。

### Research and source compatibility
- `.planning/research/STACK.md` — rollout JSONL 主源、`.jsonl.zst` 归档、notify + reconcile、游标和幂等策略，以及 Phase 2 依赖边界。
- `.planning/research/ARCHITECTURE.md` — adapter、privacy projector、normalized event、store、projection 和 API 的演进方式。
- `.planning/research/PITFALLS.md` — Codex rollout 持久化边界、未知 schema、压缩文件和恢复一致性的风险。

### Existing implementation boundaries
- `backend/src/source/mod.rs` — `SourceAdapter`、`SafeEventSink`、`CatalogScanHandle` 和扫描 owner 的并发边界。
- `backend/src/source/codex_catalog.rs` — 当前 Codex session 目录发现、plain/zstd 读取和脱敏事件入口。
- `backend/src/domain/normalized_event.rs` — 当前版本化事实、source identity、event kind 和 source revision 定义。
- `backend/src/domain/session.rs` — 当前 scan progress、scan state、generation 和 session 状态模型。
- `backend/src/store/writer.rs` — SQLite single-writer、generation、cursor、revision 和原子提交边界。
- `backend/src/store/queries.rs` — 已提交 catalog snapshot 的读取边界。
- `backend/src/api/dto.rs` — versioned API allowlist DTO。
- `frontend/src/model/catalog.ts` — 当前 scan state、session record 和 catalog snapshot 类型。
- `frontend/src/hooks/catalogPolling.ts` — 500ms non-terminal polling、last snapshot 保留和 abort/retry 生命周期。
- `frontend/src/hooks/useSessionCatalog.ts` — 目录选择、mutation refresh 和当前 session 状态连接点。

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `backend/src/source::SourceAdapter` 与 `SafeEventSink`：新增 rollout tailer 可沿用现有安全事件入口，不让原始 payload 越过异步边界。
- `spawn_managed_catalog_scanner_owner` 与 `CatalogScanHandle`：已有串行 generation owner、quiescence 和扫描请求合并机制，可承载 reconcile 与恢复扫描。
- `backend/src/store/writer.rs` 的 generation/revision/游标提交：新增事实、cursor、projection 和通知必须继续在单写者事务内提交。
- `frontend/src/hooks/catalogPolling.ts`、`useSessionCatalog.ts` 和 `CatalogStatus`：可复用 atomic snapshot polling、abort、last-known snapshot 和状态展示模式。

### Established Patterns
- React 只消费 DTO 和 committed snapshot，不做 revision join、source parsing、业务排序或阶段计算。
- 原始敏感正文在进入队列前由 source/privacy boundary 丢弃；日志只允许脱敏诊断。
- 同一毫秒使用文件顺序和 byte offset 稳定排序；解析失败跳过单行，不阻断其他 session。
- SQLite single-writer 是事实、游标、投影和 revision 的一致性边界；重复来源必须通过幂等 upsert 消除。

### Integration Points
- 在 `backend/src/source/` 增加 rollout watcher/tailer 和 cursor/reconcile 协作，输出扩展后的 `NormalizedEvent`。
- 在 domain/store/projection/API 层增加 rollout 生命周期、来源健康、延迟和 partial/offline 投影，但保持 catalog snapshot 的单 envelope 语义。
- 在 `frontend/src/model/catalog.ts`、polling hook、session selector 和状态组件中消费后端状态；当前选择只按 `recordId` 维持。
- 通过真实 rollout fixture、truncate/rename、半行、重启和重复归档场景验证恢复与隐私边界。

</code_context>

<specifics>
## Specific Ideas

- 用户明确选择：未知事件继续跳过并告警；采集安全生命周期元数据；保留来源时间并标记时钟异常。
- 用户明确选择：通知 + reconcile、物理文件游标、稳定幂等键、只提交完整行并从已提交位置恢复。
- 用户明确选择：后端统一计算状态和 ingest lag，保留结构化 partial/offline 原因，并沿用现有 polling 而非新增 SSE/WebSocket。
- 用户明确选择：一次聚焦一个 session，目标暂时不可用时不自动切换，刷新失败保留最后快照并自动重试。

</specifics>

<deferred>
## Deferred Ideas

- OTLP 精确 duration 和 rollout/OTLP identity merge — Phase 3。
- 五阶段分析、证据等级、互斥墙钟片段和未知区间 — Phase 4。
- 可交互时间线、缩放、跟随和历史详情 — Phase 5。
- 多 session 并排比较 — 属于 v2 comparison 能力，不纳入 Phase 2。

</deferred>

---

*Phase: 2-实时 Rollout 与来源健康*
*Context gathered: 2026-07-14*
