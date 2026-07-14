# Phase 1: 安全 Session 目录 - Research

**Researched:** 2026-07-14
**Domain:** macOS 本地 Codex session 目录、隐私投影、SQLite 单写存储、loopback Web 应用
**Confidence:** MEDIUM

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Session 列表信息
- **D-01:** 每条 session 显示标题、创建时间、最近活动时间和短 session ID；不显示完整 ID 或工作区目录。
- **D-02:** 活动 session 置顶，其余按最近活动时间倒序。
- **D-03:** session 标题是隐私 allowlist 中唯一获准保存的内容型字段；允许持久化和显示，但不得保存完整提示词或从标题反推出、返回完整提示词。
- **D-04:** 无可用标题时退化为日期时间加短 session ID，列表不能依赖标题存在。

### 首次扫描与空状态
- **D-05:** 启动后自动在后台扫描，面板立即显示扫描进度，不要求用户手动触发。
- **D-06:** 数据目录优先使用 `CODEX_HOME`，未设置时使用 `~/.codex`；界面显示实际解析后的扫描路径。
- **D-07:** 扫描结果增量进入列表，并持续显示已发现 session 数量，不等待全量扫描结束。
- **D-08:** 空状态必须区分目录不存在、暂无 session、无权限和格式不兼容，并给出对应处理方式。

### 删除与清空
- **D-09:** 删除单条记录前弹出确认框，明确显示 session 标题和短 ID；确认后永久删除 Profiler 的分析记录，绝不删除 Codex 原始 session 文件。
- **D-10:** 已删除 session 保持隐藏并记录忽略标记，只有用户主动重新导入时才再次出现。
- **D-11:** 清空全部前显示受影响记录数量，并要求用户输入“清空”后执行。
- **D-12:** 清空全部后为当时已知的所有源 session 保留忽略标记，后续扫描不得自动重新导入它们。

### 启动、分发与本地数据
- **D-13:** 用户通过单个命令启动应用；服务启动后自动打开默认浏览器。
- **D-14:** 发布版将 Rust 服务与前端静态资源目录分开分发，不把前端资源嵌入 Rust 可执行文件。
- **D-15:** 数据库、忽略标记和应用状态保存在 `~/Library/Application Support/Codex Session Profiler/`。
- **D-16:** 默认端口占用时自动选择下一个可用端口，并打开实际地址。

### the agent's Discretion
- 具体视觉样式、加载动画形式和状态文案细节。
- 默认起始端口、短 ID 长度及时间显示格式。
- 在不违反架构与隐私约束的前提下，标题字段的安全解析细节、数据库 schema 和内部事务实现。

### Deferred Ideas (OUT OF SCOPE)

None — discussion stayed within phase scope.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| SRC-01 | 用户打开面板后可以自动发现本机 Codex Desktop 的活动与历史 session | 明确 CODEX_HOME 解析、sessions/archived_sessions、plain/zstd、增量扫描状态和安全标题来源 |
| HIST-03 | 用户可以删除单个 session 的分析记录或清空全部分析记录 | 定义单事务删除、忽略标记、显式重新导入、清空确认和 WAL 清理 |
| PRIV-01 | 用户的提示词、reasoning、代码、diff、命令参数和工具输出正文不会进入队列、日志、数据库或浏览器响应 | 定义 RawSourceRecord 不跨 await/queue、SafeTitle 唯一内容型 newtype、持久化/API allowlist 和合成隐私 fixture |
| PRIV-02 | 后端和 OTLP 接收器仅监听本机回环地址，远程设备无法访问面板或提交遥测 | 定义 127.0.0.1 显式绑定、保留已绑定 listener、Host/Origin/CSRF 门禁；OTLP 仍留到 Phase 3 |
</phase_requirements>

## Summary

Phase 1 应以一个真正可运行的 walking skeleton 落定长期边界：官方 Cargo/Vite 脚手架先创建工程；Codex 文件只由 source adapter 只读扫描；原始行在同一任务内立即变成 allowlist 类型；只有 NormalizedEvent 能进入有界队列；单写者在 SQLite 事务中提交事实、目录投影、忽略标记和 revision；React 只消费 /api/v1 的脱敏 DTO。后续 rollout tail、OTLP 和阶段分析只新增 adapter/event/projection，不改变这条管线。

当前 OpenAI 源码确认 session_meta 首行不含标题；显式线程名写在 append-only session_index.jsonl，而 Codex 的默认 preview/title 可能来自首条 user_message。后者属于提示词正文，不是可证明的显式标题来源，Phase 1 必须完全拒绝。当前本机只做字段形状与聚合检查，未读取或输出正文；300 条线程中标题最长 4,857 字符，进一步证明 state_5.sqlite.title、preview、first_user_message 和 rollout user_message 都不能进入 Profiler 标题。[VERIFIED: OpenAI codex commit d7ba5ff + local metadata-only inspection]

