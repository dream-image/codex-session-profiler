# Feature Research

**Domain:** 本地 Codex Desktop session 性能分析与 tracing 面板
**Researched:** 2026-07-14
**Confidence:** MEDIUM

## Research Conclusions

首版应把一个 Codex thread 视为 session，把每次 `turn` 视为一次连续执行窗口。session 汇总必须累加各 turn 的活跃执行时间，不能把两次提问之间数小时或数天的用户空闲算作 Codex 耗时。

最可靠的数据采集方案是双源融合：使用 Codex 官方 OTel 日志导出获得 API、流事件和工具调用的精确 duration；只读监听 `~/.codex/sessions/**/rollout-*.jsonl`，用于快速发现 Desktop session、turn 生命周期和结构化事件边界。当前官方文档明确说明 OTel 导出是 opt-in、批量异步发送并在退出时 flush，因此“实时”只能承诺近实时，UI 必须显示采集延迟。历史 session 若创建时未启用 OTel，只能做基于 rollout 时间戳的近似回放。

五类阶段不能全部宣称精确：API 请求与工具调用可以直接采用 duration；思考、等待和输出往往只能根据 reasoning/message 事件、流事件及相邻边界推断。每个阶段片段必须标记 `measured`、`derived` 或 `unknown`，并展示证据来源。否则面板会产生看似精确但实际错误的数字。

隐私过滤必须发生在写入数据库之前。即使 `otel.log_user_prompt = false`，官方事件目录仍说明工具结果可能含 output snippet，而 rollout 本身包含消息与工具正文。采集器应使用字段 allowlist，仅保存时间、类别、状态、版本、模型、工具名和匿名 session 标识，不保存 prompt、reasoning 内容、命令参数、diff 或工具输出。

## Feature Landscape

### Table Stakes (Users Expect These)

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| 数据源安装与健康检查 | 没有清晰的“已连接/未配置/延迟/断流”，用户无法信任结果 | MEDIUM | 检测 `CODEX_HOME`、OTel 配置、receiver 端口、最近事件时间和 Codex 版本；提供配置片段并提示重启，不静默修改用户配置 |
| 实时发现 Codex Desktop session | 核心场景是打开面板即可看到当前任务 | HIGH | 监听新 rollout 和 OTel `conversation_id`；优先用 `originator = Codex Desktop` 过滤，因为本机验证显示 Desktop 的 `source` 仍可能是 `vscode` |
| 多活动 session 选择 | Desktop、CLI、IDE 与 subagent 可共享同一 `CODEX_HOME` | MEDIUM | 默认只列 Desktop 主 session；未知来源、子代理或多个活动 session 明确分组，禁止自动串错数据 |
| Turn 生命周期与正确的时间口径 | thread 可跨多天恢复，首尾时间差不是执行耗时 | MEDIUM | 展示 session 总活跃时间、每 turn 耗时及可选日历跨度；只在 turn 内计算阶段与等待 |
| 五类自动阶段 | 用户明确需要思考、API 请求、工具调用、等待、输出 | HIGH | 内置版本化规则；保留 `unknown`，不要强行把所有间隙归类 |
| 可缩放的实时时间线 | tracing 工具的基本诊断入口 | HIGH | 按 turn 分组，阶段颜色固定；支持缩放、平移、悬停、选中详情、跟随实时、暂停跟随 |
| 阶段耗时汇总 | 用户需要立即知道时间花在哪里 | MEDIUM | 展示活跃总时长、各阶段独占耗时、占比、次数、最长片段；总占比应为 100% |
| 独占耗时与原始跨度区分 | 嵌套/重叠事件直接相加会超过 session 总时长 | HIGH | 汇总使用无重叠的 exclusive duration；详情保留原始 inclusive duration 和父子/重叠关系 |
| 事件/阶段详情抽屉 | 只看颜色条无法解释瓶颈 | MEDIUM | 显示开始、结束、duration、分类、状态、工具名、模型、证据源和置信度；不显示正文 |
| 错误与慢步骤定位 | 性能分析工具必须能指出异常 | MEDIUM | 失败片段醒目标记；列出最慢 API、最慢工具、最长推断等待和失败次数 |
| 数据完整性与不确定性提示 | 批处理、崩溃、schema 变化和缺失配对都会造成假结论 | HIGH | 检测延迟批次、丢弃计数、缺 start/end、partial JSONL、未知事件、时钟倒退、未安装 OTel 的历史 session；影响范围内降级置信度 |
| 本地历史记录 | 用户已明确要求执行后回看 | MEDIUM | 按最近、耗时、模型、版本和状态浏览；支持 session 详情、单项删除和清空全部 |
| 重启恢复与幂等去重 | Desktop 和 profiler 都会重启，JSONL 还会继续追加 | HIGH | 保存文件 offset/事件指纹；处理 truncate、rename、未完成末行和重复 OTel 批次 |
| 兼容性状态 | Codex 更新频繁，非公开 rollout schema 可能变化 | HIGH | 保存 `app.version`/`cli_version` 与 parser 版本；未知字段原样忽略，未知事件计数并提示“部分兼容” |
| 默认隐私保护 | session 中可能包含代码、密钥、prompt 与工具输出 | HIGH | 仅绑定 loopback；入库前字段 allowlist；默认 prompt logging 关闭；支持保留期限、删除和“实际保存字段”检查页 |
| 清晰的实时状态 | 用户需要区分运行中、空闲、已完成和数据延迟 | LOW | 状态至少包括 collecting、active、idle、completed、partial、source offline |

