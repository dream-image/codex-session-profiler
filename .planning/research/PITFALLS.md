# Pitfalls Research

**Domain:** macOS 本地 Codex Desktop session 实时性能分析器
**Researched:** 2026-07-14
**Confidence:** MEDIUM

## Critical Pitfalls

### Pitfall 1: 把可读取的内部数据误当成稳定的 Desktop 观察 API

**What goes wrong:**
解析器绑定某一版 rollout JSONL、`state_5.sqlite` 或 Desktop 私有 app-server 连接后，Codex 自动更新便可能让 session 消失、字段全为空或采集器彻底断流。另起一个 `codex app-server` 只能观察由该进程承载的 thread，不能据此认为它能旁路订阅正在运行的 Desktop thread。

**Why it happens:**
rollout 可直接检查，app-server 又有完整的公开协议，容易让人忽略两者的契约边界。官方 app-server 文档描述的是客户端初始化连接并自行 `thread/start`/`thread/resume`；当前协议还把 thread 的磁盘 `path` 明确标为不稳定，ephemeral 或关闭持久化的 thread 也可能根本没有路径。rollout 则是 Codex 自身恢复会话的内部持久化模型，不是承诺长期兼容的第三方事件 API。

**How to avoid:**
把每个来源隔离为版本化 adapter。v1 使用只读 rollout 作为基线、官方 OTel 作为可选精确增强；不读取 Codex state DB，不注入 Desktop，不连接宿主私有 stdio。解析器按实际 capability 工作，允许未知类型和缺失字段，并把 `cli_version`、`app.version`、history mode、parser version 一同保存。未来只有在 Desktop 明确暴露受支持的 observer transport 时才新增 app-server adapter。

**Warning signs:**
Codex 更新后新 session 数量突然归零；未知事件比例骤增；所有 duration 变为 `null`；启用 ephemeral/禁用 history 后仍被报告成 parser 故障；Desktop 明明运行但 profiler 只看到自己启动的 app-server thread；代码中出现对内部 Rust enum、SQLite 表结构或固定 Desktop socket 的直接依赖。

**Phase to address:**
Phase 2（隐私与标准事件契约）确定 adapter/capability 边界；Phase 4（rollout 基线采集）验证真实 Desktop 数据；Phase 9（兼容加固）建立版本矩阵与降级门禁。

---

### Pitfall 2: 混淆时间戳语义，并把包含关系重复相加

**What goes wrong:**
面板显示负耗时、阶段占比超过 100%，或把网络等待、OTel 批处理延迟、rollout 写队列延迟算成“思考”。更隐蔽的错误是数字看起来合理，但 API、SSE、工具和 turn 的 duration 是不同测量边界，直接相加会重复计算。

**Why it happens:**
当前 rollout 外层 `timestamp` 是后台 writer 写入该行时生成的 UTC 毫秒时间，不等于事件真正发生时间；turn 内又有秒级 `started_at`/`completed_at` 和毫秒 duration。app-server 的 item 生命周期使用 Unix 毫秒，通知 envelope 的 `emittedAtMs` 是服务端发出通知的时间。OTel 还区分 source `Timestamp`、collector `ObservedTimestamp` 和实际接收时间。源码显示 `codex.sse_event.duration_ms` 测量的是等待下一次 stream poll 返回的时间，不是 JSON 解析 CPU 时间；`codex.api_request` 还是逐 attempt 记录。

**How to avoid:**
为每个标准事件保存 `occurred_at`、`observed_at`、`ingested_at`、`duration_ms`、`duration_semantics` 和 precision。上游给出的 monotonic duration 优先于两个 wall-clock 时间戳之差；rollout 外层时间只作为排序/估算证据。原始区间保留 inclusive duration，汇总通过 sweep-line 生成互斥 exclusive segment；turn 总耗时作为上界，不把子区间简单求和。检测时钟回拨、未来时间、跨源偏移和 `sum(exclusive) != active turn duration`。

**Warning signs:**
阶段占比大于 100%；API duration 明显短于整个模型流却被标成“完整模型耗时”；每个 SSE event 的 duration 被解释成处理耗时；OTel 到达后整条时间线整体后移；同一 turn 的完成时间早于开始时间；用数据库插入时间作为横轴。

**Phase to address:**
Phase 2 定义时间语义；Phase 5 用可控 session 校准 OTel 各事件边界；Phase 6 实现互斥核算与一致性检查。

---

