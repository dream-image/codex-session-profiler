# Project Research Summary

**Project:** Codex Session Profiler
**Domain:** macOS 本地 Codex Desktop session 实时性能分析与 tracing 面板
**Researched:** 2026-07-14
**Confidence:** MEDIUM

## Executive Summary

Codex Session Profiler 应构建成单机 Rust 采集与分析服务配合 React Web 面板。首版不能依赖附着 Codex Desktop 的私有 app-server，也不能把 rollout 当成稳定公开 API；最稳妥的路线是只读 CODEX_HOME 下的 session rollout 数据，提供零配置 session/turn 发现和历史回放，并以用户显式启用的 Codex OTel logs 提供 API、SSE 与工具调用的精确 duration。两类输入必须先经过 metadata allowlist，再进入统一、版本化、可重放的事件模型。

产品核心不是制造一张看似精确的图，而是明确区分 measured、derived、estimated 与 unknown。一个 Codex thread 是 session，每次 turn 是活跃执行窗口；session 总耗时只累加各 turn 的活跃时长，不计用户两次提问之间的空闲。后端保留允许重叠的原始证据区间，再用确定性 sweep-line 投影为互斥阶段片段，保证思考、API 请求、工具调用、等待和输出的墙钟汇总不重复计时。

主要风险是 Codex 数据格式快速演进、OTel 异步批量迟到、文件通知漏报或轮转、跨 session 错误关联，以及敏感正文在过滤前进入数据库或日志。路线图必须先固定隐私、身份、时间和精度契约，再完成幂等存储与 rollout 基线，随后加入 OTLP 和阶段分类，最后交付实时 UI 并做兼容、安全及性能加固。任何阶段都不得保存 prompt、reasoning、命令、diff、参数或工具输出正文。

## Key Findings

### Recommended Stack

详细结论见 [STACK.md](./STACK.md)。推荐以 Tokio 驱动的 Rust 单进程承载采集、SQLite、HTTP 和实时通知，由同一后端服务 Vite 构建产物，保持 loopback 同源。前端产品运行时不需要 SSR、路由框架、图表库或额外状态管理；React、CSS/SVG、REST 和 SSE 足以支撑首版时间线。

**Core technologies:**

- Rust 1.96+（本机 1.96.0）— 本地采集、分类与 API；满足 SQLx 0.9 的 Rust 1.94+ MSRV。
- Tokio 1.52.3 + Axum 0.8.9 — 异步采集、loopback REST、SSE 与静态资源服务。
- SQLite bundled + SQLx 0.9.0 — session、事件、游标、投影和 revision 的本地持久化。
- `notify` 8.2.0 + 周期 reconciliation — FSEvents 只负责唤醒，文件与已提交游标才是事实源。
- `serde` / `serde_json` — 宽松解析所需字段，忽略新增字段并显式处理未知事件。
- `opentelemetry-proto` 0.32.0 + `prost` 0.14.4 — 仅接收本地 OTLP/HTTP logs，不引入完整 Collector。
- React 19.2.7 + TypeScript 6.0.3 + Vite 8.1.4 + Oxlint 1.74.0 — `create-vite@9.1.1` exact 模板 ranges 的 2026-07-14 approved lock resolution，用于本地 SPA、类型化 API 与时间线交互。
- Node.js 24 LTS — Vite 8 构建运行时；Vite 最低要求 Node 20.19+ 或 22.12+。

工程创建必须遵守用户要求：后端使用 `cargo new --bin backend`；前端先核验 registry current，再使用获批的精确 `npm create vite@9.1.1 frontend -- --template react-ts`，不能手写脚手架骨架或直接执行未固定的 `@latest`。

### Expected Features

详细结论见 [FEATURES.md](./FEATURES.md)。MVP 应优先回答三个问题：数据是否可信、时间花在哪里、哪个步骤最慢。实时体验必须明确为“近实时”，同时展示 OTel 批次延迟和 rollout 来源健康。

**Must have (table stakes):**

