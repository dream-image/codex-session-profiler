# Roadmap: Codex Session Profiler

## Overview

本路线图以 5 个垂直 MVP 阶段逐步交付：先完成可运行、可删除、严格脱敏的 session 目录，再增量加入实时 rollout、OTLP 精确证据、可信五阶段分析和完整交互时间线。首阶段即固定长期架构边界；后续只新增来源适配器、投影规则和界面能力，不绕过既有隐私与一致性管线。

## Architectural Throughline

- 首阶段工程只能通过 `cargo new --bin backend` 与经 current-release audit 后获批的精确 `create-vite` 版本初始化，禁止手建脚手架或直接执行未固定的 `@latest`。
- 所有来源遵循 `SourceAdapter → PrivacyProjector → NormalizedEvent → SingleWriterStore → Projection → Versioned API → React` 单向边界。
- metadata allowlist 必须位于任何队列、日志和持久化之前；原始 payload 在投影后立即丢弃。
- `NormalizedEvent` 是版本化事实，片段与汇总是可重放投影；SQLite 单写者在同一事务提交事件、游标、投影和 revision。
- REST 提供已提交快照，SSE 只通知 revision；React 不解析 Codex 原始事件，也不复制分类和核算规则。
- 后续阶段通过新增 adapter、correlator 或 projection 扩展，不能改写 Phase 1 已建立的隐私、身份、时间和 API 契约。

## Phases

**Phase Numbering:**

- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

- [x] **Phase 1: 安全 Session 目录** - 交付首个可运行切片，并固定长期隐私、事件、存储、投影和 API 边界 (completed 2026-07-14)
- [x] **Phase 2: 实时 Rollout 与来源健康** - 在同一管线上交付稳定的实时采集、session 状态与恢复能力 (completed 2026-07-15)
- [x] **Phase 3: OTLP 精确增强** - 以可选适配器加入精确耗时，并安全融合双源证据 (completed 2026-07-15)
- [x] **Phase 4: 可信五阶段分析** - 交付可解释、互斥且可重放的阶段核算与瓶颈汇总 (completed 2026-07-15)
- [x] **Phase 5: 交互时间线与历史回看** - 完成实时与历史 session 的完整分析主路径 (completed 2026-07-15)

## Phase Details

### Phase 1: 安全 Session 目录

**Goal**: 用户可以运行一个只在本机开放的 Web 应用，安全发现 Codex Desktop session、查看脱敏目录并管理本地记录；同时建立后续阶段无需推翻的核心边界
**Mode:** mvp
**Depends on**: Nothing (first phase)
**Requirements**: [SRC-01, HIST-03, PRIV-01, PRIV-02]
**Initialization**: 必须执行 `cargo new --bin backend`；前端先确认 registry current 与 research audit 一致，再执行获批的精确 `npm create vite@9.1.1 frontend -- --template react-ts`，禁止手工创建对应脚手架文件
**Architecture boundary**: 在首个可运行切片中落定 metadata allowlist、版本化 `NormalizedEvent`、`SourceAdapter` 端口、SQLite single-writer store、可重放 projection、versioned REST API 与 React consumer 边界
**Success Criteria** (what must be TRUE):

  1. 用户可以启动由 Cargo 和 Vite 官方脚手架生成的应用，并且面板与后端只能从本机回环地址访问。
  2. 用户打开面板后可以自动看到本机 Codex Desktop 的活动与历史 session 脱敏目录。
  3. session 目录产生期间，提示词、reasoning、代码、diff、命令参数和工具输出正文不会出现在队列、日志、SQLite 或浏览器响应中。
  4. 用户可以删除一个 session 的分析记录或清空全部记录，并立即看到目录更新。

**Plans**: 13/13 plans executed
Plans:
**Wave 1**

- [x] 01-01-PLAN.md — Cargo scaffold、target ignore 与锁定 Rust graph
- [x] 01-02-PLAN.md — exact create-vite audit、scaffold 与实际 lockfile gate

**Wave 2** *(blocked on Wave 1 completion)*