**Primary recommendation:** 以 rollout 的非内容元数据为发现事实源；标题只接受 session_index 中可证明由显式命名操作写入的最新 thread_name。不得从 user_message、prompt、reasoning、preview 或 first_user_message 生成标题；没有显式标题时直接使用日期时间 + 短 ID。不要依赖 state_5.sqlite 作为集成契约。

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| CODEX_HOME 解析与 session 扫描 | API / Backend | OS filesystem | 浏览器不能接触原始 Codex 文件；后端只读并产出安全候选 |
| 标题 allowlist 与正文丢弃 | API / Backend | — | 必须在任何 queue、日志、数据库和响应之前完成 |
| NormalizedEvent 与目录投影 | API / Backend | Database / Storage | 业务事实和可重放视图由后端统一定义 |
| 单写事务、忽略标记、revision | Database / Storage | API / Backend | 删除、清空和扫描写入必须原子且顺序一致 |
| 版本化 REST 与扫描轮询 | API / Backend | Browser / Client | Phase 1 用短轮询读取已提交快照；Phase 2 可无损加入 revision SSE |
| 列表、进度、确认弹窗、空状态 | Browser / Client | API / Backend | 交互属于前端，但状态枚举和受影响数量由后端提供 |
| loopback、Host/Origin、CSRF | API / Backend | Browser / Client | 本地服务仍需阻止远程访问、跨站请求和 DNS rebinding |
| 静态资源分发 | CDN / Static | API / Backend | Vite dist 与 Rust 二进制分开发布，由 ServeDir 同源提供 |

## Project Constraints (from AGENTS.md)

- 后端必须是 Rust，前端必须是 React；首版只支持 macOS Codex Desktop，完全本地运行。
- backend 必须先执行 cargo new --bin backend；frontend 必须先核验 current release，再执行获批的精确 npm create vite@9.1.1 frontend -- --template react-ts，不得手建脚手架或直接执行未固定的 @latest。
- 首阶段必须建立可扩展事件、adapter、存储、投影和 API 边界；后续不得绕过 SourceAdapter → PrivacyProjector → NormalizedEvent → SingleWriterStore → Projection → Versioned API → React。
- rollout 是首版主来源；不直接依赖 state_5.sqlite，不复制 Codex 内部 Rust protocol crate。
- 原始 payload、prompt、reasoning、代码、diff、命令、参数和工具输出不得进入 channel、SQLite、WAL、日志、错误文本或浏览器响应。
- 发布形态是 Rust loopback 服务 + 系统浏览器，不引入 Electron/Tauri。
- 所有实现变更应在 GSD execute-phase 工作流中执行。

## Current Codex Data Contract

### Discovery roots