- Codex Desktop session 的实时发现、多活动 session 选择和 turn 生命周期。
- rollout 基线、OTLP 可选增强、来源安装/配置/延迟/断流健康状态。
- 五类自动阶段及 measured、derived、estimated、unknown 证据等级。
- active-turn 独占时间核算，阶段占比不重复且总和可解释。
- 可缩放实时 timeline、跟随/暂停、片段详情和阶段耗时汇总。
- 最慢 API、最慢工具、最长等待/unknown 与失败步骤定位。
- partial、delayed、reconstructed、schema unknown、clock anomaly、source offline 提示。
- 本地历史列表、session 回看、重启恢复、幂等去重、单项删除和全部清空。
- 入库前 metadata allowlist、loopback-only、保存字段清单与兼容性状态。

**Should have (competitive, after core validation):**

- 双源证据融合与迟到事件修正，而不是来源互相覆盖。
- Session 瓶颈摘要和数据质量诊断。
- Session 对比、按模型/Codex 版本分组的回归观察。
- Subagent 父子泳道及 wall time/work sum 区分。
- 高级过滤、范围统计、token 叠加和脱敏导出。

**Defer (v2+):**

- Codex CLI、IDE、Windows 和 Linux 支持。
- 自定义阶段规则及通用 tracing/critical-path 平台。
- 成本账单、云同步、账户、团队协作。
- Codex++ 注入、Desktop 私有协议接管、原始 chain-of-thought 展示。

### Architecture Approach

详细结论见 [ARCHITECTURE.md](./ARCHITECTURE.md)。采用 ports-and-adapters：rollout 与 OTLP adapter 只负责来源协议，原始 DTO 在 privacy projector 后即销毁；脱敏 normalized event 是事实，interval、segment 和 summary 是按规则版本可重放的投影。一个 Tokio writer actor 串行提交事件、cursor、投影与单调 revision，commit 后才通过 bounded broadcaster 发送 SSE invalidation；React 始终通过 REST 获取一致快照，不自行解析 Codex 事件。

**Major components:**

1. Source discovery — 解析 `CODEX_HOME`，发现 active、archived 和压缩 rollout。
2. Rollout watcher/tailer — 按完整行和 committed byte cursor 增量读取，周期补扫并处理归档、truncate、replace、`.zst`。
3. OTLP receiver — 在 loopback 接收 `/v1/logs`，限制 body/content-type/token，不保存原始 batch。
4. Privacy projector + normalizer — 立即执行字段 allowlist，输出版本化 `NormalizedEvent`。
5. Session correlator — 按 conversation/thread/turn/call 精确关联，无法确定的数据保持 provisional/unmatched。
6. Phase projection engine — 生成 raw intervals、exclusive segments、precision、quality 和分类规则版本。
7. Single-writer store — 在同一 SQLite 事务中提交事件、游标、投影和 revision，支持幂等重放。
8. REST + SSE delivery — 分页/范围查询一致快照，以 revision 通知前端刷新。
9. React dashboard — 展示来源健康、历史、阶段汇总和实时 timeline，只管理视口交互状态。

**Key patterns:**

- 只读 rollout 基线 + 本地 OTLP 精确增强；两者能力驱动降级。
- 隐私 allowlist 位于任何 queue、日志和持久化之前。
- normalized event log + deterministic projection，允许迟到事件和规则升级重算。
- single writer + commit notification，避免游标与事件、UI 与数据库状态分裂。
- raw inclusive evidence 与 exclusive wall-clock segment 分层保存。
- REST snapshot + revision-only SSE；慢客户端走 resync，不能反压采集。

### Critical Pitfalls

详细结论见 [PITFALLS.md](./PITFALLS.md)。

