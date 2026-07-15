## Domain Invariants

- rollout 的 `occurred_at_ms` 只表示业务事件时间，禁止用 `observed_at_ms - occurred_at_ms` 计算采集延迟。
- rollout 采集延迟只表示本机观察到事件至本地提交的耗时；历史事件年龄不得写入或展示为 `lag_ms`。
- OTLP 批次延迟使用独立接收口径，不与 rollout 延迟混算。

<!-- GSD:project-start source:PROJECT.md -->

## Project

**Codex Session Profiler**

一个面向 Codex Desktop 用户的本地性能分析工具。它实时采集单个 Codex session 的运行事件，在本地 Web 面板中展示思考、API 请求、工具调用、等待和输出等阶段的耗时，并保留历史记录。

**Core Value:** 用户可以准确看出一个 Codex session 的时间花在了哪些阶段。

### Constraints

- **技术栈**: Rust 后端与 React 前端 — 用户指定
- **工程初始化**: React 前端必须使用对应脚手架，Rust 后端必须使用 Cargo 命令创建 — 禁止手动搭建工程结构
- **架构演进**: 采用垂直 MVP 交付，但首阶段必须建立可扩展的事件模型、采集适配器、存储、投影和 API 边界 — 后续功能应增量扩展，避免大规模返工
- **运行方式**: 完全本地运行 — 避免 session 内容离开设备
- **兼容范围**: 首版仅支持 macOS 上的 Codex Desktop — 当前目标环境
- **数据安全**: 默认不存储提示词和工具输出正文 — 只保留性能分析所需元数据

<!-- GSD:project-end -->

<!-- GSD:stack-start source:research/STACK.md -->

## Technology Stack

## Recommended Stack

### Core Technologies

| Technology | Version | Purpose | Why Recommended |
|------------|---------|---------|-----------------|
| Rust | 1.96+（本机 1.96.0） | 本地采集器、阶段归类、API 服务 | 能可靠处理增量文件读取、并发事件流和本地数据；当前 SQLx 0.9 要求 Rust 1.94+ |
| Tokio | 1.52.3 | 异步运行时 | 同时承载文件采集、周期校验、SQLite、HTTP 和 WebSocket；Axum 与 SQLx 的共同运行时 |
| Axum | 0.8.9 | loopback HTTP API 与 WebSocket 推送 | 与 Tokio/Tower 原生组合；`ws` 功能已覆盖实时面板需求 |
| SQLite + SQLx | SQLite bundled / SQLx 0.9.0 | session、阶段、采集游标与来源精度持久化 | 完全本地、无需守护数据库；SQLx 提供异步访问和迁移，适合 Rust 后端 |
| React | 19.2.7 | 本地 Web 面板 | 用户指定 React；适合时间线和实时状态界面 |
| TypeScript | 6.0.3 | 前端类型系统 | `create-vite@9.1.1` exact `react-ts` 模板 range `~6.0.2` 的 approved lock 解析；对 session、阶段、WebSocket 事件使用判别联合 |
| Vite | 8.1.4 | React SPA 脚手架与构建 | `create-vite@9.1.1` 模板 range 的 approved lock 解析版本；Oxlint range `^1.71.0` 解析为 1.74.0，产品运行时不需要 SSR 或全栈框架 |

### Event Source Decision

| Source | Existing Desktop 可接入 | Timing quality | Recommendation |
|--------|------------------------|----------------|----------------|
| `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl` | 是，直接只读 tail | turn 总耗时和 TTFT 可精确；legacy rollout 的 item 起点、delta、命令结束事件不持久化，因此部分阶段只能推导 | **首版主数据源** |
| Codex OTel OTLP/HTTP logs | 是，但需用户配置 `[otel]` 并重启 Desktop | `codex.api_request`、stream 事件和 `codex.tool_result` 带 duration，可精确补强 API 与工具阶段；异步批量导出会有延迟 | **可选精确增强源**，监听 `127.0.0.1` |
| `codex app-server` notifications | 无法附着到已运行 Desktop 的私有 stdio | `turn/*`、`item/started`、`item/completed` 以及工具 `durationMs` 最完整 | 不作为 Desktop 首版采集源；WebSocket transport 官方标为 experimental/unsupported |
| `$CODEX_HOME/state_5.sqlite` | 可读 | 只有 thread 索引、rollout 路径和更新时间等元数据，没有完整阶段事件 | 不直接依赖；避免绑定内部 schema |
| app-server stderr / Desktop 本地日志 | 默认无受支持的持久日志接口 | 环境与版本相关 | 不使用 |