### Differentiators (Competitive Advantage)

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| Codex 双源融合 | OTel 提供精确 duration，rollout 提供 session/turn 结构与快速发现 | HIGH | 两源按 conversation/thread id、turn id、事件时间和类型相关联；冲突时保留两个证据而非覆盖 |
| 实测/推断/未知三级证据 | 用户能判断数字是否可信，这是通用 tracing UI 通常不会为 Codex 推断专门处理的能力 | HIGH | 每个片段、汇总行和 session 都有 confidence；点击可查看分类依据 |
| Codex 五阶段独占时间预算 | 直接回答“这次任务时间花在哪里”，比通用 span 树更贴近用户目标 | HIGH | 用 sweep-line 生成互斥片段；思考与输出不得用隐藏 chain-of-thought 内容判断 |
| 内容零持久化 | 保留诊断价值，同时避免把代码和会话复制到另一个数据库 | MEDIUM | 结构解析后立即丢弃正文；数据库 schema 不提供正文列，降低误存风险 |
| 数据质量诊断 | 对“为什么这段是空白/数字不完整”给出具体原因 | MEDIUM | 健康面板列出来源延迟、未配对事件、unknown 类型、版本漂移和丢弃事件 |
| Session 瓶颈摘要 | 不要求用户先学会读复杂 trace | MEDIUM | 自动给出最大耗时阶段、最慢工具/API、最长未知间隙和受不完整数据影响的结论 |
| Codex 版本回归比较 | 帮用户判断升级后是否变慢 | HIGH | v1.x 按模型、Codex 版本和相似工作区比较 turn 分布；不在 MVP 承诺因果结论 |
| Subagent 泳道 | 多代理任务可看父 session 与子代理并行耗时 | HIGH | v1.x；依赖 parent thread metadata，汇总必须避免把并行子代理简单相加 |

### Anti-Features (Commonly Requested, Often Problematic)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| 展示原始 chain-of-thought | 用户想知道“思考”具体做了什么 | 原始 reasoning 可能不可用、加密或敏感，且与耗时分类无关 | 只展示“思考阶段”、duration、事件数量和证据置信度，不保存内容 |
| 声称五类耗时全部精确 | 精确数字更有说服力 | 官方事件没有为所有阶段提供完整 start/end；会制造错误结论 | 明确标记 measured/derived/unknown，并给出误差/缺失提示 |
| 自动注入或修改 Codex Desktop/Codex++ | 看起来可获得最实时的内部事件 | 依赖 Electron/私有协议，更新即失效且扩大安全面 | 使用官方 OTel 配置与只读 rollout 监听 |
| 未经确认改写 `~/.codex/config.toml` | 降低首次配置步骤 | 可能覆盖用户 profile、企业策略或自定义 exporter | 生成最小配置片段、检测冲突并由用户确认后手动应用 |
| 保存 prompt、diff、命令和工具输出 | 详情看起来更完整 | 重复存储敏感数据，违背项目约束；OTel tool result 还可能包含 snippet | 严格字段 allowlist，只保存工具类别、状态和耗时 |
| 云同步、账户与团队协作 | 方便多设备查看 | 与本地隐私核心冲突，并引入认证、加密和合规成本 | 只在本机存储；未来可提供显式脱敏导出文件 |
| 首版做完整 OTel/Jaeger 替代品 | 通用查询和 service graph 很强大 | 单用户 Codex session 不需要服务拓扑、TraceQL 或告警平台 | 只实现固定的 Codex session 视图和少量过滤 |
| 首版做 token 成本账单 | LLM observability 产品普遍提供成本 | 价格随时间/套餐变化，且用户当前核心问题是时间 | v1 可显示已有 token 元数据；成本计算推迟到需求被验证后 |
| 把 turn 之间的空闲算作等待 | 容易从 thread 首尾时间计算 | 用户离开数小时会完全扭曲结果 | 等待只在活动 turn 内计算；单独展示 thread 日历跨度 |
| 后台扫描并解析所有历史正文 | 便于一次性导入 | 大 rollout 会拖慢甚至耗尽内存，也不必要地接触敏感内容 | 流式读取结构字段、按需索引、限制单次工作量并显示导入进度 |