1. **把内部数据当稳定 API** — 来源必须是版本化 adapter；保存 Codex/parser 版本和 capability，未知关键事件降级而非崩溃。
2. **混淆时间语义或重复相加** — 分开 occurred/observed/ingested time 与 duration semantics；汇总使用 exclusive wall-clock projection，并以 active turn 为上界。
3. **文件采集漏读、重读或轮转失效** — FSEvents 仅唤醒；只在完整换行后推进事务性 cursor，定期 reconcile active/archive/compressed 文件。
4. **重复、乱序和迟到事件污染结果** — 使用来源稳定幂等键，允许 event-time 重排和 affected-turn replay，commit 后发布 revision。
5. **把推断包装成精确事实** — 每段强制携带 precision/evidence/rule version；无证据保留 unknown，不把空档默认命名为思考。
6. **隐私过滤太晚** — typed allowlist 在 ingress 内完成；原始 payload 不得进入 channel、数据库、WAL、日志、错误文本或浏览器响应。
7. **自动覆盖 OTel 配置并承诺真正实时** — 默认只检测；显式启用、原子备份、已有 exporter 冲突时停止，UI 单独展示 batch lag。
8. **跨 thread/session 猜测关联** — 只按精确 conversation/thread id 融合；时间窗只能在同一 conversation/turn 内作为受限辅助。
9. **断流 turn 永久增长** — turn lifecycle 与 source health 分离；来源离线或超时后冻结在最后可信证据并标 partial/offline。
10. **观察器自身拖慢 Codex** — 有界队列、小批事务、历史 backfill 限流、range/LOD API 和 revision-only SSE。

## Implications for Roadmap

Based on research, suggested phase structure:

### Phase 1: 脚手架与隐私事件契约

**Rationale:** 用户明确要求 Cargo 与 Vite 脚手架；任何采集和持久化之前必须先确定可保存字段、身份、时间与精度语义。
**Delivers:** Cargo/Vite 工程、composition root、应用数据目录、typed allowlist、NormalizedEvent、precision、quality、interval 与 projection version 契约。
**Addresses:** 本地运行基线、内容零持久化、版本化标准事件模型。
**Avoids:** 手写脚手架、raw payload 泄漏、严格绑定上游完整 enum、把相邻时间差叫思考。

### Phase 2: 幂等 SQLite 与可重放写入管线

**Rationale:** rollout cursor、事件和投影只有在统一事务及稳定幂等键下才能安全支持崩溃恢复、live/backfill 并发和迟到重算。
**Delivers:** migrations、single writer、bounded ingest queue、event identity、source cursor、revision、affected-turn replay 和只读 query 基础。
**Uses:** Tokio、SQLx、SQLite WAL。
**Addresses:** 重启恢复、幂等去重、本地历史基础。
**Avoids:** cursor 领先于事件、每事件事务、无界 channel、commit 前通知。

### Phase 3: Rollout 基线采集与历史恢复

**Rationale:** 先交付无需用户配置即可发现 Desktop session/turn 的基线，再用真实样本验证 source policy 与内部格式兼容策略。
**Delivers:** `CODEX_HOME` discovery、Desktop 来源识别、完整行 tail、FSEvents + reconciliation、active/archive/`.zst` 生命周期、限流 backfill 和 reconstructed quality。
**Addresses:** 实时 session 发现、turn 生命周期、本地历史、来源兼容状态。
**Avoids:** 只依赖文件通知、partial tail 误报、路径变化重复导入、CLI/IDE/subagent 串入主 session。

### Phase 4: OTLP 精确增强与双源关联

**Rationale:** API/工具 measured duration 和更细阶段证据依赖 OTel，但它是 opt-in、批量异步且可能与既有 exporter 冲突，必须建立在 rollout 基线之后。
**Delivers:** loopback `/v1/logs` protobuf/JSON receiver、token/body 限制、配置健康引导、arrival lag、exact-first correlation、迟到 upsert 与 source health。
**Addresses:** API/工具精确耗时、双源融合、near-real-time 健康状态。
**Avoids:** 自动覆盖全局配置、保存敏感 OTel attributes、用 arrival time 作业务时间、跨 conversation 时间猜测。

### Phase 5: 五阶段投影与时间正确性

**Rationale:** 分类只能在真实 rollout/OTLP 能力和样本已明确后实现，否则规则会建立在不存在的事件边界上。
**Delivers:** raw interval mapping、五类规则、unknown、sweep-line exclusive segments、session/turn active duration、quality lifecycle、慢片段与错误摘要。
**Addresses:** 核心五阶段、阶段汇总、证据等级、独占占比和瓶颈识别。
**Avoids:** 隐藏 chain-of-thought 暗示、inclusive duration 重复相加、断流持续增长、rollout-only 假精确。

### Phase 6: 本地查询与实时交付层

