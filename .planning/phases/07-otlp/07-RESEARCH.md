# Phase 7: 修复 OTLP 当前协议兼容、精确区间与健康状态 - Research

**Researched:** 2026-07-15
**Domain:** Rust OTLP/HTTP logs compatibility, interval projection, source health
**Confidence:** HIGH

## Summary

当前接收器、protobuf/JSON 解码、SQLite 单写者、身份关联和 exact-first 分析链路本身可用；运行中的服务已收到并匹配 `codex.tool_result`，现有隔离检查也保持通过。[VERIFIED: local loopback API, read-only SQLite, `backend/tests/otlp.rs`]

缺口集中在四个契约漂移点：当前 Codex 0.144.2 的 WebSocket 请求发送耗时事件是 `codex.websocket_request`，但接收器、写入校验和 SQLite CHECK 只允许旧的 `codex.api_request`/`codex.sse_event`/`codex.tool_result`；上游在被测操作结束后发出 duration 事件，因此 `occurred_at_ms` 是完成点；上游 `success` 可按字符串导出，而解码器只接受布尔；解码器丢弃未知记录后仍刷新“active”，会把“收到 OTLP 包”误报成“精确增强兼容”。`codex.websocket_request` 的 duration 精确表示 WebSocket send 本身，不应被解释为完整模型响应耗时。[VERIFIED: OpenAI Codex rust-v0.144.2 source, current codebase]

**Primary recommendation:** 保留现有单写者、隐私白名单和确定性关联边界，新增 `codex.websocket_request` 的端到端允许与 API 阶段映射；用完成点减 duration 构造 exact 区间；将字符串/布尔 success 归一化；把传输活跃度与兼容性健康拆开统计和展示。

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| OTLP 记录计数、白名单与属性归一化 | API / Backend | — | 不可信 OTLP payload 只能在接收边界被裁剪，正文不得进入存储。[VERIFIED: `backend/src/otlp.rs`, PRIV-01] |
| `codex.websocket_request` 持久化 | Database / Storage | API / Backend | 事件名同时受 Rust 校验和 SQLite CHECK 约束，需要新增迁移而非只改解码器。[VERIFIED: `backend/src/store/writer.rs`, migration `0006_current_otlp_events.sql`] |
| exact 区间投影 | API / Backend | Database / Storage | 数据库存完成时间与 duration，分析层负责计算 `[end-duration, end]` 并与 rollout 互斥切片。[VERIFIED: `backend/src/analysis.rs`] |
| 传输/兼容性健康 | API / Backend | Browser / Client | 后端掌握原始记录总数和兼容记录数，前端只展示固定安全状态与计数。[VERIFIED: `backend/src/otlp.rs`, `frontend/src/components/CatalogStatus.tsx`] |
| session 关联与隔离 | Database / Storage | API / Backend | 单写者按 source session，再按 turn/item 细化；零个或多个候选不会写入其他 session。[VERIFIED: `backend/src/store/writer.rs`, `backend/tests/otlp.rs`] |

## Project Constraints (from AGENTS.md)

- Rollout 的 `occurred_at_ms` 只表示业务事件时间，禁止用 `observed_at_ms - occurred_at_ms` 计算采集延迟；OTLP 批次延迟必须保持独立接收口径。[VERIFIED: `AGENTS.md`]
- 技术栈保持 Rust 后端、React 前端、SQLite + SQLx、Axum 和现有 OTLP proto；本阶段不引入新包。[VERIFIED: `AGENTS.md`, `backend/Cargo.toml`]
- 完全本地运行，仅支持当前 macOS Codex Desktop；默认不得保存 prompt、arguments、output 或其他正文。[VERIFIED: `AGENTS.md`, PRIV-01, PRIV-02]
- 只做本次 OTLP 修复，不重构无关模块、不补 README/说明文档、不新增功能。[VERIFIED: `AGENTS.md`]
- 未被用户明确要求时，不生成测试代码或示例代码；规划应复用现有测试命令和真实服务验收，不创建新测试文件。[VERIFIED: `AGENTS.md`]
- 实施必须从 GSD 工作流进入；当前只产出规划研究，不修改实现、不提交。[VERIFIED: `AGENTS.md`, orchestrator scope]

## Relevant Existing Requirements