- `exact`：上游直接给出 duration 或 start/end。
- `derived`：由同一 call/turn 的两个可靠时间点计算。
- `estimated`：用相邻持久化事件之间的空档推断。

### Supporting Libraries

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `serde` / `serde_json` | 1.0.228 / 1.0.150 | rollout 与 API 序列化 | 用宽松 DTO 读取所需字段，未知 event/type 保留为 raw metadata，不因上游新增字段失败 |
| `notify` | 8.2.0 | macOS FSEvents 文件变更通知 | 监控 `sessions/` 新文件和 append；通知只作为唤醒信号，配合周期扫描补漏 |
| `tower-http` | 0.7.0 | 静态资源与 HTTP tracing | 生产时由 Rust 服务 Vite `dist/`，保持单一 loopback origin |
| `tracing` / `tracing-subscriber` | 0.1.44 / 0.3.23 | 后端结构化诊断 | 记录采集延迟和解析错误，不记录 prompt、tool input/output 正文 |
| `chrono` | 0.4.45 | RFC3339 与 UTC 时间处理 | 解析 rollout 时间戳并统一落库为 UTC 毫秒 |
| `uuid` | 1.23.5 | session/thread ID 校验 | 解析 Codex UUID，并为本地实体生成 ID |
| `thiserror` / `anyhow` | 2.0.18 / 1.0.103 | 错误边界 | 库层使用 `thiserror`，二进制入口使用 `anyhow` 汇总启动错误 |
| `futures-util` | 0.3.32 | WebSocket stream/sink | Phase 2 才可作为 direct dependency；Phase 1 只允许 audited framework-transitive copy |
| `zstd` | 0.13.3 | 历史 rollout 解压 | 读取 Codex 自动压缩的冷文件 `*.jsonl.zst`；活跃文件仍按 JSONL tail |
| `opentelemetry-proto` / `prost` | 0.32.0 / 0.14.4 | OTLP/HTTP protobuf 接收 | 仅启用 `gen-tonic-messages,logs`，解析本地 `/v1/logs`，不引入完整 Collector |

### Development Tools

| Tool | Purpose | Notes |
|------|---------|-------|
| Cargo | Rust 工程初始化与依赖管理 | 后端必须用 `cargo new --bin backend` 创建，不手写工程骨架 |
| create-vite | React 工程初始化 | 前端必须用官方命令和 `react-ts` 模板创建 |
| Node.js | Vite 构建运行时 | 推荐 Node `24.18.0` LTS；Vite 8 要求 `20.19+` 或 `22.12+` |
| rustfmt / Clippy | Rust 格式与静态检查 | 使用当前 Rust toolchain 自带版本 |

## Installation

## Alternatives Considered