## Classification Semantics

| Phase | Preferred Evidence | Fallback | Confidence Rule |
|-------|--------------------|----------|-----------------|
| API 请求 | `codex.api_request` / websocket request duration | 对应请求开始/完成事件边界 | 有官方 duration 为 measured；配对推导为 derived |
| 工具调用 | `codex.tool_result` 或 `tool.call.duration_ms`、明确 call/output 配对 | rollout 的 tool call 到 output 时间差 | 官方 duration 为 measured；rollout 差值可能包含审批/排队，只能 derived |
| 思考 | reasoning item/流事件位于活动 turn 内的边界 | 从 API 活动中扣除已知工具与输出后的模型工作区间 | 不允许读取 reasoning 正文；缺少起止边界时为 derived/unknown |
| 输出 | agent message 开始/完成或输出 delta 时间范围 | 最后 reasoning/tool 事件到 agent message 完成 | 只有完整 delta/边界时可 measured，否则 derived |
| 等待 | 明确审批等待、重试/backoff、外部等待事件 | 活动 turn 内无法归属的剩余间隙 | 明确事件可 measured/derived；纯残差必须标为 derived，不得吞掉 unknown |

关键规则：阶段汇总只覆盖 active turn；并发事件使用 exclusive accounting；无足够证据的区间保留 `unknown`，不能为了凑满五类而伪造分类。

## Data Quality States

| State | Trigger | UI Behavior |
|-------|---------|-------------|
| Complete | turn 正常结束，关键事件配对完整，采集延迟在阈值内 | 正常显示 |
| Live delayed | OTel 最近批次落后 rollout 事件 | 保持 session active，显示“遥测延迟”，暂不冻结汇总 |
| Reconstructed | 历史 session 无 OTel 精确 duration | 时间线可看，汇总标记为估算，不参与默认版本对比 |
| Partial | 缺起止事件、进程异常退出、JSONL 末行未完成或有 dropped count | 顶部警告并标出受影响区间 |
| Schema unknown | 新 Codex 版本出现未知关键事件 | 保留原始类型计数，相关区间为 unknown，显示兼容性警告 |
| Clock anomaly | 结束早于开始、事件明显乱序或来源时钟不一致 | 不输出负 duration；隔离异常片段并提示 |
| Source offline | receiver 不可达或 rollout 长时间无更新 | 冻结当前数据，不把断流时间算入等待 |

## Feature Dependencies

```text
[配置引导与来源健康]
    ├──requires──> [本地 OTLP/HTTP 日志接收]
    └──requires──> [只读 rollout 发现/增量监听]

[OTel 接收] ───────────────┐
[rollout 监听] ────────────┼──> [版本化标准事件模型]
                           │          ├──> [session/turn 关联]
[入库前隐私 allowlist] ────┘          │         ├──> [实时状态流]
                                      │         └──> [本地历史]
                                      └──> [完整性检测]

[session/turn 关联] ──> [阶段分类器] ──> [独占时间核算]
                                               ├──> [时间线]
                                               ├──> [阶段汇总]
                                               └──> [瓶颈摘要]

[完整性检测] ──enhances──> [阶段分类器、时间线、汇总的置信度]
[本地历史] ──requires──> [幂等去重与重启恢复]
[版本比较] ──requires──> [完整历史 + 稳定分类版本 + 完整性筛选]
[Subagent 泳道] ──requires──> [父子 session 关联 + 并行时间核算]
```