| ID | Existing requirement | Research support |
|----|----------------------|------------------|
| SRC-03 | 本地 OTLP 提供 API/工具精确耗时 | 当前 WebSocket API duration 需接收 `codex.websocket_request`。[VERIFIED: official docs and 0.144.2 source] |
| SRC-04 | 展示启用、延迟、断流、兼容性 | 现有 `active` 只表示近期调用 `record_ingest`，未表达兼容记录是否存在。[VERIFIED: `backend/src/otlp.rs`] |
| SRC-05 | 仅身份明确时合并 | 现有 source-session/turn/item 候选数关联应原样保留。[VERIFIED: `backend/src/store/writer.rs`] |
| ANLY-02/03 | 证据等级明确、墙钟互斥 | exact duration 的起止点必须按完成时间回推，再交给现有互斥切片。[VERIFIED: upstream source, `backend/src/analysis.rs`] |
| ANLY-06 | 未知 schema/来源异常有明确警告 | unknown-only batch 需要兼容性状态，不能只显示 active。[VERIFIED: current handler/state flow] |
| LIVE-04 | 展示准确起止时间和来源 | 当前起点前移错误会让 OTLP 片段整体落在操作结束之后。[VERIFIED: `backend/src/analysis.rs`] |
| PRIV-01/02 | 不保存正文，只监听 loopback | 修复必须继续丢弃 body/未知属性，并保留现有 loopback/Host/body-limit 边界。[VERIFIED: codebase and AGENTS.md] |

## Standard Stack

### Core

| Library | Version | Purpose | Why Standard Here |
|---------|---------|---------|-------------------|
| Rust / Cargo | 1.96.0 | 接收、归一化、分析与状态 | 当前本机与仓库工具链。[VERIFIED: `rustc --version`, `cargo --version`] |
| Axum | 0.8.9 | loopback `/v1/logs` 与状态 API | 已有接收路由和 body limit，不需要替换。[VERIFIED: `backend/Cargo.toml`, `backend/src/api/mod.rs`] |
| opentelemetry-proto / prost | 0.32.0 / 0.14.4 | OTLP logs protobuf/JSON DTO | 已支持目标 payload；问题是事件契约而非解码库。[VERIFIED: `backend/Cargo.toml`, current tests] |
| SQLite + SQLx | bundled / 0.9.0 | evidence、身份关联和迁移 | 事件名 CHECK 需要追加迁移；现有单写者应保持唯一写入口。[VERIFIED: `backend/Cargo.toml`, migrations, writer] |
| React / TypeScript | 19.2.7 / 6.0.x | 兼容性健康展示 | 只扩展现有 OTLP 状态 DTO/组件。[VERIFIED: `frontend/package.json`] |

### Supporting

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| serde / serde_json | 1.0.228 / 1.0.150 | OTLP JSON 与状态 DTO | 保留同一 generated DTO 路径。[VERIFIED: `backend/Cargo.toml`] |
| chrono | 0.4.45 | 接收时刻与 active/idle 判定 | 仅用于本机观察/接收时间，不重定义上游业务时间。[VERIFIED: `backend/src/otlp.rs`] |

**Installation:** 无。此阶段不新增外部包。[VERIFIED: phase scope]

## Package Legitimacy Audit

不适用：不安装任何包，继续使用锁定依赖。[VERIFIED: phase recommendation]

## Architecture Patterns

### System Architecture Diagram

```text
Codex Desktop OTLP batch
  -> Axum loopback /v1/logs
  -> decode summary
       -> total log records
       -> compatible safe evidence
       -> unsupported/invalid-safe counts
  -> SQLite single writer
       -> matched | unmatched | ambiguous
  -> analysis projection
       -> end = occurred_at_ms
       -> start = end - duration_ms
       -> exact mutually-exclusive segments
  -> status DTO
       -> transport active/idle
       -> compatibility waiting/compatible/no-compatible-evidence
  -> React status + selected session timeline
```

该流向保持正文在 decode 边界被丢弃，并让“网络上收到记录”与“可用于精确分析的记录”拥有不同事实来源。[VERIFIED: current architecture + recommended contract]

### Recommended Project Structure

| File/area | Responsibility in this phase |
|-----------|------------------------------|
| `backend/src/otlp.rs` | decode summary、事件白名单、success 归一化、传输与兼容性状态 |
| `backend/src/api/handlers.rs` / `backend/src/api/dto.rs` | 把 payload summary 交给写入器，并暴露安全健康字段 |
| `backend/src/store/writer.rs` | 接受新事件名，保持关联与幂等边界 |
| `backend/migrations/0009_*.sql` | 无损扩大 `otlp_evidence.event_name` CHECK |
| `backend/src/analysis.rs` | 完成点回推 exact 区间，映射 WebSocket request 到 API stage |
| `frontend/src/model/catalog.ts` / `CatalogStatus.tsx` | 展示传输状态、兼容性状态与安全计数 |