| Recommended | Alternative | When to Use Alternative |
|-------------|-------------|-------------------------|
| rollout JSONL + 可选 OTel | app-server event stream | 仅当 profiler 自己启动并拥有 app-server 进程，或官方未来提供可订阅的 Desktop control socket |
| Axum | Actix Web | 团队已有 Actix 代码和经验，且不需要与 Tokio/Tower 生态统一时 |
| SQLx + SQLite | `rusqlite` | 后端是同步 CLI、没有 WebSocket/异步采集任务时 |
| Vite React SPA | React Router framework / Next.js | 产品出现多路由、SSR、远程部署或服务端渲染需求时；当前本地单页运行时不需要 |
| `notify` + 周期 reconcile | 纯轮询 | 文件系统通知不可用或部署到非本地文件系统时 |
| 自建轻量 OTLP/HTTP logs endpoint | 完整 OpenTelemetry Collector | 需要接收多种 signal、转发到外部后端或生产级队列时；首版本地单用户过重 |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| Create React App | React 官方已弃用 | Vite `react-ts` 脚手架 |
| 把 app-server WebSocket 当 Desktop 监听接口 | 官方标为 experimental/unsupported，且 Desktop 当前进程使用私有 stdio，独立进程无法旁路订阅 | tail rollout JSONL；OTel 作为增强 |
| 只用 OTel | 默认关闭、需重启、异步 batch 有延迟，不能保证所有 Desktop 用户开箱即用 | JSONL 主源 + OTel 可选增强 |
| 直接查询 Codex `state_5.sqlite` 作为业务数据库 | 内部 schema 可变且不含完整事件；同时访问会增加兼容与锁风险 | 读取 rollout，写入 profiler 自己的 SQLite |
| 复制或依赖 Codex 内部 Rust protocol crate | 未承诺为第三方稳定 API，Desktop 自动升级会带来编译或解析耦合 | 本地宽松 serde DTO + fixture 兼容层 |
| 保存完整 rollout 行、prompt 或工具输出 | 与项目隐私约束冲突，且 rollout 可能很大 | 解析后立即丢弃正文，仅保存 ID、类型、时间、duration、状态和精度 |
| Electron/Tauri | 首版目标是独立本地 Web 面板，桌面壳增加发布和权限复杂度 | Rust loopback 服务 + 系统浏览器 |

## Stack Patterns by Variant

- 只读监听 `$CODEX_HOME/sessions`。
- `notify` 唤醒后按文件 byte offset 增量读取；不完整末行留到下一次 append。
- 同一毫秒内以文件顺序和 byte offset 排序，不能只靠 timestamp 去重。
- 每隔短周期重新扫描文件大小，处理漏通知、truncate、rename 和新日期目录。
- 只保存性能元数据；阶段精度主要为 `exact`、`derived` 或 `estimated`。
- profiler 在 loopback 暴露 OTLP/HTTP `/v1/logs`。
- 用户把 Codex `[otel]` exporter 指向该端点并保持 `log_user_prompt = false`。
- 以 conversation/thread ID、turn/trace ID 和时间窗合并 OTel 与 JSONL；OTel 迟到时更新已有阶段，不重复新增。
- OTel payload 只提取 event name、duration、success、tool kind 和关联 ID，正文立即丢弃。
- 活跃 `.jsonl` 流式读取；冷 `.jsonl.zst` 使用 `zstd` 顺序解压。
- 采集游标保存 file identity、byte offset、size/mtime；压缩或移动后按 thread ID 去重。
- 解析失败记录兼容告警并跳过单行，不阻断其他 session。

## Version Compatibility

| Package A | Compatible With | Notes |
|-----------|-----------------|-------|
| Rust 1.96+ | SQLx 0.9.0 | SQLx 0.9.0 的 MSRV 为 1.94.0；本机 1.96.0 满足要求 |
| Axum 0.8.9 | Tokio 1.52.3, tower-http 0.7.0 | Axum `ws`；tower-http `fs,trace` |
| SQLx 0.9.0 | SQLite bundled | 使用 `runtime-tokio,sqlite,migrate,macros,chrono,uuid`，无需系统 SQLite |
| opentelemetry-proto 0.32.0 | prost 0.14.4 | 只启用 OTLP logs message 类型，不启用 tonic server |
| React 19.2.7 | react-dom 19.2.7 | 由 create-vite 模板保持同版本 |
| Vite 8.1.4 | `@vitejs/plugin-react` 6.0.3 | 当前 React 模板组合 |
| TypeScript 6.0.3 | Oxlint 1.74.0 | `create-vite@9.1.1` exact `react-ts` template ranges 的 2026-07-14 approved lock resolution |
| Vite 8.1.4 | Node 20.19+ / 22.12+ | 推荐 Node 24 LTS，避免非 LTS 奇数版本 |
| Codex Desktop 26.707.71524 | codex-cli 0.144.2 rollout | 已在本机验证；上游格式按宽松解析与 fixtures 防漂移，不视为稳定第三方 API |