### Dependency Notes

- **隐私 allowlist 必须早于持久化：** 后处理删除不能保证敏感正文从未进入 WAL、备份或日志。
- **阶段分类依赖统一事件模型：** OTel 与 rollout 不能在 UI 层各自实现一套分类，否则会重复计时。
- **汇总依赖独占时间核算：** API、reasoning、output 和 tool 事件可能嵌套或重叠，直接相加会超过 100%。
- **历史依赖 parser/version 元数据：** 分类规则升级后要能解释旧结果由哪个规则版本生成。
- **实时发现不等于精确计时：** rollout 可先发现 session，OTel 精确 duration 后到；前端需要可修正的 provisional 状态。
- **比较功能依赖完整性筛选：** reconstructed/partial session 默认不能与 complete session 混合计算回归。

## MVP Definition

### Launch With (v1)

- [ ] 本地 OTLP/HTTP 日志 receiver 与 OTel 配置健康检查 — 获得官方 duration 和清晰的首次使用状态
- [ ] 只读 rollout 增量监听与 Desktop 来源过滤 — 近实时发现 session/turn，并避免混入 CLI、IDE、subagent
- [ ] 版本化标准事件模型、双源关联和幂等去重 — 后续所有 UI 的可靠基础
- [ ] 入库前 metadata allowlist — 确保 prompt、reasoning、命令、diff 和工具输出不会持久化
- [ ] 五阶段分类及 measured/derived/unknown 标记 — 实现核心价值且不伪造精度
- [ ] Active-turn 独占时间核算 — 阶段占比可解释且总和为 100%
- [ ] 单 session 实时时间线、跟随/暂停、缩放和详情 — 完成实时观察主路径
- [ ] 阶段汇总、最慢片段和错误概览 — 快速回答“时间花在哪里”
- [ ] 本地历史列表与 session 回看 — 满足事后分析
- [ ] partial/delayed/unknown/clock/source-offline 提示 — 防止用户对不完整数据做错误判断
- [ ] 删除单个/全部分析记录与保存字段检查 — 完成本地隐私闭环

### Add After Validation (v1.x)

- [ ] Session 对比与版本/模型分组 — 当用户开始重复分析性能回归时加入
- [ ] Subagent 父子泳道与并行关键路径 — 当多代理 session 成为主要使用场景时加入
- [ ] Token 用量叠加 — OTel/rollout token 数据稳定后加入，但不默认做成本推断
- [ ] 高级过滤与范围统计 — 大型 session 中需要聚焦特定工具/turn 时加入
- [ ] 脱敏 JSON/CSV/Chrome Trace 导出 — 用户需要提交 bug 或离线分析时加入
- [ ] 保留期限与自动清理策略 — 历史数据规模实际增长后加入

### Future Consideration (v2+)

- [ ] Codex CLI 与 IDE 支持 — 首版验证 Desktop 后扩展来源规则
- [ ] Windows/Linux 支持 — 文件监听、路径和安装方式需单独验证
- [ ] 真正的 span/critical-path 模型 — 等 Codex trace exporter 的 span 目录和稳定性有充分官方文档后再启用
- [ ] 自定义阶段规则 — 只有内置五阶段无法满足真实用户时再开放
- [ ] 可选成本分析 — 需要可靠的价格版本、套餐语义和 token 明细

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| OTel receiver 与配置健康 | HIGH | MEDIUM | P1 |
| Rollout 实时发现 | HIGH | HIGH | P1 |
| Desktop 来源过滤/多 session 选择 | HIGH | MEDIUM | P1 |
| 标准事件模型与双源关联 | HIGH | HIGH | P1 |
| 隐私 allowlist | HIGH | MEDIUM | P1 |
| 五阶段分类与证据等级 | HIGH | HIGH | P1 |
| 独占时间核算 | HIGH | HIGH | P1 |
| 实时时间线 | HIGH | HIGH | P1 |
| 阶段汇总/最慢步骤 | HIGH | MEDIUM | P1 |
| 完整性与兼容性警告 | HIGH | HIGH | P1 |
| 本地历史与删除 | HIGH | MEDIUM | P1 |
| Session 比较 | MEDIUM | HIGH | P2 |
| Subagent 泳道 | MEDIUM | HIGH | P2 |
| Token 用量 | MEDIUM | LOW | P2 |
| 高级过滤/范围分析 | MEDIUM | MEDIUM | P2 |
| 脱敏导出 | MEDIUM | MEDIUM | P2 |
| 自定义分类规则 | LOW | HIGH | P3 |
| 成本账单 | LOW | HIGH | P3 |
| 云同步/协作 | LOW | HIGH | P3 / OUT |