**Rationale:** UI 应只消费稳定、脱敏、已提交的投影；先固定版本化 REST 与 revision SSE，避免前端承载业务分类。
**Delivers:** session/history/detail/timeline range/source health/privacy inventory/delete API，revision-only SSE、keep-alive、lag/resync、同源静态服务。
**Addresses:** 历史回看、删除、实时更新、数据完整性与保存字段检查。
**Avoids:** raw rollout 传给浏览器、全量 timeline 推送、慢客户端反压、开放 CORS/非 loopback 监听。

### Phase 7: React 实时分析面板

**Rationale:** 在后端语义和 API 稳定后实现视觉层，可确保 timeline 展示的是同一套 precision、quality 和独占核算结果。
**Delivers:** 来源健康、session 列表、turn 选择、阶段汇总、可缩放 timeline、跟随/暂停、片段详情、慢步骤与错误概览、active segment 本地 tick。
**Addresses:** 用户实时观察和事后回看的完整主路径。
**Avoids:** UI 重复分类、把采集 lag 画成等待、把 derived 显示为 measured、大 timeline 全量 React component 化。

### Phase 8: 兼容、安全与性能加固

**Rationale:** 发布前必须用目标 Desktop 构建、异常生命周期和大数据场景验证所有降级路径；这些风险横跨来源、存储和 UI。
**Delivers:** 多版本脱敏 fixtures、未知事件门禁、truncate/archive/compression/OTLP retry/乱序/睡眠/崩溃故障注入、权限/CSP/Host-Origin、WAL 删除验证、资源上限与 range/LOD 调优。
**Addresses:** 兼容性状态、partial/offline 行为、隐私闭环和低观测开销。
**Avoids:** Codex 更新后静默错误、敏感正文残留、异常 turn 假活跃、历史 backfill 或慢浏览器拖垮 live 采集。

### Phase Ordering Rationale

- 隐私 allowlist、身份和时间契约必须先于数据库，否则敏感或语义错误的数据会成为不可逆事实。
- 幂等 store/cursor 必须先于 rollout watcher；rollout 基线必须先于可选 OTel，保证零配置可用与降级路径真实存在。
- 双源 capability 必须先于阶段分类，分类投影必须先于 API/UI，避免两端各自猜测语义。
- 兼容和安全验证贯穿各阶段，但最终门禁必须覆盖真实 Desktop 版本、迟到/重复/断流和大数据组合场景。

### Research Flags

Phases likely needing deeper research during planning:

- **Phase 3:** 目标 Codex Desktop 构建的 rollout history mode、ordinal、归档/压缩生命周期和 source metadata 仍需采样。
- **Phase 4:** OTel logs 的实际 content type、batch 延迟、flush/重试行为、`tool_result` duration 边界及已有 exporter 共存需端到端校准。
- **Phase 5:** thinking/output/wait 的可用证据取决于当前 transport 与事件目录，应先用可控 session 建立分类 fixture 和误差规则。
- **Phase 8:** 需要查验目标 SQLite bundled 版本的 WAL 修复、Codex 版本矩阵和 macOS FSEvents 故障行为。

Phases with standard patterns (skip research-phase):

- **Phase 1:** Cargo/Vite 脚手架、typed domain contract 和 loopback composition 是成熟模式。
- **Phase 2:** SQLite single-writer、事务游标和 event projection 模式文档充分。
- **Phase 6:** Axum REST/SSE、bounded broadcast 和 commit-after-notify 是成熟模式。
- **Phase 7:** React snapshot + SSE invalidation、SVG/CSS timeline 与本地 view state 是标准前端实现。

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | MEDIUM | Rust/Axum/SQLx/React 组合由官方文档和当前版本核验支持；Codex 来源依赖与未来版本仍可能变化。 |
| Features | MEDIUM | 用户核心需求清晰，通用 tracing 产品模式一致；五阶段证据可用性和对比需求尚未由真实使用验证。 |
| Architecture | MEDIUM | 本地 event-log、single-writer、REST/SSE 模式成熟；rollout 与 OTel 的 Desktop 行为仍需端到端校准。 |
| Pitfalls | MEDIUM | 多数风险由官方源码、协议和本机样本交叉验证；跨版本、企业配置和异常退出覆盖仍有限。 |