- [x] 01-03-PLAN.md — walking-skeleton RED contracts

**Wave 3** *(blocked on Wave 2 completion)*

- [x] 01-04-PLAN.md — typed identity、显式标题 privacy 与 source boundary

**Wave 4** *(blocked on Wave 3 completion)*

- [x] 01-05-PLAN.md — single-writer、projection 与 atomic query contract

**Wave 5** *(blocked on Wave 4 completion)*

- [x] 01-06-PLAN.md — source→SQLite→atomic API walking skeleton

**Wave 6** *(blocked on Wave 5 completion; plans run in parallel)*

- [x] 01-07-PLAN.md — React→API→SQLite→source 本地 walking skeleton
- [x] 01-08-PLAN.md — 完整 discovery、scan generations 与 CatalogScanHandle

**Wave 7** *(blocked on Wave 6 completion)*

- [x] 01-09-PLAN.md — terminal commit interleaving 与单 revision catalog snapshot

**Wave 8** *(blocked on Wave 7 completion; plans run in parallel)*

- [x] 01-10-PLAN.md — 扫描进度、增量目录与四类空状态 UI
- [x] 01-11-PLAN.md — loopback/privacy hardening、动态端口与分离资源启动

**Wave 9** *(blocked on Wave 8 completion)*

- [x] 01-12-PLAN.md — stale-ingest-safe management 与 restore→next-generation wiring

**Wave 10** *(blocked on Wave 9 completion)*

- [x] 01-13-PLAN.md — 删除、清空、显式重新导入 UI 与 management smoke

**UI hint**: yes

### Phase 2: 实时 Rollout 与来源健康

**Goal**: 用户可以可靠选择并近实时观察多个 Codex Desktop session，同时明确知道来源是否健康、数据是否完整
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: [SRC-02, SRC-04, ANLY-06, LIVE-01, HIST-02]
**Architecture boundary**: Rollout watcher/tailer 作为新增 adapter 接入既有隐私与标准化管线；完整行、事务 cursor、周期 reconciliation 和 commit 后 revision 通知共同保证恢复一致性
**Success Criteria** (what must be TRUE):

  1. 用户可以在多个 session 中选择目标，并看到 collecting、active、idle、completed、partial 或 offline 状态。
  2. 当前 session 产生完整 rollout 新事件后，面板无需刷新或重新导入即可近实时反映活动变化。
  3. 用户可以看到 rollout 来源的启用状态、采集延迟、断流和兼容性，并在缺失、重建、未知 schema、时钟异常或离线时看到明确警告。
  4. 应用重启后会从已提交游标继续采集，实时与历史事件各自只出现一次，已有 session 仍可选择。

**Plans:** 10/10 plans executed

Plans:
**Wave 1**

- [x] 02-01-PLAN.md — 活跃 rollout 完整行 tail、事务游标与近实时提交
- [x] 02-02-PLAN.md — rollout 生命周期事实、canonical source_revision 与事务游标合同

**Wave 2** *(blocked on Wave 1 completion)*

- [x] 02-03-PLAN.md — active JSONL tail 与 committed polling

**Wave 3** *(blocked on Wave 2 completion)*

- [x] 02-04-PLAN.md — notify 唤醒与权威 reconcile

**Wave 4** *(blocked on Wave 3 completion)*

- [x] 02-05-PLAN.md — 归档 replay 与 active/archive 跨文件去重

**Wave 5** *(blocked on Wave 4 completion)*

- [x] 02-06-PLAN.md — 恢复、兼容告警与隐私 fixture matrix

**Wave 6** *(blocked on Wave 5 completion)*

- [x] 02-07-PLAN.md — 来源健康、延迟、告警与 partial/offline API

**Wave 7** *(blocked on Wave 6 completion)*

- [x] 02-08-PLAN.md — 前端健康 DTO、polling 与 recordId 选择

**Wave 8** *(blocked on Wave 7 completion)*

- [x] 02-09-PLAN.md — 多 session 稳定选择与健康 UI