**Priority key:**

- P1: Must have for launch
- P2: Should have after core validation
- P3: Future consideration

## Competitor Feature Analysis

| Feature | Jaeger | Grafana Tempo/Explore | Perfetto | Langfuse/Phoenix | Our Approach |
|---------|--------|-----------------------|----------|------------------|--------------|
| 核心对象 | Trace/span | Trace/span + RED/service graph | Timeline slice/track | Trace/session/LLM observation | Codex thread/session → turn → phase/event |
| 实时采集 | OTLP pipeline，偏后端查询 | OTLP/Tempo pipeline | 主要加载 trace 文件 | SDK/OTel 异步上报 | 本地 OTel + rollout 增量监听，显示批次延迟 |
| 时间线 | 嵌套 span timeline | span timeline | 高密度可缩放 tracks | 嵌套 observations/session replay | 五阶段独占时间线 + 原始事件详情 |
| 搜索/过滤 | service、operation、tag、duration | TraceQL、span 属性、duration、error | track filter、SQL | session、trace、属性 | 首版固定 Desktop/session/turn/tool/phase 过滤 |
| 汇总 | trace duration、关键路径 | RED、p90/p95、关键路径 | SQL/trace summary | latency、token、cost | 阶段独占耗时、占比、最慢 API/工具/等待 |
| 关键路径 | 支持 | 支持 CRISP | 可由 SQL/track 分析 | 非核心 | v1 先做互斥时间预算；父子代理关键路径延后 |
| 不完整数据 | 采样/断 span 是已知问题 | API 可返回 partial result | 依赖 trace 完整性 | 依赖 SDK flush/属性传播 | partial/delayed/reconstructed/schema/clock 明确分级 |
| 隐私 | 通用属性处理器 | 通用 Collector 处理 | 本地文件 | 常见用法会记录 prompt/response | 数据库 schema 级 metadata-only，正文入库前丢弃 |
| 部署成本 | Collector + query + storage | Tempo + Grafana，service graph 还需 metrics backend | 轻量 UI/文件 | 服务或自托管平台 | 单机 Rust 服务 + React 面板，无外部账户 |
| Codex 语义 | 无 | 无 | 无 | 通用 agent/LLM | Desktop 来源、turn、reasoning/tool/message、版本兼容专用 |

## Roadmap Implications

建议按依赖顺序规划：

1. **采集与隐私基线** — OTel receiver、rollout watcher、Desktop 识别、allowlist、source health。
2. **标准化与时间正确性** — 双源关联、turn 边界、幂等恢复、完整性检测、exclusive accounting。
3. **阶段分类核心** — 五类规则、unknown、证据等级和分类版本。
4. **实时分析体验** — 时间线、详情、汇总、最慢步骤和实时状态。
5. **历史与生命周期** — 本地历史、回看、删除、兼容性状态和保留策略。

阶段分类不能先于采集样本验证；历史/比较不能先于幂等和 parser 版本化；任何持久化都不能先于 privacy allowlist。

## Open Questions / Phase Research Flags

- Codex Desktop 是否在所有安装渠道和企业策略下都读取同一 `[otel]` 配置，需要用目标 Desktop build 做端到端验证。
- OTel 日志的实际 batch 周期、崩溃时丢失窗口与 Desktop 退出 flush 行为需要测量，官方只承诺异步批处理与 shutdown flush。
- `codex.tool_result` duration 是否包含审批等待、队列时间或仅执行时间，需要用带审批的可控 session 校准。
- 当前配置提供 trace exporter，但官方高级文档未给出稳定的 Codex span 目录；MVP 不应依赖该信号。
- Rollout 是可检查的官方持久化格式，但事件 schema 随 Codex 版本演化；实现阶段需要建立 fixture corpus 和 unknown-event 降级规则。
- 当前本机结构验证显示 Desktop session 可标记为 `originator = Codex Desktop` 且 `source = vscode`；其他 Desktop 版本的 originator 值需要采样确认。