### Pattern 1: Decode Result Carries Evidence and Accounting

`decode_payload` 不应只返回过滤后的 `Vec<OtlpEvidence>`；它应同时返回 payload 中 log record 总数、兼容 evidence 数和 unsupported 数，handler 再分别更新传输状态和写入摘要。未知记录仍返回 200，但不能刷新“精确增强兼容”时间。[VERIFIED: current false-active path; recommended boundary]

### Pattern 2: Completion-Timestamp Duration Interval

对 `codex.api_request`、`codex.websocket_request`、`codex.tool_result`，将 `occurred_at_ms` 保留为上游被测操作的完成时间，使用 checked conversion 与 checked subtraction 计算起点；零 duration 或溢出不创建 exact candidate。WebSocket 事件只证明 send 区间，不代表从发送到模型完成的全程。[VERIFIED: OpenAI 0.144.2 source; current candidate guards]

### Pattern 3: Exact Identity, No Time-Window Correlation

新事件继续使用 `conversation.id` 解析出的 source session ID；若存在 turn/item 再细化，候选数不是 1 时保持 unmatched/ambiguous。不得为提高匹配数增加时间邻近 fallback。[VERIFIED: SRC-05, existing writer tests]

### Pattern 4: Transport Health Separate from Compatibility Health

保留 disabled/ready/active/idle 表达接收器与近期 batch；另加兼容性状态，至少区分 waiting、compatible、no-compatible-evidence。unknown-only batch 更新 transport 接收时间和 unsupported 计数，但不更新 last-compatible 时间；不要仅凭一个只含官方非性能事件的 batch 断言整个 exporter 协议“不兼容”。[VERIFIED: requirement SRC-04; recommended contract]

### Anti-Patterns to Avoid

- **只改 Rust allowlist：** SQLite CHECK 和 writer 校验仍会拒绝 `codex.websocket_request`。[VERIFIED: current three-layer validation]
- **把 `occurred_at_ms` 当起点：** 会把 duration 区间整体右移到真实操作之后。[VERIFIED: upstream completion emission + current analysis code]
- **unknown-only 记 rejected：** payload 在 OTLP 层合法，只是 profiler 暂不兼容；应返回 200 并记录 unsupported，而不是诱发 exporter 重试。[VERIFIED: current decode semantics; recommended receiver behavior]
- **为健康页保存未知事件名或 body：** 可能把 prompt、arguments、output 或上游新增字段带入数据库/API。[VERIFIED: Codex tool logs contain arguments/output; PRIV-01]
- **重写已有 `occurred_at_ms`：** 数据库已有完成时间和 duration，修正应在 projection 层完成；批量改写会破坏证据语义。[VERIFIED: current schema and upstream semantics]

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| OTLP payload parser | 自定义 protobuf/JSON parser | 现有 `opentelemetry-proto` generated DTO | 当前两种 content type 已通过解码测试。[VERIFIED: `backend/src/otlp.rs`] |
| 事件关联 | 时间窗/字符串模糊匹配 | 现有 source session + turn/item 候选数逻辑 | 可维持跨 session 隔离。[VERIFIED: SRC-05 tests] |
| duration 区间 | 新增数据库 start/end 字段 | 分析层 checked subtraction | 现有记录可立即获得正确投影，无数据重写。[VERIFIED: schema and analysis boundary] |
| OTLP Collector | 引入完整 Collector | 现有 loopback 轻量接收器 | 本地单用户只需要 logs signal 与安全元数据。[VERIFIED: project stack decision] |

## Runtime State Inventory

