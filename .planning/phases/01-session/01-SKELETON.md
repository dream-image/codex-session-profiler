# Walking Skeleton — Codex Session Profiler

**Phase:** 1
**Generated:** 2026-07-14

## Capability Proven End-to-End

Codex Desktop 用户可以用单个命令打开 loopback Web 应用，看到一个经隐私投影和 SQLite projection 生成的脱敏 session 条目，并删除 Profiler 记录而不修改 Codex 源文件。

## Architectural Decisions

| Decision | Choice | Rationale |
|---|---|---|
| Backend framework | Rust 1.96+（本机 1.96.0）、Tokio、Axum；工程由 `cargo new --bin backend` 生成 | 适合只读文件采集、单进程 SQLite 与 loopback HTTP；保留 supplied listener 可避免端口 TOCTOU，无需安装额外 toolchain |
| Frontend framework | `create-vite@9.1.1` 生成 React 19.2.7 + TypeScript 6.0.3 + Vite 8.1.4 + Oxlint 1.74.0（template ranges 仍为 `~6.0.2`/`^1.71.0`） | 用户指定 React；计划精确核验 tarball manifest、package-lock-only graph、integrity、repository 与 lifecycle，单页产品运行时不需要 SSR、Router 或额外状态库；验证可在测试进程内使用 Vite module loader 做 render-level proof |
| Data layer | SQLite + SQLx migration；一个 writer connection、只读 query side | 事实、投影、ignore marker 与 revision 可在同一事务提交，后续事件可重放 |
| Source boundary | `SourceAdapter → PrivacyProjector → NormalizedEvent` | Codex 内部格式被限制在 adapter，后续 rollout/OTLP 只新增 adapter/variant |
| Privacy contract | `SafeTitle` 是唯一内容型 allowlist，且只接受 `session_index.jsonl` 中可证明为显式命名操作产物的 `thread_name`；raw payload 在首次 await/queue/log 前销毁 | `user_message`、prompt、reasoning、preview、代码、diff、命令参数和工具输出永不生成标题或进入 queue、日志、SQLite、WAL、API；缺失标题使用日期时间+短 ID |
| Identity contract | 完整 `SourceSessionId` 只存在于 typed `NormalizedEvent`、幂等键和内部 SQLite 表 | 后续来源关联需要稳定身份；日志、诊断和浏览器 DTO 只使用 local opaque ID/short ID，不暴露完整 source identity |
| Projection contract | `NormalizedEvent → SingleWriterStore → Projection` | session catalog 与后续 timeline/summary 都由可重放事实生成，React 不复制业务规则 |
| API contract | same-origin `/api/v1/catalog` atomic envelope；opaque local IDs；scan/session/ignored 共用一个 monotonic revision，并带 per-process serverInstanceId | 浏览器以 `(serverInstanceId, revision)` 识别快照，backend 重启会替换内存 mutation token；Phase 2 可加入 revision SSE 而不修改 DTO 语义 |
| Scan coordination | cloneable `CatalogScanHandle` + monotonic generations；active generation 中的新请求等待下一次完整 generation | restore 不会因复用进行中的旧枚举而假完成，后续 watcher 复用同一 owner |
| Startup ordering | 先提交 non-terminal snapshot，再启动 listener/API/static 与 browser，最后后台请求 Startup generation | 面板无需等待全量扫描；barrier test 证明 generation 未完成时 progress 和 partial sessions 已可读 |
| Ignore consistency | `StoreCommand::Ingest` 在 writer transaction 内再次检查 `ignored_sessions`；clear 先取得 scanner quiescence lease 并推进 generation fence | delete/clear 之后到达的 stale ingest 无法把记录重新创建，clear 不会遗漏尚在 active generation 的候选 |
| Local request security | explicit `127.0.0.1` listener、exact Host/Origin、runtime CSRF token、no CORS | loopback 服务仍需防 LAN 暴露、DNS rebinding 和跨站 destructive request |
| Auth | 无账户；每进程内存 CSRF capability 仅保护 mutation | 单用户本地工具不需要身份系统，也不声称隔离同用户本地进程 |
| Data location | `~/Library/Application Support/Codex Session Profiler/`，目录 0700、DB 0600 | 符合锁定的 macOS 本地数据位置，并与只读 CODEX_HOME 分离 |
| Deployment target | Rust binary 与 `frontend/` 静态目录分开分发；`scripts/run-local` 构建 dist 并启动服务 | 满足 D-14，前端可独立替换，二进制不嵌入资源 |
| Port/browser | 从 4767 开始直接顺序 bind loopback，保留成功 listener；ready 后 `/usr/bin/open` actual URL | 端口占用时自动回退且 browser/API/security authority 一致 |
| Directory layout | backend 按 domain/privacy/source/store/projection/api 分层；frontend 按 model/api/hooks/components | 明确所有权和依赖方向，后续垂直切片新增 adapter/projection/UI 而不是重写 Phase 1 |