## Sources

### Primary / Official

- [OpenAI Codex — Advanced Configuration: observability and telemetry](https://developers.openai.com/codex/config-advanced) — OTel opt-in、异步 batch、事件/metrics 目录、prompt redaction；MEDIUM（websearch verified）
- [OpenAI Codex — Configuration Reference](https://developers.openai.com/codex/config-reference) — log/metrics/trace exporter 配置；MEDIUM（websearch verified）
- [OpenAI Codex — app-server protocol](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md) — thread/turn/item 生命周期、reasoning、command duration 和实时通知；MEDIUM（websearch verified）
- [OpenAI Codex — rollout recorder source](https://github.com/openai/codex/blob/main/codex-rs/rollout/src/recorder.rs) — JSONL 持久化、session metadata 与后台写入；MEDIUM（websearch verified）
- [OpenTelemetry — Traces](https://opentelemetry.io/docs/concepts/signals/traces/) — span 时间、属性、事件、状态与父子关系；MEDIUM（websearch verified）
- [OpenTelemetry — Tracing API](https://opentelemetry.io/docs/specs/otel/trace/api/) — timestamp/duration 精度与 start/end 语义；MEDIUM（websearch verified）
- [OpenTelemetry — Logs Data Model](https://opentelemetry.io/docs/specs/otel/logs/data-model/) — source timestamp 与 observed timestamp；MEDIUM（websearch verified）
- [OpenTelemetry — Handling sensitive data](https://opentelemetry.io/docs/security/handling-sensitive-data/) — 数据最小化、删除、过滤和 redaction；MEDIUM（websearch verified）
- [OpenTelemetry — Mapping dropped counts](https://opentelemetry.io/docs/specs/otel/common/mapping-to-non-otlp/) — dropped attributes/events/links 可观测性；MEDIUM（websearch verified）
- [Jaeger 2.19 — UI configuration](https://www.jaegertracing.io/docs/2.19/deployment/frontend-ui/) — trace search、critical path、详情与 UI 配置；MEDIUM（websearch verified）
- [Jaeger 2.19 — Configuration](https://www.jaegertracing.io/docs/2.19/deployment/configuration/) — clock skew adjustment；MEDIUM（websearch verified）
- [Jaeger 2.19 — Architecture](https://www.jaegertracing.io/docs/2.19/architecture/) — OTLP pipeline、broken trace 风险和部署复杂度；MEDIUM（websearch verified）
- [Grafana — Traces in Explore](https://grafana.com/docs/grafana/latest/visualizations/explore/trace-integration/) — span timeline、详情、filter、critical path；MEDIUM（websearch verified）
- [Grafana — Tempo Service Graph](https://grafana.com/docs/grafana/latest/datasources/tempo/service-graph/) — RED 指标及额外基础设施依赖；MEDIUM（websearch verified）
- [Perfetto UI](https://perfetto.dev/docs/visualization/perfetto-ui) — timeline navigation、range selection、filter/pin；MEDIUM（websearch verified）
- [Perfetto — Debug Tracks](https://perfetto.dev/docs/analysis/debug-tracks) — SQL 派生 slice/counter tracks；MEDIUM（websearch verified）
- [Langfuse — Sessions](https://langfuse.com/docs/observability/features/sessions) — 多 trace session 聚合与回放；MEDIUM（websearch verified）
- [Phoenix — Sessions](https://arize.com/docs/phoenix/tracing/llm-traces/sessions) — session 级 latency/token 分析；MEDIUM（websearch verified）

### Direct Local Validation

- 2026-07-14 对当前 Codex Desktop / runtime `0.144.2` 的 rollout 仅检查结构字段（未读取或记录正文）：确认每行带 timestamp，存在 `session_meta`、`task_started`、`task_complete`、`reasoning`、`agent_message`、tool call/output 等结构；近期样本中 Desktop 使用 `originator = Codex Desktop`，而 `source = vscode`。该发现对当前本机为 HIGH，对其他版本仅为 MEDIUM。

---
*Feature research for: Codex Session Profiler*
*Researched: 2026-07-14*