## Sources

- [OpenAI Codex app-server README](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/app-server/README.md) — transport、schema generation、turn/item lifecycle、工具 duration；MEDIUM
- [OpenAI Codex rollout persistence policy](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/rollout/src/policy.rs) — durable 与 transient event 边界；MEDIUM
- [OpenAI Codex rollout directory layout](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/rollout/src/list.rs) — session 文件路径与压缩格式；MEDIUM
- [OpenAI Codex protocol definitions](https://github.com/openai/codex/blob/393f64565ab46f09d99ca4d9bd973537e72a114b/codex-rs/protocol/src/protocol.rs) — turn/item 时间字段；MEDIUM
- [OpenAI Codex observability and telemetry](https://developers.openai.com/codex/config-advanced#observability-and-telemetry) — OTel 配置、事件与 duration metrics；MEDIUM
- [Axum WebSocket documentation](https://docs.rs/axum/0.8.9/axum/extract/ws/) — Axum 版本与 WebSocket feature；MEDIUM
- [SQLx documentation](https://docs.rs/sqlx/0.9.0/sqlx/) — SQLite、migrate、feature flags；MEDIUM
- [notify documentation](https://docs.rs/notify/8.2.0/notify/) — macOS watcher；MEDIUM
- [OpenTelemetry Proto Rust documentation](https://docs.rs/opentelemetry-proto/0.32.0/opentelemetry_proto/) — OTLP logs protobuf 类型与最小 features；MEDIUM
- [React: Build a React app from Scratch](https://react.dev/learn/build-a-react-app-from-scratch) — 官方 `react-ts` Vite 命令；MEDIUM
- [Vite Getting Started](https://vite.dev/guide/) — scaffolding、template 与 Node 要求；MEDIUM
- [Vite supported releases](https://vite.dev/releases) — Vite 8.1 当前支持状态；MEDIUM
- crates.io、npm registry、Rust stable manifest 与本机生成的 Codex 0.144.2 JSON Schema — 版本核验，2026-07-14；MEDIUM

<!-- GSD:stack-end -->

<!-- GSD:conventions-start source:CONVENTIONS.md -->

## Conventions

Conventions not yet established. Will populate as patterns emerge during development.
<!-- GSD:conventions-end -->

<!-- GSD:architecture-start source:ARCHITECTURE.md -->

## Architecture

Architecture not yet mapped. Follow existing patterns found in the codebase.
<!-- GSD:architecture-end -->

<!-- GSD:skills-start source:skills/ -->

## Project Skills

No project skills found. Add skills to any of: `.claude/skills/`, `.agents/skills/`, `.cursor/skills/`, `.github/skills/`, or `.codex/skills/` with a `SKILL.md` index file.
<!-- GSD:skills-end -->

<!-- GSD:workflow-start source:GSD defaults -->

## GSD Workflow Enforcement

Before using Edit, Write, or other file-changing tools, start work through a GSD command so planning artifacts and execution context stay in sync.

Use these entry points:

- `/gsd-quick` for small fixes, doc updates, and ad-hoc tasks
- `/gsd-debug` for investigation and bug fixing
- `/gsd-execute-phase` for planned phase work

Do not make direct repo edits outside a GSD workflow unless the user explicitly asks to bypass it.
<!-- GSD:workflow-end -->

<!-- GSD:profile-start -->

## Developer Profile

> Profile not yet configured. Run `/gsd-profile-user` to generate your developer profile.
> This section is managed by `generate-claude-profile` -- do not edit manually.
<!-- GSD:profile-end -->