### Pitfall 3: 仅依赖文件通知，忽略 partial line、替换、归档和压缩

**What goes wrong:**
运行中漏事件、重复导入整个 session，或在 Desktop 归档/压缩 rollout 后永久停止跟踪。profiler 重启后可能从错误 offset 开始，把半行 JSON 当成损坏数据，甚至把一个已移动文件识别成新 session。

**Why it happens:**
Apple 明确把 FSEvents 视为 advisory：事件可合并，kernel/user-space drop 后必须全量复扫，监控根目录也可能被移动或删除。Codex 的 active rollout 位于按日期分层的 `sessions/`，可移动到 `archived_sessions/`，冷文件还可能由 `.jsonl` 变为 `.jsonl.zst`。writer 虽按行 flush，但进程异常时仍可能留下未终止尾行；当前 Codex 自身也专门增加了尾行修复逻辑。

**How to avoid:**
把 FSEvents 只当唤醒信号，并配合低频 reconciliation scan。游标至少保存 canonical source id、设备/文件 identity、已提交完整行 byte offset、size、mtime、thread id 和可用 ordinal。只在读到换行后推进已提交 offset；partial tail 留在内存。identity 改变或 size 变小时进入 replace/truncate 分支。扫描 active、archived 和 `.jsonl.zst`，用 thread id 合并路径变化，避免 plain/compressed sibling 双重导入。全程只读，不对 Codex 文件加写锁或修复原文件。

**Warning signs:**
offset 大于文件大小；末行解析错误只在活跃 session 出现；同一 thread 在 active 与 archived 各有一条历史；出现 `.jsonl` 删除和 `.jsonl.zst` 创建后采集停止；FSEvents 报 `MustScanSubDirs`/drop 却没有 rescan；解析器把没有换行的尾部计为永久错误。

**Phase to address:**
Phase 3（SQLite 与可重放 writer）先固定游标事务语义；Phase 4 实现 tail/reconciliation/archive/compression；Phase 9 做故障注入和恢复验证。

---

### Pitfall 4: 假设事件只会到达一次且严格有序

**What goes wrong:**
重连后工具调用计数翻倍、已完成 session 的耗时继续变化，或先收到 completed 再收到 started 时生成负区间。历史 backfill 与 live tail 交叠，也会把同一 rollout 行写入两次。

**Why it happens:**
OTLP 为避免丢数据会重试 transient failure；在断连且确认丢失时，规范允许重发已被服务端实际接收的 batch，因此天然可能重复。Codex OTel 又是异步批量导出，事件可晚于 rollout 到达。rollout 当前 writer 内部有顺序并新增 optional ordinal，但旧版本没有 ordinal；路径移动、恢复写入和 metadata append 仍要求消费者幂等。app-server 断线后也不能假定所有 transient delta 可重放。

**How to avoid:**
使用来源原生的幂等键。rollout 优先 `(thread_id, ordinal)`，缺 ordinal 时使用 canonical file identity + committed line offset，并在 archive/path 迁移时保持 source id。OTel 优先 conversation id、call id/trace id、event name、source timestamp、duration、outcome 的稳定组合；没有可靠 identity 时标记低置信度而不是用到达序号冒充。事件写入与 source cursor 在同一 SQLite transaction 提交。允许有限 event-time reorder 和迟到 upsert，projection 必须可重放；前端只接收 committed revision，发现 revision gap 时重新抓快照。

**Warning signs:**
同一 call id 出现两个 tool segment；重复发送相同 OTLP batch 会增加总耗时；completed 事件先于 started 就被丢弃；backfill 与 watcher 同时运行时计数上涨；数据库唯一键只包含 timestamp；断网恢复后图表瞬间出现成倍事件。

**Phase to address:**
Phase 3 完成幂等存储与 crash replay；Phase 5 实现双源迟到关联；Phase 7 实现 revision gap/resync。

---

### Pitfall 5: 把阶段推断包装成精确事实

**What goes wrong:**
用户看到“思考 37.214 秒”却无法知道它其实只是一个未解释空档。审批等待、重试 backoff、collector 断流、缺失 delta 或用户输入等待都可能被错误归到思考；输出与模型流也可能重叠。

**Why it happens:**
五类阶段不是 Codex 原生互斥状态机。API 和工具有较好的 duration 证据，但“思考”“等待”“输出”通常来自 reasoning/message/stream 边界或剩余区间。reasoning item 表示可见摘要/项目，不等于隐藏 chain-of-thought 的连续执行时段。legacy rollout 还不会持久化全部 item started、delta 和工具瞬时事件。