| Category | Items Found | Action Required |
|----------|-------------|-----------------|
| Stored data | 当前本机 SQLite 有 272 条 `codex.sse_event`、553 条 `codex.tool_result`；825 条既有记录的 status 均为 NULL，422 条带 duration 的 matched evidence 可参与投影。[VERIFIED: 2026-07-15 read-only SQLite query] | 新迁移无损复制旧 evidence 并扩大 CHECK；既有 NULL status 无原始值可恢复，保持 NULL；区间修正在读时投影，无需改写时间。 |
| Live service config | `127.0.0.1:4767` 正在运行，OTLP enabled/configured/active；进程内计数为 107 batches、217 accepted records、34 matched、183 unmatched、0 rejected，最近 batch lag 792 ms。[VERIFIED: 2026-07-15 `/api/v1/otlp`] | 实施后重启服务以加载二进制和迁移；进程内计数重置是现有行为，不做持久化扩展。 |
| OS-registered state | 未发现本阶段需变更的 launchd、端口注册或系统服务；服务是当前本地进程。[VERIFIED: phase scope and listener inspection] | 无。 |
| Secrets/env vars | OTLP 修复不新增 secret/env；用户级 `[otel]` 配置仍只指向 loopback，prompt logging 保持 false。[VERIFIED: current config writer, official docs] | 不读取、不展示 headers/token；不更改 mutation credential。 |
| Build artifacts / installed packages | `backend/target/debug/backend` 是当前运行二进制；依赖无变化。[VERIFIED: running listener and Cargo manifest] | 重新构建并重启；不清理用户现有 build artifacts。 |

## Common Pitfalls

### Pitfall 1: WebSocket transport has a different duration event

**What goes wrong:** 工具 exact 出现但 API exact 始终为零。
**Why it happens:** 当前 Codex WebSocket 路径发 `codex.websocket_request`，现有 allowlist 只认 `codex.api_request`。[VERIFIED: official docs, 0.144.2 source, current code]
**How to avoid:** 同步修改 decode allowlist、writer validation、SQLite CHECK、analysis mapping。[VERIFIED: codebase boundaries]
**Warning signs:** DB 只有 tool/SSE 事件，服务持续 active，目标 session 只有 tool exact。[VERIFIED: local runtime evidence]

### Pitfall 2: Completion time interpreted as start time

**What goes wrong:** exact 片段出现在工具或请求完成之后，且可能扩张 turn 的活动尾部。
**Why it happens:** 上游 await 完成后才记录 elapsed duration 和事件 timestamp，当前分析却执行 `occurred + duration`。[VERIFIED: 0.144.2 source, `analysis.rs`]
**How to avoid:** 使用 `[occurred-duration, occurred]`，并保留 checked arithmetic。[VERIFIED: recommended invariant]

### Pitfall 3: String success silently becomes NULL

**What goes wrong:** 真实运行中的 tool/SSE status 全为空。
**Why it happens:** `find_bool` 仅接受 OTLP BoolValue，而 Codex telemetry 使用 `success_str`/display 字段。[VERIFIED: source and local SQLite]
**How to avoid:** 只接受 BoolValue 或精确小写 StringValue `true`/`false`，归一化为固定 `success`/`failure`，拒绝其他字符串。[VERIFIED: privacy-safe recommendation]

### Pitfall 4: Valid but unsupported payload reports healthy exact enhancement

**What goes wrong:** unknown-only batch 使 `last_received_at` 更新并显示 active，即使 accepted records 为 0。
**Why it happens:** decode 丢失原始记录计数，handler 对空 evidence 仍调用 `record_ingest`。[VERIFIED: `otlp.rs`, `handlers.rs`, `writer.rs`]
**How to avoid:** 分开累计 decoded/compatible/unsupported，并分别维护 last-received/last-compatible；健康文案使用“未收到兼容精确证据”，避免把合法但与性能无关的事件误判为整个协议不兼容。[VERIFIED: recommended health contract]

### Pitfall 5: Schema migration drops historical evidence

**What goes wrong:** 为增加 CHECK 值直接 DROP/CREATE，历史 exact evidence 消失。
**Why it happens:** SQLite 不能原地编辑 CHECK，旧迁移曾使用 DROP/DELETE。[VERIFIED: migrations `0006`, `0007`]
**How to avoid:** 新建兼容表、复制旧行、替换表并重建索引；不得修改已执行的旧 migration。[VERIFIED: current deployed state + SQLx migration discipline]

## Code Examples

按 `AGENTS.md` 要求，本研究不生成示例代码。planner 应在任务 action 中引用上述文件、数据契约和 verified interval 规则。[VERIFIED: project constraint]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| 只接收 `codex.api_request` 作为 API duration | 同时支持 `codex.api_request`（HTTP/SSE request）与 `codex.websocket_request`（WebSocket send） | Codex 0.144.2 当前源码/文档 | 不支持后者会丢失当前 Desktop WebSocket 请求发送区间；两者都不得扩张为完整模型响应耗时。[VERIFIED: official docs and tag source] |
| success 假设为 OTLP bool | 接受 bool 或严格的 `"true"`/`"false"` string | 当前 tracing exporter shape | 固定状态可恢复，且不放宽任意字符串。[VERIFIED: 0.144.2 source] |
| active 等同于兼容 | transport 与 compatibility 两轴 | Phase 7 recommendation | unknown-only 或 schema drift 可被明确展示。[VERIFIED: observed false-positive path] |