**Overall confidence:** MEDIUM

### Gaps to Address

- **Desktop OTel 行为:** 验证目标 build 是否读取同一用户级配置、实际 batch 周期、退出 flush 和异常退出丢失窗口。
- **Duration 语义:** 校准 `codex.tool_result` 是否包含审批/排队，确认 `codex.api_request` attempt 与 SSE poll 的 UI 表达。
- **细阶段证据:** 确认当前 Desktop 使用 SSE 还是 Responses WebSocket，以及 reasoning/output 生命周期可持久化到何种程度。
- **跨 turn 关联:** 验证同一 thread 多 turn 时 OTel correlation 字段和 unmatched 事件的安全归属规则。
- **来源标识漂移:** 采样其他 Desktop 渠道/版本的 originator、source、thread_source 组合。
- **Rollout 生命周期:** 验证压缩时机、active/archive 路径迁移、history disabled/ephemeral 和旧格式缺字段行为。
- **配置共存:** 明确已有非本机 exporter 时的无损引导；MVP 不承诺多 exporter 自动编排。
- **精度上限:** rollout-only 历史的 thinking/output/wait 很可能只能 estimated/unknown，验收标准必须允许诚实降级。

## Sources

### Primary / Official (current-version confidence MEDIUM)

- [OpenAI Codex Advanced Configuration](https://developers.openai.com/codex/config-advanced) — OTel opt-in、异步 batch、事件和 duration。
- [OpenAI Codex Configuration Reference](https://developers.openai.com/codex/config-reference) — exporter 与 user-level telemetry 配置。
- [OpenAI Codex App Server README](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md) — transport、thread/turn/item lifecycle 与工具 duration。
- [OpenAI Codex rollout recorder](https://github.com/openai/codex/blob/main/codex-rs/rollout/src/recorder.rs) — JSONL 持久化、写入与恢复行为。
- [OpenAI Codex rollout policy](https://github.com/openai/codex/blob/main/codex-rs/rollout/src/policy.rs) — durable/transient event 边界。
- [OpenAI Codex session telemetry](https://github.com/openai/codex/blob/main/codex-rs/otel/src/events/session_telemetry.rs) — API/SSE/tool duration 与敏感 attributes。
- [OpenTelemetry Logs Data Model](https://opentelemetry.io/docs/specs/otel/logs/data-model/) — source/observed timestamp 语义。
- [OpenTelemetry Protocol](https://opentelemetry.io/docs/specs/otlp/) — batch、重试、重复交付和 transport。
- [Apple File System Events Programming Guide](https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html) — 事件合并、drop 与 rescan。
- [SQLite WAL documentation](https://sqlite.org/wal.html) — WAL 并发、checkpoint 与版本注意事项。
- [Axum SSE documentation](https://docs.rs/axum/latest/axum/response/sse/) 与 [Tokio broadcast documentation](https://docs.rs/tokio/latest/tokio/sync/broadcast/) — 实时交付和慢客户端处理。
- [React](https://react.dev/learn/build-a-react-app-from-scratch) 与 [Vite](https://vite.dev/guide/) 官方文档 — React/TypeScript 脚手架和构建要求。

### Direct Local Validation

- 2026-07-14 当前 Codex Desktop `26.707.71524` / 内置 `codex-cli 0.144.2` — rollout 外层毫秒 timestamp、`task_started`/`task_complete`、turn duration/TTFT、Desktop originator 与 legacy history 持久化边界；仅对该本机版本为 HIGH。
- 当前安装版本生成的 App Server JSON Schema — item start/completion 与工具 `durationMs` 存在，但运行中 Desktop 未暴露独立 observer transport；仅对该版本为 HIGH。

### Secondary / Comparative (MEDIUM)

- Jaeger、Grafana Tempo、Perfetto、Langfuse 与 Phoenix 官方文档 — timeline、partial data、critical path、session 与部署复杂度的产品模式。

## Verification

Self-check passed：四份研究输入与本摘要均已落盘，模板必需章节完整，研究产物提交为 b1f6b9c。

---
*Research completed: 2026-07-14*
*Ready for roadmap: yes*