**Wave 9** *(blocked on Wave 8 completion)*

- [x] 02-10-PLAN.md — 前端 polling smoke

**UI hint**: yes

### Phase 3: OTLP 精确增强

**Goal**: 用户可以选择用本地 OTLP 精确增强 API 与工具耗时，同时确信不明确的遥测不会污染其他 session
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: [SRC-03, SRC-05]
**Architecture boundary**: OTLP 只作为第二个 `SourceAdapter` 输出同一 `NormalizedEvent`；exact-first correlator 只在身份明确时融合，迟到证据通过幂等 upsert 触发受影响投影重放
**Success Criteria** (what must be TRUE):

  1. 用户显式启用 loopback OTLP 接收后，可以看到 API 请求和工具调用的精确 duration；未启用时 rollout 基线仍可使用。
  2. 用户可以辨认 OTLP 是否生效及其批次延迟，配置冲突或不兼容时会安全降级而不是覆盖现有数据。
  3. rollout 与 OTLP 只有在 session、turn 或 call 身份明确匹配时才合并；无法确定的事件保持 unmatched，不会改变任何其他 session 的结果。

**Plans**: 4/4 plans executed
**UI hint**: yes

Plans:

- [x] 03-01-PLAN.md — OTLP loopback receiver、配置与边界
- [x] 03-02-PLAN.md — OTLP 脱敏解码、精确 evidence 与存储
- [x] 03-03-PLAN.md — exact-first identity correlation 与健康 API
- [x] 03-04-PLAN.md — OTLP 启用 UI、证据状态与浏览器 smoke

### Phase 4: 可信五阶段分析

**Goal**: 用户可以准确解释活动 turn 的墙钟时间花在何处，并区分事实、推导与未知区间
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: [ANLY-01, ANLY-02, ANLY-03, ANLY-04, ANLY-05, LIVE-05]
**Architecture boundary**: 分类、证据等级、inclusive interval、exclusive segment 与 summary 全部由版本化 projection engine 生成；UI 只读取投影，规则更新或迟到事件通过 affected-turn replay 重算
**Success Criteria** (what must be TRUE):

  1. 用户可以看到思考、API 请求、工具调用、等待和输出五类阶段，并分辨每段是实测、推导、估算还是未知。
  2. 重叠证据会投影成互斥墙钟片段，阶段合计不会因并发或嵌套事件重复计时。
  3. session 汇总只累计各个活动 turn，不会把两次用户提问之间的空闲算入执行耗时。
  4. 用户可以查看 session 与 turn 的阶段耗时和占比，并定位最慢阶段、API 请求、工具调用及未知区间。

**Plans**: 4/4 plans executed
**UI hint**: yes

Plans:

- [x] 04-01-PLAN.md — 五阶段 projection 与互斥区间引擎
- [x] 04-02-PLAN.md — session analysis API 与跨 session 隔离
- [x] 04-03-PLAN.md — 选中 Session 分析面板
- [x] 04-04-PLAN.md — Phase 4 全量验证与追踪闭环

### Phase 5: 交互时间线与历史回看

**Goal**: 用户可以在同一套可信语义下完整观察实时 turn，并重新打开任意历史 session 进行细节分析
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: [LIVE-02, LIVE-03, LIVE-04, HIST-01]
**Architecture boundary**: React 通过范围查询获取已提交 timeline snapshot，并用 revision SSE 失效刷新；缩放、跟随和选择仅属于视口状态，不在前端重算业务投影
**Success Criteria** (what must be TRUE):

  1. 用户可以通过实时更新时间线观察当前 turn 的阶段片段，而无需整页刷新。
  2. 用户可以缩放时间线、暂停或恢复自动跟随，并选择一个时间范围查看。
  3. 用户选择片段后可以查看类型、起止时间、耗时、状态、证据等级和数据来源。
  4. 用户可以从历史列表重新打开 session，并看到与其完成时一致的完整时间线和阶段汇总。

**Plans**: 3/3 plans executed
**UI hint**: yes