**How to avoid:**
每个 interval 强制携带 `measured`、`derived`、`estimated` 或 `unknown`，并记录 evidence source 与 rule version。只把上游明确 duration 标为 measured；相同 call 的可靠 start/end 才能标 derived；相邻事件差值最多是 estimated。保留 unknown，不为了让五类凑满 100% 而猜测。先生成原始重叠 interval，再按公开、固定的优先级投影 exclusive segment；原始证据和投影结果分开。UI 使用“模型活跃/推断”而不是暗示可观察隐藏思维。

**Warning signs:**
rollout-only 历史也能得到全部精确阶段；所有 session 的 unknown 永远为零；任意空档默认叫 thinking；分类规则散落在 React 组件中；同一段时间同时计入 API、思考和输出；OTel 迟到修正时没有 precision/revision 变化。

**Phase to address:**
Phase 2 定义 evidence/precision 合同；Phase 6 实现版本化分类器、unknown 和 exclusive accounting；Phase 8 明确展示精度。

---

### Pitfall 6: 隐私过滤发生得太晚

**What goes wrong:**
即使最终 API 不返回正文，prompt、代码、命令、diff、密钥、用户邮箱或工具输出已经进入 SQLite、WAL、备份、debug log、崩溃报告或浏览器缓存。之后“删除字段”也无法证明它们从未落盘。

**Why it happens:**
rollout 可包含 base instructions、cwd/Git 元数据、user/agent response item 与工具数据。`otel.log_user_prompt = false` 只控制原始 prompt；OpenAI 官方安全说明仍要求把工具参数和输出视为敏感。当前 Codex OTel log 源码中 `codex.tool_result` 包含 arguments/output，通用 log metadata 还可包含 account id/email。OTLP endpoint 也能接收本机其他进程伪造的超大或恶意 payload。

**How to avoid:**
在 ingress adapter 内立即投影到严格 typed allowlist，只保留 event name、匿名 thread/turn/call 标识、时间、duration、状态、版本、模型和工具类别；未知 attribute 默认丢弃。raw DTO 生命周期止于单次请求/单行解析，不进入 channel、数据库、日志或错误文本。限制请求体和单行大小，拒绝压缩炸弹与深层 JSON。应用目录使用 `0700`、数据库/备份使用 `0600`；HTTP 仅绑定 loopback，同源 UI 默认无 CORS，设置 CSP 并对所有显示值转义。删除功能应覆盖 DB、WAL/SHM 和派生汇总，但绝不删除 Codex 原始 rollout。

**Warning signs:**
数据库可搜索到源代码片段、邮箱、绝对路径或 shell 命令；日志打印完整 OTLP body/rollout line；`NormalizedEvent` 仍含 `serde_json::Value`；未知字段被“先保存以后再说”；服务监听 `0.0.0.0`；浏览器详情页能展示原始 arguments/output。

**Phase to address:**
Phase 2 必须在任何持久化之前完成 allowlist；Phase 7 固定安全 API 边界；Phase 9 验证文件权限、CSP、删除和无网络外发。

---

### Pitfall 7: 自动改写全局 OTel 配置并承诺真正实时

**What goes wrong:**
安装 profiler 覆盖了用户已有的企业 collector、破坏 Codex 配置，或必须重启 Desktop 后仍让用户以为 receiver 已连接。页面把数秒批处理延迟显示成 Codex 自身等待；异常退出时未 flush 的 batch 又造成尾部缺口。

**Why it happens:**
OpenAI 规定 telemetry routing 只能配置在用户级 `~/.codex/config.toml`，项目级 config 不能覆盖。Codex OTel 是 opt-in、异步 batch，并在正常 shutdown 时 flush。配置模型面向一个 exporter，不能假设 profiler 可以无损追加第二个目的地。analytics metrics 与用户配置的 OTel logs 还是独立管线。

**How to avoid:**
默认只检测并展示配置，不静默修改。启用 OTel 必须获得明确确认，执行原子修改、保留原权限和可恢复备份；检测已有非本机 exporter 时停止而不是覆盖。明确提示需要重启 Desktop，并在 receiver 端显示最后 source timestamp、observed timestamp、arrival lag 与连接健康。rollout 始终作为无 OTel 时的基线；产品文案使用“近实时”，把 batch lag 与 Codex 阶段时间分离。