**Deprecated/outdated:** Phase 6 research 只列 `codex.api_request`、`codex.sse_event`、`codex.tool_result` 的事件集合；当前官方文档和 0.144.2 源码还包含 WebSocket request/event，因此该集合不能再作为完整兼容白名单。[VERIFIED: Phase 6 research vs current official sources]

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| — | 无。关键结论均由当前仓库、运行中服务/SQLite、官方 Codex 0.144.2 tag 源码和官方文档核验。 | — | — |

## Open Questions (RESOLVED)

1. **Phase 7 requirement IDs 已解析。**
   - Resolution: Phase 7 映射既有 SRC-03/04/05、ANLY-02/03/06、LIVE-04、PRIV-01/02，不新增产品需求。[VERIFIED: `.planning/ROADMAP.md`, Phase 7 plans]

2. **既有 NULL status 保留且不回填。**
   - Resolution: 原始 success 已在 decode 时丢弃且数据库没有可恢复来源；迁移原样保留历史 NULL，只对修复后的新入站记录归一化，避免伪造证据。[VERIFIED: local DB, schema, Phase 7 migration plan]

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|-------------|-----------|---------|----------|
| Rust / Cargo | backend build and verification | ✓ | 1.96.0 | — |
| Node / npm | frontend status build | ✓ | 26.5.0 / 11.17.0 | — |
| SQLite database | migration and runtime evidence | ✓ | bundled/runtime DB readable | temp DB for verification |
| Local profiler listener | real OTLP acceptance | ✓ | `127.0.0.1:4767` | restart newly built binary |
| OpenAI Codex source | protocol verification | ✓ | tag `rust-v0.144.2`, commit `a6645b6...` | official telemetry docs |

**Missing dependencies with no fallback:** 无。[VERIFIED: environment probe]

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Rust built-in tests + Tokio integration tests; frontend Oxlint/TypeScript/Vite build.[VERIFIED: manifests] |
| Config file | `backend/Cargo.toml`, `frontend/package.json` |
| Quick run command | `cargo test --locked --manifest-path backend/Cargo.toml otlp && cargo test --locked --manifest-path backend/Cargo.toml analysis::tests` |
| Full suite command | `cargo fmt --manifest-path backend/Cargo.toml --all -- --check && cargo clippy --locked --manifest-path backend/Cargo.toml --all-targets -- -D warnings && cargo test --locked --manifest-path backend/Cargo.toml --all-targets && npm --prefix frontend run lint && npm --prefix frontend run build` |

当前 quick command 已运行通过：OTLP 4 tests、analysis 2 tests 均通过；这证明基线稳定，但现有断言仍使用布尔 success、旧事件名和 `occurred + duration` 语义，不能证明本阶段修复完成。[VERIFIED: 2026-07-15 command output and test source]

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated/Manual Command | File Exists? |
|--------|----------|-----------|--------------------------|-------------|
| SRC-03 | websocket request 与 tool result 形成 exact API/tool evidence | unit + runtime replay | quick command；运行真实 Codex 后查询 analysis/API | ✅ existing files |
| SRC-04 / ANLY-06 | unknown-only batch 显示 transport active 但 compatibility 为 no-compatible-evidence | handler/status smoke | loopback POST 合法 unknown payload，再 GET `/api/v1/otlp` | ✅ receiver/status path |
| SRC-05 | matched/unmatched/ambiguous 隔离不回归 | integration | `cargo test --locked --manifest-path backend/Cargo.toml otlp` | ✅ `backend/tests/otlp.rs` |
| ANLY-02/03 / LIVE-04 | interval 严格为 `[end-duration,end]` 且互斥 | unit + API inspection | `cargo test ... analysis::tests`；读取选中 session analysis | ✅ `backend/src/analysis.rs` |
| PRIV-01/02 | body/未知属性不进入 DB/API，loopback 边界不变 | existing privacy/full suite | full suite + loopback smoke | ✅ existing privacy/loopback tests |

### Sampling Rate