Plans:

- [x] 05-01-PLAN.md — 历史分析 API 与时间线字段
- [x] 05-02-PLAN.md — 交互时间线、跟随、暂停与缩放
- [x] 05-03-PLAN.md — 全量验证与 v1 需求审计

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 2 → 3 → 4 → 5 → 6 → 7

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. 安全 Session 目录 | 13/13 | Complete    | 2026-07-14 |
| 2. 实时 Rollout 与来源健康 | 10/10 | Complete   | 2026-07-15 |
| 3. OTLP 精确增强 | 4/4 | Complete | 2026-07-15 |
| 4. 可信五阶段分析 | 4/4 | Complete | 2026-07-15 |
| 5. 交互时间线与历史回看 | 3/3 | Complete | 2026-07-15 |
| 6. OTLP 精确增强闭环 | 3/3 | Complete    | 2026-07-15 |
| 7. 修复 OTLP 当前协议兼容、精确区间与健康状态 | 2/2 | Complete    | 2026-07-15 |

### Phase 6: 完成 OTLP 精确增强闭环：配置、认证与真实数据接入

**Goal:** 用户可以把 Codex Desktop 的真实 OTLP exporter 接入本机 profiler，并在明确匹配的 Session 中看到 API 请求和工具调用的精确耗时
**Requirements**: [SRC-03, SRC-05, PRIV-02, LIVE-01]
**Depends on:** Phase 5
**Plans:** 3/3 plans complete

Plans:

- [x] 06-01-PLAN.md — loopback OTLP 配置交接与认证边界
- [x] 06-02-PLAN.md — 真实 Codex 事件投影、匹配与精确阶段
- [x] 06-03-PLAN.md — 前端可见闭环与真实接入验收

**Success Criteria** (what must be TRUE):

  1. 面板显示实际 `/v1/logs` 端点和 user-level Codex OTLP 配置片段；启用后本机 exporter 可提交数据，不依赖浏览器 mutation token。
  2. `codex.api_request` 和 `codex.tool_result` 的真实 duration 在明确匹配的 Session 中显示为 `exact / otlp` 阶段。
  3. 关闭、错误 Host、超大、未知或不明确身份的 OTLP 不会污染业务分析；rollout-only 模式继续可用。
  4. 用户选中 Session 后能在卡片下方看到分析面板，OTLP 到达后无需整页刷新即可看到更新。

**UI hint**: yes

### Phase 7: 修复 OTLP 当前协议兼容、精确区间与健康状态

**Goal:** 当前 Codex Desktop 的 OTLP 数据可以被正确接收、关联和投影，用户能区分“收到批次”与“收到可用于精确分析的兼容证据”
**Requirements**: [SRC-03, SRC-04, SRC-05, ANLY-02, ANLY-03, ANLY-06, LIVE-04, PRIV-01, PRIV-02]
**Depends on:** Phase 6
**Plans:** 2/2 plans complete

Plans:
**Wave 1**

- [x] 07-01-PLAN.md — 当前事件协议、无损存储迁移与完成点 exact 区间

**Wave 2** *(blocked on Wave 1 completion)*

- [x] 07-02-PLAN.md — 传输/兼容性健康、DTO/UI 与真实 exporter 验收

**Success Criteria** (what must be TRUE):

  1. 当前 Codex 0.144.2 的 `codex.websocket_request` 与 `codex.tool_result` 在身份明确时分别形成 API、工具 exact 证据，旧事件仍保持兼容。
  2. 所有 duration 事件以 `occurred_at_ms` 为完成点，exact 区间严格投影为 `[occurred_at_ms - duration_ms, occurred_at_ms]`，且墙钟汇总继续互斥。
  3. `success` 的布尔或严格 `"true"`/`"false"` 字符串都被安全归一化；未知字段和正文仍在入站边界丢弃。
  4. 合法但无兼容证据的批次只更新传输活跃度，不会误报 OTLP 精确增强已生效；匹配、未匹配和歧义事件继续隔离。