**Warning signs:**
用户已有 endpoint 被替换；项目 `.codex/config.toml` 中写了 `[otel]` 却不生效；Desktop 重启前 UI 显示“已连接”；第一批数据延迟到达时被画成 waiting；collector 停止后 Codex exporter 持续重试且没有 source-offline 告警；异常退出的 session 仍标 complete/high confidence。

**Phase to address:**
Phase 5（OTLP 精确增强）实现配置健康与显式启用流程；Phase 9 处理备份恢复、已有 exporter 冲突与断流降级。

---

### Pitfall 8: 用时间接近、cwd 或标题关联跨 session 数据

**What goes wrong:**
两个同时运行的 Desktop thread 被合并；CLI/IDE/subagent 混进主 session；恢复数天前的 thread 后，用户空闲被算作 session 执行耗时。并行 subagent 的耗时简单相加还会远大于主 turn 的 wall time。

**Why it happens:**
Codex 里的“session”至少涉及 thread id、session tree id、turn id、trace id、response id 和工具 call id。当前 thread 还可携带 `forked_from_id`、`parent_thread_id`；OTel 的 `conversation.id` 对应 thread，而同一 cwd/model/title 并不唯一。Desktop 与其他入口共享 `CODEX_HOME`，且来源字符串会随版本变化。部分 OTel 事件没有足够 turn id，只能在同一 conversation 内做受限时间关联。

**How to avoid:**
内部层级明确为 `thread(session) -> turn -> item/call`，另存可选 session-tree、parent 与 fork edge。只用精确 conversation/thread id 合并两个来源；缺少 id 的 OTel 事件保持 provisional/unmatched，不跨 thread 用时间猜。turn 内才允许受限时间窗关联，且必须保留 ambiguity。session 活跃耗时是各 turn active duration 之和，不包含 turn 之间的日历空闲。subagent 作为独立泳道，汇总区分 work sum、wall time 和 critical path。

**Warning signs:**
唯一关联条件是 cwd + 时间；同目录并行任务出现在一条时间线；恢复旧 thread 后 session 时长变成数天；`source = vscode` 被一律排除导致 Desktop session 消失；parent/child 并行耗时直接相加后超过主 turn；OTel unmatched 被强行塞入最近 session。

**Phase to address:**
Phase 2 定义 identity 模型；Phase 5 实现 exact-first correlation 和 provisional 状态；Phase 6 固定 turn/session/并行核算口径。

---

### Pitfall 9: 只按当前样本写严格 schema，忽略快速协议演进

**What goes wrong:**
某个新字段或新事件让整行反序列化失败；旧 session 因缺少新字段无法回看；Codex 更新后 parser 继续运行但静默漏掉关键边界，用户仍看到绿色“完整”。

**Why it happens:**
Codex 当前 main 在数天内连续加入 rollout ordinal、turn 起止时间、terminal error、尾行修复与 app-server notification emission timestamp。协议还保留过 `task_started`/`task_complete` 等兼容标签，并存在 deprecated-but-no-longer-emitted 事件。Desktop 内置 runtime 版本也不必等于仓库 main 或用户独立安装的 CLI。

**How to avoid:**
DTO 只提取需要的字段，新增字段默认忽略，optional 字段有显式缺失语义；未知 discriminant 进入 `SchemaUnknown` 而不是终止整个文件。逐行隔离错误并统计受影响的 thread/turn。使用脱敏 fixture corpus 覆盖目标 Desktop 版本、legacy/new history、active/archive/compressed、成功/失败/中断；保存 parser/projection version，规则变更可离线重放。兼容状态由 capability 与未知关键事件决定，而不是只比较版本字符串。

**Warning signs:**
使用完整上游 enum 且没有 unknown fallback；一个坏行使整个 session 失败；Codex 更新后 parse-error/unknown 计数上升但 UI 无提示；旧 session 被迁移后 duration 变成 0；开发机通过、目标 Desktop 内置 runtime 不通过。

**Phase to address:**
Phase 2 固定宽松 envelope；Phase 4 建立多形态 fixture；Phase 9 持续做版本兼容、未知事件与可重放迁移。

---

### Pitfall 10: 观察器自身制造明显性能开销

**What goes wrong:**
启动时扫描多年历史导致 CPU/磁盘飙升；长 session 每个 delta 都单独写 SQLite 并向浏览器发送整条时间线，最终 profiler 比 Codex 本身更卡。OTLP receiver 处理太慢还会触发 exporter 排队、重试或丢弃，使观测改变被观测对象。