## Stable Data Flow

```text
CODEX_HOME (read-only)
  → CatalogScanHandle → CatalogScanner / CodexCatalogAdapter (raw DTO task-local)
  → PrivacyProjector / SafeTitle
  → NormalizedEvent v1
  → bounded StoreCommand channel
  → SingleWriter SQLite transaction (ingest rechecks ignored marker)
  → replayable session_catalog projection + revision
  → one-read-transaction /api/v1/catalog safe snapshot
  → React catalog
```

启动扫描、显式重新导入和后续 watcher 都必须通过同一个 `CatalogScanHandle` 请求 scanner owner；进行中 generation 收到的新请求必须安排并等待后续完整 generation。任何新增数据源必须在进入 channel 前完成同一 privacy projection；任何新增 UI 只读取 versioned API projection。

## Directory Layout Contract

```text
backend/
├── migrations/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── app.rs
│   ├── config.rs
│   ├── domain/
│   ├── privacy/
│   ├── source/
│   ├── store/
│   ├── projection/
│   └── api/
└── tests/
frontend/
├── src/
│   ├── api/
│   ├── components/
│   ├── hooks/
│   ├── model/
│   └── App.tsx
└── dist/
scripts/
├── run-local
└── smoke-e2e
```

## Stack Touched in Phase 1

- [ ] Project scaffold — official Cargo and Vite generators, build, lint and Rust integration tests
- [ ] Routing — same-origin SPA plus versioned `/api/v1` routes
- [ ] Database — real normalized-event/catalog/ignore/revision writes and committed reads
- [ ] UI — real session directory and destructive confirmation interactions wired to API
- [ ] Deployment — documented executable `scripts/run-local` full-stack command using separate frontend assets

## Revised Delivery Map

| Wave | Plan | Deliverable |
|---:|---|---|
| 1 | 01-01 / 01-02 | Cargo 与获批 exact create-vite scaffold，可并行生成并锁定 |
| 2 | 01-03 | walking-skeleton RED contracts |
| 3 | 01-04 | typed identity、显式标题 privacy 与 source adapter 边界 |
| 4 | 01-05 | single-writer、projection 与 atomic query contract |
| 5 | 01-06 | source→SQLite→atomic API 的可执行 walking skeleton |
| 6 | 01-07 / 01-08 | 可并行交付 React walking skeleton 与完整 discovery/generation owner |
| 7 | 01-09 | terminal commit interleaving 与单 revision catalog envelope |
| 8 | 01-10 / 01-11 | 可并行的扫描 UI 与 loopback/privacy/startup hardening |
| 9 | 01-12 | stale-ingest-safe management 与 restore→next-generation wiring |
| 10 | 01-13 | 删除、清空、显式重新导入 UI、management smoke 与 `all` dispatcher |

## Out of Scope (Deferred to Later Slices)

- 实时 rollout tail、FSEvents reconciliation、来源健康、断流与重启 cursor 恢复（Phase 2）
- OTLP receiver、batch lag 与双源 exact correlation（Phase 3）
- 思考/API/工具/等待/输出分类、证据等级、互斥墙钟核算与瓶颈汇总（Phase 4）
- 完整实时 timeline、缩放/跟随/范围选择、片段详情与历史回看（Phase 5）
- Codex CLI/IDE、Windows/Linux、云同步、账户、团队、自定义规则、Codex++ 注入（v1 范围外）

## Subsequent Slice Plan

每个后续阶段都在此骨架上增加一个端到端能力，不改变上述 privacy、identity、single-writer、projection 与 API 决策：

- Phase 2: 新增 rollout watcher/tailer adapter、来源健康与 commit 后 revision 通知
- Phase 3: 新增 loopback OTLP adapter 与 exact-first correlator
- Phase 4: 新增版本化 phase projection、exclusive segment 与 summary
- Phase 5: 新增 range timeline API、revision SSE consumer 与交互视口