- **Per task:** 对修改模块运行 quick command 或 frontend lint/build。[VERIFIED: existing toolchain]
- **Per wave:** 运行 backend full suite；涉及 DTO/UI 时加 frontend lint/build。
- **Phase gate:** full suite 全绿，并在真实运行服务中看到至少一个 matched `codex.websocket_request` evidence 和一个 matched `codex.tool_result` tool exact；若 WebSocket duration 大于 0，必须出现对应 API exact，若毫秒取整为 0 则不得伪造片段；unknown-only payload 不得显示兼容健康。

### Wave 0 Gaps

None — existing test files and smoke paths cover the touched boundaries; per `AGENTS.md`,不新增测试文件或测试代码，回归证据使用现有 suite 与真实 payload replay。[VERIFIED: project constraint and repository test layout]

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|------------------|
| V2 Authentication | no | OTLP exporter不持有浏览器 mutation credential；边界是 loopback listener。[VERIFIED: current route/config] |
| V3 Session Management | no | 接收器没有远程用户 session。[VERIFIED: local-only architecture] |
| V4 Access Control | yes | 保留 loopback bind、Host 检查与禁用时 404。[VERIFIED: API security/app config] |
| V5 Input Validation | yes | 1 MiB body limit、严格 content type、generated DTO、事件/属性白名单、安全 token、DB CHECK。[VERIFIED: receiver and schema] |
| V6 Cryptography | no | 数据不离开本机，阶段不引入密钥或自定义密码学。[VERIFIED: scope] |

### Known Threat Patterns for Rust/Axum OTLP Receiver

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| 大 payload 或畸形 protobuf/JSON | Denial of Service | 保留 body limit、解析失败计 rejected、返回 400。[VERIFIED: current behavior] |
| body/arguments/output 泄漏 | Information Disclosure | decode 只投影固定安全元数据；统计 unknown 只存数字，不存事件正文/任意属性。[VERIFIED: PRIV-01 and upstream tool log shape] |
| 伪造 identity 污染其他 session | Spoofing/Tampering | UUID parse、明确 source identity、候选数必须为 1；不加时间窗 fallback。[VERIFIED: writer tests] |
| schema drift 冒充健康 | Tampering/Repudiation | 分开 transport/compatibility 状态，记录 unsupported 计数和 last-compatible。[VERIFIED: recommended health contract] |
| SQL 注入 | Tampering | 继续使用 SQLx bind parameters 和枚举/CHECK，不拼接遥测值。[VERIFIED: writer implementation] |

## Sources

### Primary (HIGH confidence)

- [OpenAI Codex `rust-v0.144.2` tag](https://github.com/openai/codex/tree/rust-v0.144.2) — version-pinned source tree and commit resolution.
- [Codex 0.144.2 session telemetry source](https://github.com/openai/codex/blob/a6645b6b8a656360fa16fb7e1c6721d0697d3d6a/codex-rs/otel/src/events/session_telemetry.rs#L492-L686) — API/WebSocket duration, success encoding, completion-time emission.
- [Codex 0.144.2 tool telemetry source](https://github.com/openai/codex/blob/a6645b6b8a656360fa16fb7e1c6721d0697d3d6a/codex-rs/otel/src/events/session_telemetry.rs#L1026-L1134) — tool await, duration and string success.
- [Codex 0.144.2 WebSocket send source](https://github.com/openai/codex/blob/a6645b6b8a656360fa16fb7e1c6721d0697d3d6a/codex-rs/codex-api/src/endpoint/responses_websocket.rs#L777-L805) — telemetry called after awaited send.
- [Official Codex observability and telemetry docs](https://developers.openai.com/codex/config-advanced#observability-and-telemetry) — current event list, OTLP HTTP config, batching and prompt redaction.
- Current repository `backend/src/otlp.rs`, `backend/src/store/writer.rs`, `backend/src/analysis.rs`, migrations, tests and frontend status model — implementation boundaries.
- Read-only local `/api/v1/otlp` and SQLite queries on 2026-07-15 — runtime behavior and stored evidence.

### Secondary (MEDIUM confidence)

- None needed; critical claims were cross-checked against version-pinned official source, official docs and local runtime evidence.

### Tertiary (LOW confidence)

- None.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — exact manifests and installed tool versions.
- Architecture: HIGH — direct code-path and schema inspection.
- Upstream semantics: HIGH — official 0.144.2 source plus current official docs.
- Runtime evidence: HIGH — live loopback API and read-only local SQLite.
- Pitfalls: HIGH — each reproduces directly from current source/data flow.

**Research date:** 2026-07-15
**Valid until:** 2026-08-14 for the pinned 0.144.2 contract; re-check official source when Codex Desktop/CLI version changes.