**Why it happens:**
实现简单版本时，递归重扫、完整反序列化、每事件 transaction、无界 channel 和全量 React state 更新都很自然。rollout 可非常大，OTLP 又可能在一个 batch 中携带大量 records；FSEvents 合并后一次 wakeup 也可能覆盖多个目录变化。

**How to avoid:**
active `.jsonl` 仅从 committed offset 流式读取；历史 backfill 限流、可暂停并按需导入 `.zst`。解析后立刻丢弃正文，只保留小型标准事件。所有内部队列有界，数据库使用单 writer 和小批 transaction；source ingestion 优先于 UI fan-out，慢浏览器只丢 revision 通知并通过 REST resync。时间线 API 支持范围与 level-of-detail，SSE 只发送 revision/change kind；running duration 在前端本地 tick，不每秒落库。

**Warning signs:**
每次 FSEvent 都从文件头重读；启动时间与历史目录大小线性增长且无进度；数据库 transaction 数接近事件数；SSE payload 含完整 timeline；关闭浏览器能明显降低后端 CPU；channel 无容量上限；单个异常 OTLP body 可占满内存。

**Phase to address:**
Phase 3 建立 bounded pipeline/single writer；Phase 4 限流 backfill；Phase 7 设计 revision/range API；Phase 8 做 viewport 渲染；Phase 9 设资源上限。

---

### Pitfall 11: 把不完整或断流的 turn 永久当作运行中

**What goes wrong:**
Desktop 退出后 dashboard 的 waiting/thinking 还在增长；中断、失败、睡眠唤醒或 collector 断流被误判成正常活跃。历史报告因此会随查看时间继续变化。

**Why it happens:**
进程崩溃可能没有 terminal event，OTel 也只在正常 shutdown 尽力 flush。turn 合法终态包括 completed、interrupted 和 failed；来源无更新不等于“等待”。简单状态机通常在看到 started 后就用 `now - start`，直到收到 completed 才停止。

**How to avoid:**
把 turn 状态与 source health 分离。只有来源健康且有连续证据时才扩展 provisional active segment；进程/receiver offline、rollout identity 消失、系统长时间睡眠或 lag 超阈值时冻结在最后可信 evidence，并标 `partial`/`source_offline`。terminal event 到达后可幂等纠正；失败和中断保留各自状态。历史读取永不把当前 wall clock 当缺失结束时间。

**Warning signs:**
关掉 Codex 后耗时继续增长；失败 session 显示 completed；断网时 waiting 线性增长；历史列表刷新一次总耗时就变化；缺 terminal event 的 turn 没有 partial 标记；休眠一夜产生数小时“思考”。