- CODEX_HOME 已设置时，Codex 当前实现要求该值存在且是目录，并 canonicalize；未设置时回退到 ~/.codex。[VERIFIED: https://github.com/openai/codex/blob/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs/core/src/config/mod.rs#L4465-L4474] Profiler 为满足 D-06/MissingDirectory：选择 override 或 expanded fallback 后先形成 absolute normalized candidate；目录存在时 canonicalize，不存在时保留 candidate 作为 in-memory attempted display path 并发布 `MissingDirectory`，不得写入 SQLite/WAL。
- 活动/未归档 rollout 位于 sessions/YYYY/MM/DD/rollout-*.jsonl[.zst]，归档 rollout 位于 archived_sessions；当前读取器同时支持 .jsonl 与 .jsonl.zst。[VERIFIED: https://github.com/openai/codex/blob/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs/rollout/src/list.rs#L420-L421 + compression.rs]
- 当前本机 codex-cli 0.144.2 样本的外层只有 timestamp、type、payload；session_meta payload 含 id/session_id/timestamp 等元数据但无 title；user_message payload 才含 message。[VERIFIED: local metadata-only inspection, 2026-07-14]

### Safe title contract

推荐固定以下优先级；只有带有“显式标题”来源证明的数据才能进入 SafeTitle 构造器：

1. session_index.jsonl 中同一 thread id 的最后一条非空 thread_name。该文件由显式 thread name 更新写入，append-only 且最新项胜出。[VERIFIED: https://github.com/openai/codex/blob/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs/rollout/src/session_index.rs#L19-L60 + https://github.com/openai/codex/blob/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs/app-server/src/request_processors/thread_processor.rs#L1561-L1593]
2. 若未来 adapter 支持其他 metadata，只有上游 schema 明确标记为用户显式标题、且 provenance test 证明不是 preview/prompt 派生值时才可接受；Phase 1 没有第二个已获准来源。
3. 无显式标题时使用本地化创建时间 + 短 ID。

SafeTitle 推荐：构造入口按来源命名且不提供通用 raw-string 构造器；trim；把连续空白折叠为一个空格；删除控制字符；最多保留 120 个 Unicode scalar，超长追加省略号；空结果返回 None。原始 String 在构造完成后立即 drop，任何日志只记录 “title_present/title_truncated” 布尔值。120 是本阶段 agent discretion 下的产品上限，不是上游契约。长度限制只是纵深防御，不能把 prompt 变成合法标题。

不得从 state_5.sqlite 的 title/preview/first_user_message 或 rollout 的 user_message/prompt/reasoning 构造标题，即使内容很短或经过截断也不允许。当前本机聚合显示 title 与 first_user_message 相等的记录很多，最大长度 4,857；直接复制会把完整提示词伪装成标题。[VERIFIED: local aggregate-only SQLite inspection; no content values read]

### Scan semantics

- Phase 1 的“活动置顶”应解释为 sessions 根下的未归档记录优先，不能声称正在执行；真正 collecting/active/idle 状态属于 Phase 2。
- 启动后先发布 Scanning 状态，再按 “未归档优先、mtime 倒序” 处理候选文件；每个安全候选提交后 revision 增加，React 在 Scanning 时短轮询并增量显示。
- 空状态使用闭合枚举：MissingDirectory、NoSessions、PermissionDenied、IncompatibleFormat；发现部分可读文件时列表照常显示，兼容告警留在扫描摘要而不是伪装为空。
- 扫描只跟随固定层级与 rollout 文件名，不跟随 symlink；每行设上限，只提取 session_meta 等非内容元数据。user_message/prompt/reasoning 等内容字段不反序列化、不复制，也不参与标题生成。
- zstd 解码放入 spawn_blocking，避免阻塞 Tokio HTTP runtime。[VERIFIED: zstd 0.13.3 official crate supports streaming decode]

## Standard Stack

### Core

| Library | Version | Published | Purpose | Provenance |
|---------|---------|-----------|---------|------------|
| Rust / Cargo | 1.96+（local 1.96.0） | 2026-05-25 toolchain | 后端与官方脚手架 | [VERIFIED: local toolchain] |
| tokio | 1.52.3 | 2026-05-08 | runtime、fs、net、sync、spawn_blocking | [VERIFIED: crates.io + docs.rs] |
| axum | 0.8.9 | 2026-04-14 | loopback REST 和同源应用服务 | [VERIFIED: crates.io + https://docs.rs/axum/0.8.9/axum/serve/fn.serve.html] |
| SQLx / SQLite | 0.9.0 | 2026-05-21 | migrations、事务、参数化查询、读池 | [VERIFIED: crates.io + https://docs.rs/sqlx/0.9.0/sqlx/sqlite/] |
| React / react-dom | 19.2.7 | registry current | session 目录 UI | [VERIFIED: npm registry + https://react.dev/learn/build-a-react-app-from-scratch] |
| Vite / create-vite | 8.1.4 / 9.1.1 | 2026-07-09 / 2026-06-30 | 官方 react-ts 脚手架与静态构建；exact template ranges 为 TypeScript `~6.0.2` 与 Oxlint `^1.71.0`，2026-07-14 approved lock 解析为 6.0.3/1.74.0 | [VERIFIED: npm registry + exact create-vite tarball + package-lock-only resolution + https://vite.dev/guide/] |

SQLx 0.9.0 的 rust-version 是 1.94.0，本机 1.96.0 满足要求。[VERIFIED: crates.io API]
Vite 当前要求 Node 20.19+ 或 22.12+，本机 Node 26.4.0 满足版本下限。[VERIFIED: https://vite.dev/guide/ + local runtime]

### Supporting

| Library | Version | Purpose | When to Use | Provenance |
|---------|---------|---------|-------------|------------|
| tower-http | 0.7.0 | ServeDir/ServeFile | 分离式 frontend 目录同源服务 | [VERIFIED: https://docs.rs/tower-http/0.7.0/tower_http/services/struct.ServeDir.html] |
| serde / serde_json | 1.0.228 / 1.0.150 | 宽松 DTO 与 API DTO | 原始行只在 projector 前短暂存在 | [VERIFIED: crates.io] |
| tracing / tracing-subscriber | 0.1.44 / 0.3.23 | 结构化诊断 | 只记录类型、计数、耗时、错误码 | [VERIFIED: crates.io] |
| chrono | 0.4.45 | RFC3339/UTC 毫秒 | session_meta 时间与 API 时间 | [VERIFIED: crates.io] |
| uuid | 1.23.5 | source UUID 校验、运行时 CSRF nonce | 不把 source UUID 返回浏览器 | [VERIFIED: crates.io] |
| dirs | 6.0.0 | macOS data_dir | 解析 Application Support 后拼接锁定目录名 | [VERIFIED: https://docs.rs/dirs/6.0.0/dirs/fn.data_dir.html] |
| zstd | 0.13.3 | .jsonl.zst 流式读取 | 冷 session 目录发现 | [VERIFIED: crates.io + OpenAI rollout source] |
| async-trait | 0.1.89 | object-safe async adapter port | 为 Phase 3 新 adapter 保留稳定接口 | [VERIFIED: crates.io] |
| thiserror / anyhow | 2.0.18 / 1.0.103 | typed domain errors / composition errors | 库层与 binary 边界 | [VERIFIED: crates.io] |
| tower / tempfile | 0.5.3 / 3.27.0 | Router integration tests / synthetic temp homes | dev-dependencies only | [VERIFIED: crates.io] |

### Explicitly defer

notify、opentelemetry-proto、prost 不应出现在 Phase 1 resolved graph；`futures-util` 不得是 root direct dependency，但 Axum/Tower 的 audited transitive dependency 允许保留。这四个包都不得被 Phase 1 为实时 tail/SSE/OTLP 功能主动引入，相关直接依赖分别留到 Phase 2/3。前端不加 Router、状态库、组件库或测试库；使用 React state、native fetch、CSS 和 scaffold 自带 lint/build。

### Scaffold and install order

以下两条必须是执行阶段创建工程的第一批命令；研究阶段未提前生成工程。[CITED: Cargo Book + Vite official guide]

~~~bash
cargo new --bin backend
npm create vite@9.1.1 frontend -- --template react-ts
~~~

之后在 frontend 先执行 `npm install --package-lock-only --ignore-scripts` 生成候选锁文件，核对 exact graph 通过后才执行 `npm ci --ignore-scripts`；Rust 依赖用 cargo add 写入已由 Cargo 生成的 manifest。不要手写 Cargo.toml、frontend/package.json、vite.config 或初始 src 骨架。

## Package Legitimacy Audit

### Rust crates

| Package | Registry | Weekly downloads | Source repo | Verdict | Disposition |
|---------|----------|------------------|-------------|---------|-------------|
| axum | crates.io | 7.47M | tokio-rs/axum | OK | Approved |
| tokio | crates.io | 14.46M | tokio-rs/tokio | OK | Approved |
| tower-http | crates.io | 8.03M | tower-rs/tower-http | OK | Approved |
| sqlx | crates.io | 2.35M | launchbadge/sqlx | OK | Approved |
| serde / serde_json | crates.io | 17.99M / 17.80M | serde-rs | OK | Approved |
| tracing / tracing-subscriber | crates.io | 12.39M / 9.61M | tokio-rs/tracing | OK | Approved |
| chrono | crates.io | 10.60M | chronotope/chrono | OK | Approved |
| uuid | crates.io | 11.50M | uuid-rs/uuid | OK | Approved |
| thiserror / anyhow | crates.io | 22.45M / 13.32M | dtolnay | OK | Approved |
| dirs | crates.io | 4.79M | soc/dirs-rs | OK | Approved |
| zstd | crates.io | 5.05M | gyscos/zstd-rs | OK | Approved |
| async-trait | crates.io | 8.71M | dtolnay/async-trait | OK | Approved |
| tower / tempfile | crates.io | 10.84M / 11.65M | tower-rs / Stebalien | OK | Approved, dev only |

### npm direct scaffold packages

| Package | Version | Weekly downloads | Source repo | Verdict | Disposition |
|---------|---------|------------------|-------------|---------|-------------|
| create-vite | 9.1.1 | 637K | vitejs/vite | SUS: too-new | Required official scaffold; human verification checkpoint |
| react / react-dom | 19.2.7 | 153M / 121M | facebook/react | OK | Approved |
| @types/node | 24.13.3 | registry + candidate lock verified | DefinitelyTyped/DefinitelyTyped | OK | Template range `^24.13.2`; approved lock resolution |
| @types/react / @types/react-dom | 19.2.17 / 19.2.3 | 113M / 92.8M | DefinitelyTyped/DefinitelyTyped | OK | Approved |
| vite | 8.1.4 | 129M | vitejs/vite | SUS: too-new | Scaffold-owned; human verification checkpoint |
| @vitejs/plugin-react | 6.0.3 | 58.7M | vitejs/vite-plugin-react | SUS: too-new | Scaffold-owned; human verification checkpoint |
| oxlint | 1.74.0 | registry + candidate lock verified | oxc-project/oxc | SUS: too-new | Template range `^1.71.0`; human verification checkpoint |
| typescript | 6.0.3 | registry + candidate lock verified | microsoft/TypeScript | SUS: too-new | Template range `~6.0.2`; human verification checkpoint |

Gate 刷新于 2026-07-14；无 SLOP 包。`create-vite@9.1.1` exact tarball 的 `template-react-ts/package.json` 已核对为：scripts `dev=vite`, `build=tsc -b && vite build`, `lint=oxlint`, `preview=vite preview`；ranges `react/react-dom ^19.2.7`, `@types/node ^24.13.2`, `@types/react ^19.2.17`, `@types/react-dom ^19.2.3`, `@vitejs/plugin-react ^6.0.3`, `oxlint ^1.71.0`, `typescript ~6.0.2`, `vite ^8.1.1`。临时 `npm install --package-lock-only --ignore-scripts` 解析的 approved direct graph 为 React/React DOM 19.2.7、@types/node 24.13.3、@types/react 19.2.17、@types/react-dom 19.2.3、plugin-react 6.0.3、Oxlint 1.74.0、TypeScript 6.0.3、Vite 8.1.4。真实项目先以 package-lock-only 重现并核对 exact versions/integrities、`resolved == dist.tarball`、normalized official repository exact equality 和无 lifecycle，通过后才 `npm ci --ignore-scripts`；任何漂移必须重新人工批准。

## Architecture Patterns

### System Architecture Diagram

~~~text
CODEX_HOME
  ├─ session_index.jsonl ─┐
  ├─ sessions/**/*.jsonl ├─> CodexCatalogAdapter (read-only, bounded input)
  └─ archived_sessions/* ┘
                 |
                 v
      RawSourceRecord (task-local only)
                 |
                 v
       PrivacyProjector / SafeTitle
        | valid                     | missing/invalid
        v                           v
 NormalizedEvent v1          generated display fallback / typed scan error
        |
        v
 bounded mpsc<StoreCommand> ──> SingleWriter ──transaction──> normalized_events
                                      |                       session_catalog
                                      |                       ignored_sessions
                                      └────────────────────── revision
                                                               |
Browser <─ same-origin static + /api/v1 snapshot ─ Axum <─ read-only SQLx pool
   |
   └─ polls only while scan.state == scanning; Phase 2 adds revision SSE
~~~

### Recommended Project Structure

必须先由脚手架创建 backend/ 和 frontend/，再演进为：

~~~text
backend/
├── migrations/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── app.rs
│   ├── config.rs
│   ├── domain/
│   ├── privacy/
│   ├── source/codex_catalog.rs
│   ├── store/
│   ├── projection/
│   └── api/
└── tests/
frontend/
├── src/
│   ├── api/
│   ├── components/
│   ├── model/
│   └── App.tsx
└── dist/
scripts/
└── run-local
~~~

main.rs 只做 composition root；业务模块放 lib.rs 下，便于 integration tests。run-local 只负责 npm build 后设置静态目录 override 并 cargo run；发布包则把 binary 与 frontend/ 目录并列。

### Pattern 1: Privacy projector before the first await

有界 raw JSON line 与 session_index thread_name 只能存在于 adapter 的同步解析作用域；user_message、prompt、reasoning 等内容字段不得反序列化或复制。PrivacyProjector 仅允许由 session_index 显式 thread_name 构造 SafeTitle，并生成只含 source session id、可选 SafeTitle、时间、archive flag、source kind、schema version 的 NormalizedEvent；随后先 drop raw buffer，再 await 发送。mpsc 元素类型只能是 NormalizedEvent/StoreCommand，不能是 serde_json::Value 或原始 String。

### Pattern 2: Stable facts and replayable projection

NormalizedEvent 是版本化事实；session_catalog 是 projection。事实幂等键推荐 source_kind + source_session_id + event_kind + source_revision。目录 UI 不查询原始事件。后续 adapter 仍输出同一顶层 envelope，并通过新 variant 扩展。

推荐最小表：

| Table | Required fields | Privacy rule |
|-------|-----------------|--------------|
| normalized_events | idempotency_key, schema_version, source_kind, event_kind, source_session_id, occurred_at_ms, observed_at_ms, safe_payload | safe_payload 必须由 typed enum 序列化，禁止任意 raw JSON |
| session_catalog | record_id, source_session_id, short_id, explicit_title, created_at_ms, updated_at_ms, archived, revision | explicit_title nullable，且只能来自已批准的 session_index provenance；display title 缺失时由时间+短 ID 生成 |
| ignored_sessions | ignored_id, source_session_id, short_id, ignored_at_ms | 不保存 title、path 或删除前快照 |
| app_state | projection_version, revision | 不保存来源正文 |

### Pattern 3: Single writer with atomic control commands

一个专用 SqliteConnection 由 writer actor 独占；read-only pool 只查询。SQLite WAL 允许 reader 与 writer 并发，但仍只有一个 writer，因此 actor 与 SQLite 模型一致。[CITED: https://sqlite.org/wal.html]

DeleteOne 必须在一个事务内：插入 ignore marker → 删除 session 的 projection → 删除 session 的 normalized events → revision + 1 → commit。ClearAll 在 scanner quiescent 后先 INSERT OR IGNORE SELECT 所有完整 generation 已知 source ids 到 ignored_sessions，再清空 projection/events、推进 generation fence 并递增 revision。每个 Ingest transaction 都必须重新查询 ignored_sessions；不能信任 scanner 预读的 ignore 集合。commit 后才返回 API 成功；随后执行 WAL TRUNCATE checkpoint。PRAGMA foreign_keys=ON、busy_timeout、journal_mode=WAL、secure_delete=ON 必须在连接配置中显式设置。[CITED: SQLite WAL/foreign key/secure_delete docs]

### Pattern 4: Versioned, minimal API

推荐 Phase 1 API：

| Method | Path | Response/request allowlist |
|--------|------|----------------------------|
| GET | /api/v1/catalog | 单个 atomic envelope：scan/count、sorted sessions、ignored records、revision 由一个 SQLite read transaction 产生；resolvedCodexHome 从 in-memory config 附加，运行时 CSRF token 从 process state 附加 |
| DELETE | /api/v1/sessions/{recordId} | Axum 0.8 brace template；local recordId path + exact JSON `{}`；不接收/返回 source session id |
| POST | /api/v1/sessions/clear | bounded JSON 只含 confirmation/expectedRevision/expectedCount，confirmation 必须精确等于“清空” |
| POST | /api/v1/ignored/{ignoredId}/restore | Axum 0.8 brace template；local ignoredId path + exact JSON `{}`；删除 marker 后触发重扫 |

所有 mutation 要求 X-Codex-Profiler-Token 与 `Content-Type: application/json`；不配置 CORS；校验 Host 和浏览器产生的 Origin 与实际 127.0.0.1:port 完全匹配。前端只持有本地 recordId/ignoredId，不接触完整 source id。

### Pattern 5: Loopback listener ownership

从推荐起始端口 4767 开始顺序尝试；每次直接 bind 127.0.0.1:port，成功后保留该 TcpListener 并交给 axum::serve，禁止先探测后重新绑定。服务准备完成后再执行 /usr/bin/open http://127.0.0.1:actual-port/。open 失败只输出 URL，不终止服务。[VERIFIED: axum 0.8.9 serves a supplied listener]

### Pattern 6: Scan snapshot plus temporary polling

扫描状态为 Resolving → Enumerating → Scanning → Complete/typed empty/error。writer 分配并持久化单调 generation；每个 candidate/progress/terminal command 都带 generation，旧 generation 无副作用。active generation 中的新 rescan 请求必须等待下一次完整 generation 的 terminal commit。每提交一个小批次更新 discovered/examined/revision。React 仅在非终态时每 500ms 拉取 atomic catalog snapshot，终态立即停止；Phase 2 加 SSE 时复用同一 revision，不改目录 DTO。

### Anti-Patterns to Avoid

- 从 state_5.sqlite 的 title/preview/first_user_message，或任何 rollout user_message/prompt/reasoning 生成标题。
- 在 projector 前 spawn、send、trace 或 anyhow context 原始 payload。
- API 返回 rollout path、cwd、完整 source ID 或 raw compatibility error。
- 删除 projection 但保留 normalized_events，或清空后不写 ignore markers。
- 用 source short ID 作为 mutation 主键；碰撞时会删错记录。
- bind localhost 或 0.0.0.0；前者解析范围不明确，后者直接开放 LAN。
- 开放 wildcard CORS；loopback 服务仍会受跨站请求和 DNS rebinding 影响。
- 先检查端口空闲再 bind；存在 TOCTOU。
- 让 React 解析 rollout、计算标题、决定忽略状态或复制排序业务规则。
- Phase 1 引入 notify/OTLP/SSE/阶段分类，扩大 walking skeleton。

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| 工程骨架 | 手写 Cargo/Vite 文件 | cargo new、create-vite | 用户锁定且官方模板负责版本组合 |
| JSON 解析 | split/regex rollout | serde_json + 宽松小 DTO | 转义、未知字段和 Unicode 边界复杂 |
| zstd | 自己调用 shell 解压 | zstd streaming decoder | 不依赖外部 CLI，支持流式上限 |
| SQLite migrations | 启动时拼 DDL | sqlx::migrate! | 版本、顺序、失败状态已有实现 |
| SQL 参数 | format SQL | sqlx bind/query | 避免注入和转义错误 |
| 静态目录 | 自己拼 URL 到文件路径 | tower_http::ServeDir | 已处理 ..、反斜杠、MIME、权限错误 |
| macOS 数据根 | 拼 HOME/Library | dirs::data_dir + 固定 app 子目录 | 使用平台标准目录解析 |
| 浏览器打开 | AppleScript 拼字符串 | /usr/bin/open + 单个固定 URL 参数 | 无 shell 插值 |
| 测试临时目录 | 固定 /tmp 路径 | tempfile | 并行隔离与清理 |

## Code Examples

### SafeTitle construction

~~~rust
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
~~~

这是推荐实现形状；构造器名编码已批准的来源，位于 privacy 模块且字段私有。不要提供 parse/from_str 等通用入口；API/store 只能接收 SafeTitle。

### Retain the bound loopback listener

~~~rust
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
~~~

[CITED: https://docs.rs/tokio/1.52.3/tokio/net/struct.TcpListener.html + https://docs.rs/axum/0.8.9/axum/serve/fn.serve.html]

## Common Pitfalls

### Pitfall 1: “标题”实际是完整首条提示词

**What goes wrong:** 数据库、WAL 和响应保存数千字符 prompt。  
**Why it happens:** Codex 当前 best-effort title/preview 可能由 first user message 得到。
**How to avoid:** 只接受 session_index 显式 thread_name；缺失时使用日期时间 + 短 ID。长度截断不能改变来源合法性。
**Warning signs:** schema 出现 preview/first_user_message/raw_message，SafeTitle 存在通用字符串构造器，或测试允许短 prompt 成为标题。

### Pitfall 2: 隐私过滤发生在 channel consumer

**What goes wrong:** 即使最终没有落库，原始正文已进入队列、panic/debug 或 tracing。  
**How to avoid:** projector 必须在首次 await/send 前完成；channel 类型不允许 raw 值。  
**Warning signs:** Sender<serde_json::Value>、tracing::debug!(?event)、anyhow context 拼原始行。

### Pitfall 3: 删除后扫描再次导入

**What goes wrong:** 用户认为删除成功，重启后记录恢复。  
**How to avoid:** ignore marker 与删除同事务；每个 writer Ingest transaction 重新查询 ignore；clear 在 scanner quiescent 后建立完整 ignore set；restore 是唯一移除 marker 的路径且等待下一 full generation。
**Warning signs:** ignored_sessions 保存 title，或 clear 先 delete 后枚举 id。

### Pitfall 4: 源文件被误删

**What goes wrong:** Profiler 删除破坏 Codex 历史。  
**How to avoid:** source adapter 只使用 read-only open；delete command 只知道 Profiler DB key，不接受 rollout path。  
**Warning signs:** remove_file、rename 或 write 权限出现在 source 模块。

### Pitfall 5: 本地服务被跨站调用

**What goes wrong:** 恶意网页对 127.0.0.1 发清空请求。  
**How to avoid:** loopback + exact Host/Origin + no CORS + JSON + runtime CSRF header。  
**Warning signs:** Access-Control-Allow-Origin: *，mutation 接受 form-urlencoded 或无 token。

### Pitfall 6: 扫描器被大行或 symlink 拖垮

**What goes wrong:** 巨型工具输出导致高内存；symlink 造成越界/循环。  
**How to avoid:** 固定目录深度、文件名过滤、不跟 symlink、单行大小上限、zstd spawn_blocking。  
**Warning signs:** read_to_string 整个 rollout，递归 follow_links。

### Pitfall 7: 单写边界名存实亡

**What goes wrong:** API handler 和 scanner 各自拿 pool 写入，revision/ignore/event 顺序分裂。  
**How to avoid:** 所有 mutation 都变成 StoreCommand；pool 只读。  
**Warning signs:** api/ 或 source/ 直接出现 INSERT/UPDATE/DELETE。

### Pitfall 8: 动态端口与静态资源路径不一致

**What goes wrong:** 打开的端口不是实际监听端口，或 release 依赖源码目录。  
**How to avoid:** 从 listener.local_addr 获取 URL；release 默认 static root 相对 binary，开发只用显式 env override。  
**Warning signs:** 硬编码 localhost URL、current_dir 推导发布资源。

## State of the Art

| Old Approach | Current Approach | Impact |
|--------------|------------------|--------|
| Create React App | 官方 Vite react-ts scaffold | React 官方当前从零构建文档给出 Vite 命令。[CITED: react.dev] |
| 将 Codex state DB 当第三方 API | rollout 非内容元数据 + session_index 显式名称的宽松 adapter | 避免 schema migration 耦合，并阻断 prompt 派生标题 |
| 前端直接读取文件 | Rust privacy boundary + versioned REST | 原始内容不进入浏览器 |
| 多 handler 直接写 SQLite | 单写 actor + WAL read pool | 删除、投影、revision 原子一致 |
| 打开 wildcard CORS 的 localhost 服务 | exact loopback/Host/Origin/CSRF | 防止跨站 destructive request |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| — | None. 技术事实均由官方源码/文档、registry 或本机 metadata-only 检查支撑；120 字、4767 端口、8→12 位冲突扩展等为明确推荐，不作为外部事实。 | — | — |

## Open Questions (RESOLVED)

无阻塞问题，以下事项已有最终结论：

1. **RESOLVED — active 语义：** Phase 1 的 active 最终定义为未归档/位于 sessions 根，不表示模型当前正在执行；运行状态留给 Phase 2。
2. **RESOLVED — short ID 语义：** 默认显示 8 位短 ID；若目录内碰撞，仅碰撞项扩展为 12 位。mutation 始终使用本地 recordId。
3. **RESOLVED — title 来源：** Phase 1 只接受 session_index 中可证明为显式命名操作产物的 thread_name；任何 user_message、prompt、reasoning、preview、first_user_message 均不得生成或回退为标题。缺失时固定回退到日期时间 + 短 ID。

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|-------------|-----------|---------|----------|
| rustc | backend | ✓ | 1.96.0 | — |
| cargo | scaffold/build/test | ✓ | 1.96.0 | — |
| Node.js | create-vite/build | ✓ | 26.4.0 | — |
| npm | create-vite/install | ✓ | 11.17.0 | — |
| SQLite CLI | diagnosis only | ✓ | 3.51.0 | SQLx bundled SQLite at runtime |
| Apple clang | zstd native build | ✓ | Apple clang 21.0.0 | — |
| /usr/bin/open | auto browser | ✓ | macOS system tool | 输出 URL，服务继续运行 |
| Codex local data | SRC-01 validation | ✓ | codex-cli 0.144.2; 300 rollout files | synthetic fixtures for automated tests |

No missing blocking dependency. 本机 Node 26 不是 Vite 文档列出的最低分支示例，但数值高于 22.12，当前 scaffold/registry 检查可用；执行阶段仍应以 npm engine check 为准。

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Rust built-in libtest via cargo test；frontend 使用 scaffold 的 Oxlint + tsc/vite build；framework-free smoke controller checks |
| Config file | none — Cargo/Vite scaffold provides defaults; Wave 0 adds backend integration tests only |
| Quick run command | `cargo test --manifest-path backend/Cargo.toml --lib privacy::tests::safe_title_accepts_explicit_thread_name -- --exact --test-threads=1`（先以 `--list` 断言符号存在） |
| Full suite command | `cargo test --manifest-path backend/Cargo.toml && npm --prefix frontend run lint && npm --prefix frontend run build && scripts/smoke-e2e all` |

[VERIFIED: https://doc.rust-lang.org/cargo/commands/cargo-test.html]

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| SRC-01 | CODEX_HOME fallback、plain/zst、active/archive、增量 scan、四类空状态、显式 session_index 标题与日期时间+短 ID fallback | integration | cargo test --manifest-path backend/Cargo.toml --test catalog_discovery | ❌ Wave 0 |
| HIST-03 | delete/clear 原子写 ignore、重扫不恢复、restore 显式恢复、源文件不变 | integration | cargo test --manifest-path backend/Cargo.toml --test record_management | ❌ Wave 0 |
| PRIV-01 | 合成敏感正文不出现在标题、channel capture、DB/WAL 查询、logs capture、API JSON；短 prompt 也必须走日期时间+短 ID fallback | integration/security | cargo test --manifest-path backend/Cargo.toml --test privacy_boundary -- --test-threads=1 | ❌ Wave 0 |
| PRIV-02 | listener 只绑定 127.0.0.1；Host/Origin/CSRF 拒绝；无 CORS | integration/security | cargo test --manifest-path backend/Cargo.toml --test loopback_server | ❌ Wave 0 |
| D-05/D-07 | UI 在 scanning 时轮询并增量渲染，终态停止 | controlled behavior smoke + build | `scripts/smoke-e2e frontend-behavior` | ❌ scaffold not created |
| D-09/D-11 | 单删确认显示 title/shortId，清空要求精确输入“清空” | manual UAT | browser UAT | manual-only: interaction wording |

### Sampling Rate

- **Per task commit:** 对应单个 cargo integration target；前端任务运行 npm lint + npm build。
- **Per wave merge:** 完整 cargo test + npm lint + npm build。
- **Phase gate:** full suite green，并用真实 Codex 目录做一次只读 UAT；真实数据不得复制为 fixture 或写入日志。

### Wave 0 Gaps

- [ ] backend/src/lib.rs — thin binary 与可测试模块边界
- [ ] backend/tests/support/mod.rs — 在每个 temp root 运行时生成 plain/zstd/session_index fixtures，含显式标题、无标题和短 prompt canary；不提交 fixture data files
- [ ] backend/tests/catalog_discovery.rs — SRC-01
- [ ] backend/tests/record_management.rs — HIST-03
- [ ] backend/tests/privacy_boundary.rs — PRIV-01，包含 canary secrets 并扫描 DB/API/log capture
- [ ] backend/tests/loopback_server.rs — PRIV-02 与 CSRF
- [ ] backend dev-dependencies: tower 0.5.3、tempfile 3.27.0

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | 单用户 loopback 工具，无账户；不声称本地进程隔离 |
| V3 Session Management | yes, limited | 每进程随机 CSRF token，仅内存保存，重启失效 |
| V4 Access Control | yes | 127.0.0.1 bind、exact Host/Origin、no CORS、mutation token |
| V5 Input Validation | yes | serde typed DTO、deny_unknown_fields、UUID/recordId 校验、body/line 上限 |
| V6 Cryptography | no at-rest crypto | 不自制加密；目录 0700、DB 0600；token 用 uuid v4/getrandom |
| V7 Error/Logging | yes | 静态错误码与计数；禁止 payload、title、path 进入日志 |
| V12 Files/Resources | yes | 只读、固定根/深度、no symlink、文件名 allowlist、zstd/line 上限 |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| malicious rollout JSON / oversized line | Tampering / DoS | bounded read、宽松 DTO、typed error、skip one candidate |
| symlink/path escape | Tampering / Information Disclosure | 不跟 symlink、canonical root、固定文件模式 |
| raw payload logging / prompt-derived title | Information Disclosure | provenance-specific SafeTitle constructor、no raw Debug、short-prompt canary tests |
| SQL injection | Tampering | SQLx bind parameters |
| cross-site localhost mutation | Spoofing / Tampering | Host/Origin/no-CORS/CSRF |
| short-ID collision | Tampering | mutation 使用 local recordId；短 ID 仅展示 |
| delete/reimport race | Tampering | single writer + ignore marker in same transaction |
| stale WAL content after delete | Information Disclosure | secure_delete=ON + post-commit wal_checkpoint(TRUNCATE) |
| LAN exposure | Information Disclosure | explicit Ipv4Addr::LOCALHOST bind and listener test |

SQLite secure_delete 会覆盖普通表的已删除内容，但不等价于对 APFS snapshot/backup 的取证级擦除；本项目的强保证来自“除 SafeTitle 外敏感正文从未落库”，而不是承诺磁盘安全擦除。[CITED: https://sqlite.org/pragma.html#pragma_secure_delete]

## Sources

### Primary / Official

- https://github.com/openai/codex/tree/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs — current OpenAI source snapshot used for CODEX_HOME, rollout, title, index and compression behavior.
- https://github.com/openai/codex/blob/d7ba5ff9553a6aa0898a8e3bd5cb3bc00d0c9ddf/codex-rs/app-server/README.md — thread/list metadata and versioned thread lifecycle.
- https://doc.rust-lang.org/cargo/commands/cargo-new.html — Cargo package scaffold.
- https://vite.dev/guide/ — create-vite react-ts templates and Node requirement.
- https://react.dev/learn/build-a-react-app-from-scratch — React official Vite recommendation.
- https://docs.rs/axum/0.8.9/axum/serve/fn.serve.html — supplied listener serving.
- https://docs.rs/tower-http/0.7.0/tower_http/services/struct.ServeDir.html — safe static directory service.
- https://docs.rs/sqlx/0.9.0/sqlx/sqlite/ — SQLite driver and connection options.
- https://docs.rs/sqlx/0.9.0/sqlx/macro.migrate.html — embedded migrations.
- https://sqlite.org/wal.html — WAL concurrency and single-writer limitation.
- https://sqlite.org/foreignkeys.html — per-connection foreign-key enforcement.
- https://sqlite.org/pragma.html#pragma_secure_delete — delete scrubbing semantics and limits.
- https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/MacOSXDirectories/MacOSXDirectories.html — Application Support placement.
- https://docs.rs/dirs/6.0.0/dirs/fn.data_dir.html — macOS data_dir mapping.
- crates.io API and npm registry — versions, publish times, repositories, downloads and postinstall audit.

### Direct Local Validation

- codex-cli 0.144.2; metadata-only JSON key/type inspection and aggregate-only state schema/count/length checks on 2026-07-14. No prompt, code, command, diff or tool output values were read into the report.
- rustc/cargo 1.96.0, Node 26.4.0, npm 11.17.0, SQLite CLI 3.51.0, Apple clang 21.0.0, /usr/bin/open.

## Metadata

**Confidence breakdown:**
- Standard stack: MEDIUM — registry and official docs verified; npm latest releases are fast-moving and several triggered the required freshness gate.
- Architecture: MEDIUM — SQLite/Axum patterns are stable; Codex file formats are internal and must remain behind tolerant adapters.
- Privacy boundary: MEDIUM — design is enforceable with types/tests, but source title semantics can evolve.
- Pitfalls: MEDIUM — cross-checked against official source, SQLite docs and current local shapes.

**Research date:** 2026-07-14
**Valid until:** 2026-07-21 for Codex/Vite/package versions; stable SQLite/Axum patterns remain valid longer.