**Phase to address:**
Phase 6 实现 lifecycle/quality state；Phase 7 对外暴露 source health；Phase 9 验证崩溃、休眠、断网和中断恢复。

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| 直接复用 Codex 内部完整 enum/crate | 少写 DTO | 任一上游 variant/字段变化都要求同步升级，旧数据难兼容 | Never for persisted boundary |
| 把 raw rollout/OTLP payload 先入库 | 调试方便 | 敏感正文进入 DB/WAL/备份，后续无法证明未落盘 | Never |
| 用 path + mtime 标识 rollout | 实现简单 | archive、压缩、replace、mtime 粒度碰撞造成重复/漏读 | Never |
| 只用 timestamp 去重和排序 | 无需额外游标 | 同毫秒事件碰撞，OTLP retry 重复，跨时钟乱序 | Never |
| 直接相加所有 duration | 快速得到图表 | 重叠阶段重复计时，占比超过 100% | Never |
| 自动覆盖 `~/.codex/config.toml` 的 exporter | 一键启用 | 破坏现有企业/个人 telemetry 路由 | Never |
| 启动时同步解析全部历史 | 历史立即完整 | 大量 I/O、慢启动、接触不必要正文 | 仅用户显式触发的小型一次性导入 |
| 分类结果无 rule/projection version | schema 简单 | 规则升级后新旧报告不可比较，也无法重算 | Never |
| 为未知空档指定默认阶段 | 时间线看起来完整 | 制造假精度，掩盖丢事件 | Never |
| 每个 live event 单独 transaction/全量推送 | 代码直观 | 写放大、UI 抖动、长 session 退化 | 仅短期原型，不得进入 v1 |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| Codex user config | 在项目 config 写 `[otel]` 或覆盖已有 exporter | 只检测用户级 config；显式确认、原子修改、保留权限与备份；冲突时停止 |
| OTLP/HTTP logs | 只支持一种 content type，假设按条实时到达 | 支持配置所需的 protobuf/JSON、`/v1/logs`、批量 records、body limit、迟到与重复 |
| OTel metrics/traces | 用聚合 histogram 重建单 session 时间线，或依赖未承诺的 span 目录 | v1 只消费结构化 logs；metrics 仅可做健康辅助，trace 等稳定目录出现后再接入 |
| OTel timestamp | 用 HTTP arrival time 作为事件时间 | 分开 source Timestamp、ObservedTimestamp、arrival；duration 用上游 monotonic 值 |
| Codex rollout | watcher 回调直接解析整个文件 | callback 只唤醒；按 identity/offset 读取完整新增行并周期 reconcile |
| Archived/compressed rollout | `.jsonl` 消失就结束 session 或把 `.zst` 当新文件 | active/archive/压缩视为同一 thread 的物理表示迁移 |
| Codex app-server | 另起进程后期待收到 Desktop 当前事件 | v1 不使用；只在拥有该 server/thread 或官方开放 observer attach 时接入 |
| Codex state SQLite | 直接查询内部表以发现 session | 从 rollout/session metadata 发现；维护 profiler 自己的 SQLite |
| Browser live channel | 向任意 Origin 开 CORS/WebSocket | 同源 loopback；SSE 仅发 revision，REST resync；CSP 和输出转义 |
| SQLite WAL | 删除主 DB 就认为数据已清除 | 同一连接 checkpoint/关闭后处理 DB/WAL/SHM，保留严格文件权限 |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| 每次变化全量扫描并解析历史 | 启动/刷新越来越慢，磁盘持续满载 | cursor + 增量读取；reconcile 先 stat；历史限流 | 历史达到数百 MB 或数千 session 时明显 |
| 对 raw JSON 构建完整长期对象树 | RSS 与最大 batch/rollout 行成正比 | 请求/行级解析，立即 allowlist projection，设置深度/大小限制 | 大 tool output、diff 或集中 OTLP batch 时 |
| 每事件一 transaction | 高 fsync/WAL 写放大，live 延迟上升 | 单 writer、小批 transaction，cursor 同事务提交 | 每秒数十到数百 stream event 时 |
| 每次更新发送完整时间线 | 带宽、序列化和 React commit 激增 | revision-only SSE + range/LOD REST | 长 turn 累积到数万 segment/event 时 |
| 无界 channel | receiver 看似稳定但内存不断增长 | bounded queue、明确 backpressure；UI lag 走 resync | 浏览器暂停、磁盘变慢或历史导入与 live 并发时 |
| 后端每秒持久化 running duration | WAL 持续增长，数值抖动 | 只持久化 evidence；前端基于可信 anchor 本地 tick | 任意长时间运行的 session |
| 同时解压大量 `.zst` | CPU 峰值影响 Codex | 并发上限、后台导入、active source 优先 | 多年历史首次导入时 |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| allowlist 在入库之后执行 | prompt、代码、密钥进入 DB/WAL/备份 | ingress 内 typed projection；raw payload 不越过 adapter |
| 打印解析失败原文 | 错误日志泄漏整条 rollout/OTLP body | 只记录 source id、offset、event type、错误类别和长度 |
| OTLP/UI 监听所有网卡 | 局域网访问、恶意注入或历史泄漏 | 仅 loopback；启动时验证 bind address；无默认 CORS |
| 接收任意本地文件路径 | 浏览器可诱导后端读取敏感文件 | 只在 canonical `CODEX_HOME` 已知 sessions/archive 下发现文件 |
| 信任 event 字符串并作为 HTML | 本机伪造 OTLP 导致 stored XSS | 不保存正文；React 默认转义；CSP；禁止 raw HTML |
| 数据文件沿用宽松 umask | 其他本机用户读取分析历史 | app dir `0700`，DB/backup `0600`，启动时检查并修正 |
| 备份 config 时改变权限或复制到公共目录 | config 中其他敏感设置泄漏 | 同目录受限临时文件、原子 rename、继承原权限、最小保留 |
| 用可逆原始 thread id 对外暴露 | 本机网页/截图泄漏稳定标识 | UI 使用 installation-keyed 派生 id，内部映射留在受限 DB |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| 把 OTel batch arrival 称为实时 | 用户把采集延迟误判为 Codex 卡顿 | 显示 source lag，产品文案使用“近实时” |
| 把 inferred gap 称为 thinking | 用户相信不存在的精确诊断 | 显示 evidence/precision；无证据为 unknown |
| 用 thread 首尾跨度当 session 耗时 | 恢复会话后出现数天耗时 | 累加 turn active duration，单独显示日历跨度 |
| 汇总直接相加 inclusive duration | 百分比超过 100%，无法比较 | 汇总 exclusive；详情保留 inclusive/overlap |
| 迟到事件让图形不断跳动却无说明 | 用户不信任 live 数据 | provisional 状态、revision 指示、完成后的稳定化 |
| Codex 更新后静默降级 | 看似正常但数据缺失 | 显示 parser compatibility、unknown count 和受影响区间 |
| 严格 Desktop 过滤导致空列表 | source 字符串变化后用户认为工具坏了 | 多信号 source policy；未知来源分组而不是丢弃 |
| session 永久显示 active | Codex 已退出但耗时增长 | source health 与 turn state 分离；断流冻结并标 partial |
| 把 subagent work sum 当 wall time | 并行任务看起来异常慢 | 分别展示 wall time、work sum 和未来 critical path |

## "Looks Done But Isn't" Checklist

- [ ] **实时 tail:** 末行没有换行时不推进 committed offset，补齐后只处理一次。
- [ ] **文件生命周期:** active rollout 归档、truncate、replace、压缩与恢复追加后仍映射到同一 thread。
- [ ] **OTLP 重试:** 完整重放同一 batch 不改变任何计数或耗时。
- [ ] **乱序:** completed 先于 started、OTel 晚于 rollout 时可最终收敛且无负区间。
- [ ] **时间语义:** SSE poll、API attempt、tool execution、turn e2e 在 UI 中没有被当成同一种 duration。
- [ ] **阶段可信度:** rollout-only 历史包含 estimated/unknown，不会伪装成全 measured。
- [ ] **独占核算:** 每个 complete turn 的 exclusive segment 不重叠且总和不超过 active duration。
- [ ] **隐私:** DB、WAL、备份、后端日志和前端响应均搜索不到 prompt、邮箱、命令、diff、arguments/output。
- [ ] **配置共存:** 已有非本机 OTel exporter 时不会被自动覆盖，未重启 Desktop 时不会误报已生效。
- [ ] **跨 session:** 同 cwd 并行 thread、resume、fork 和 subagent 不会按时间邻近串错。
- [ ] **异常终止:** crash、interrupt、failed、断网和 macOS sleep 不会产生持续增长的假等待。
- [ ] **版本漂移:** 未知字段可忽略，未知关键事件会降级 quality 并显示兼容告警。
- [ ] **大数据:** 大历史 backfill 与长 timeline 不阻塞 active session 采集，慢浏览器能 revision resync。
- [ ] **删除:** 删除 profiler 历史不触碰 Codex rollout，同时清理所有 profiler 派生数据。

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| parser 因 Codex 更新失配 | MEDIUM | 冻结受影响 session 为 `schema_unknown`；保存脱敏结构 fixture；新增 adapter mapping；按 projection version 重放 |
| rollout offset/identity 错误 | MEDIUM | 停止该 source；从最近安全完整行或文件头重读；依靠幂等键重建；事务性更新 cursor |
| OTLP 重复/乱序污染汇总 | MEDIUM | 修正 event identity；删除受影响 projection 而非 source evidence；按 turn 重放并发布新 revision |
| raw 敏感数据已落库 | HIGH | 立即停止服务；删除 DB/WAL/SHM/备份与日志；修复 ingress allowlist；重新从原始来源只提取 metadata |
| 覆盖用户 OTel config | MEDIUM | 停止 collector；从受限备份原子恢复；提示重启 Desktop；重新检测现有 exporter |
| source offline 导致假 active | LOW | 冻结到最后可信 evidence；标 partial/offline；恢复后接收迟到 terminal event 并幂等修正 |
| 历史扫描拖垮机器 | LOW | 取消 backfill；保留 committed cursor；降低并发/批大小；active ingestion 优先后续续跑 |
| 跨 thread 错误合并 | HIGH | 暂停受影响报告；按精确 conversation/thread id 拆分 evidence；重建 turn 与汇总；标记旧比较结果失效 |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 非稳定 Desktop API | Phase 2, 4, 9 | 目标 Desktop build 端到端采样；未知事件不崩溃；不连接私有 app-server/state DB |
| 时间语义与重复计时 | Phase 2, 5, 6 | 可控 session 对照；clock skew；exclusive 总和不越界 |
| 文件轮转/partial/FSEvents | Phase 3, 4, 9 | append 半行、rename、truncate、archive、`.zst`、drop 后无漏重 |
| 重连、重复与乱序 | Phase 3, 5, 7 | 重放 OTLP batch、live/backfill 交叠、乱序输入后结果幂等收敛 |
| 阶段推断假精度 | Phase 2, 6, 8 | 每段有 precision/evidence；无证据保留 unknown；UI 不暗示 chain-of-thought |
| 隐私泄漏 | Phase 2, 7, 9 | 扫描 DB/WAL/log/API；检查权限、bind、CSP、删除路径 |
| OTel 配置冲突/批延迟 | Phase 5, 9 | 已有 exporter、未重启、receiver 停机、异常退出场景正确降级 |
| 跨 session 错误关联 | Phase 2, 5, 6 | 同 cwd 并发、resume、fork、subagent fixtures 不串线 |
| Desktop 更新兼容性 | Phase 2, 4, 9 | 多版本 sanitized fixture replay；unknown critical event 触发 quality 降级 |
| profiler 性能开销 | Phase 3, 4, 7, 8, 9 | 大历史/长 turn/慢客户端下 active ingestion 延迟和内存有界 |
| 不完整 turn 假活跃 | Phase 6, 7, 9 | crash、failed、interrupt、sleep、offline 后 duration 冻结且标 partial |

## Sources

- [OpenAI Codex Advanced Configuration: observability and telemetry](https://learn.chatgpt.com/docs/config-file/config-advanced) — OTel opt-in、batch/shutdown flush、事件与 duration 目录；MEDIUM
- [OpenAI Codex Configuration Reference](https://learn.chatgpt.com/docs/config-file/config-reference) — telemetry 只能由 user-level config 路由、exporter 配置与 prompt 开关；MEDIUM
- [OpenAI Codex security guidance](https://learn.chatgpt.com/docs/agent-approvals-security#monitoring-and-telemetry) — prompt、工具参数/输出、collector retention/access 风险；MEDIUM
- [OpenAI Codex App Server README](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/app-server/README.md) — thread/turn/item lifecycle、订阅模型、重连边界与工具 duration；MEDIUM
- [OpenAI Codex protocol definitions](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/protocol/src/protocol.rs) — rollout item、session/thread identity、turn 时间与 optional ordinal；MEDIUM
- [OpenAI Codex rollout recorder](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/rollout/src/recorder.rs) — async ordered writer、write-time timestamp、flush/retry、partial-tail repair；MEDIUM
- [OpenAI Codex rollout compression](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/rollout/src/compression.rs) — `.jsonl`/`.jsonl.zst` 表示迁移与冷文件压缩；MEDIUM
- [OpenAI Codex session telemetry source](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/otel/src/events/session_telemetry.rs) — API/SSE/tool duration 与 log 中敏感 attributes；MEDIUM
- [OpenAI Codex SSE polling source](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/codex-api/src/sse/responses.rs) — `sse_event.duration_ms` 的实际 poll-wait 测量边界；MEDIUM
- [OpenAI Codex app-server notification timestamp change](https://github.com/openai/codex/commit/c39520f3d1522f2587694b52eba7d3eb39460137) 与 [rollout ordinal change](https://github.com/openai/codex/commit/5c19155cbd93bfa099016e7487259f61669823ff) — 当前协议快速演进的直接证据；MEDIUM
- [Apple File System Events Programming Guide](https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html) — coalescing、dropped event、root move 与 rescan 要求；MEDIUM
- [OpenTelemetry Logs Data Model](https://opentelemetry.io/docs/specs/otel/logs/data-model/) — Timestamp 与 ObservedTimestamp 语义；MEDIUM
- [OpenTelemetry Protocol Specification](https://opentelemetry.io/docs/specs/otlp/) 与 [OTLP Exporter](https://opentelemetry.io/docs/specs/otel/protocol/exporter/) — retry、ack ambiguity、duplicate delivery 与 batch transport；MEDIUM

---
*Pitfalls research for: Codex Session Profiler*
*Researched: 2026-07-14*
