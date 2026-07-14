---
phase: 1
slug: session
status: planned
nyquist_compliant: true
wave_0_complete: true
created: 2026-07-14
updated: 2026-07-14
---

# Phase 1 — Validation Strategy

## Test Infrastructure

| Property | Value |
|---|---|
| Framework | Rust libtest unit/integration targets; Vite scaffold Oxlint + TypeScript/Vite build; executable dependency-free smoke script |
| Creation order | Cargo/Vite scaffold Wave 1 → RED contracts Wave 2 → modular GREEN slices Wave 3–6 |
| Quick backend | `cargo test ... -- --list` existence guard followed by exact named test(s) with `--exact` |
| Quick frontend | One `lint`, `build`, or named smoke behavior scenario per task |
| Full suite | `cargo test --manifest-path backend/Cargo.toml && npm --prefix frontend run lint && npm --prefix frontend run build && scripts/smoke-e2e all` |
| Full-suite budget | About 90 seconds; phase gate only |

## Sampling Rate

- 每个 task：只运行该 task 的定向 `<automated>`，预期低于 30 秒。
- 每个 wave：只汇总运行该 wave 已产生的定向 checks；首次依赖编译缓存预热只放在 Wave 1。
- Phase gate：运行约 90 秒 full suite，再执行三项 end-of-phase human checks。
- task verification 禁止调用 full suite、watch mode 或仅 `--no-run`；walking skeleton GREEN 必须实际执行 source→SQLite→API 行为。

## Actual Plan / Task Verification Map

| Test ID | Plan / Task | Wave | Requirement / Decision | Targeted automated command | Status |
|---|---|---:|---|---|---|
| 01-SC-01 | 01-01 T1 | 1 | Cargo scaffold | `test -f backend/Cargo.toml && test -f backend/src/main.rs && test ! -e backend/Cargo.lock && git check-ignore --no-index -q backend/target/.probe` | planned |
| 01-SC-02 | 01-01 T2 | 1 | audited Rust graph | locked metadata assertion for all exact root versions/features/kinds; no root direct `notify/futures-util/opentelemetry-proto/prost`; no resolved `notify/opentelemetry-proto/prost` | planned |
| 01-SC-03 | 01-02 T1 | 1 | exact create-vite audit | `create-vite@9.1.1` current/tarball contract plus temporary `--package-lock-only --ignore-scripts` resolution and exact name/version/integrity/normalized-repository/lifecycle assertion for all ten audited specs | planned |
| 01-SC-04 | 01-02 T2/T3 | 1 | actual npm manifest/lock/scripts | exact manifest ranges/scripts; pre-install package-lock-only root/direct version + `resolved == dist.tarball` + exact integrity/repository/lifecycle; only then `npm ci --ignore-scripts`, `lint`, and `build` | planned |
| 01-WS-RED | 01-03 T1/T2 | 2 | SRC-01, HIST-03, PRIV-01, PRIV-02 | exact walking tests and named smoke fail only with `EXPECTED_MISSING_PHASE1_ROUTE` | planned |
| 01-PR-UNIT | 01-04 T1/T2 | 3 | PRIV-01, D-03/D-04 | exact `safe_title_*`, `source_session_id_debug_is_redacted`, and `adapter_*` libtests | planned |
| 01-ST-UNIT | 01-05 T1/T2 | 4 | atomic writer/projection/query | exact `ingest_rechecks_ignore_in_transaction`, `stale_generation_does_not_advance_revision`, projection order, and one-read-transaction tests | planned |
| 01-WS-GREEN | 01-06 T1/T2 | 5 | source→SQLite→API + startup ordering | exact `api::tests::catalog_dto_is_atomic_and_safe`, `app::tests::startup_serves_before_scan_completion`, `catalog_api_source_to_sqlite_snapshot_is_safe`, `delete_keeps_codex_source_unchanged` | planned |
| 01-WS-UI | 01-07 T1/T2/T3 | 6 | React→API→SQLite→source | T1 `lint`; T2 `build`; T3 `scripts/smoke-e2e walking-skeleton` | planned |
| 01-CD-01 | 01-08 T1/T2 | 6 | SRC-01, D-01..D-08 | exact plain/zstd/state/title tests with `--list` guards | planned |
| 01-GEN-01 | 01-08 T3 | 6 | scan generation + startup partial snapshot | exact `generation_rescan_waits_for_next_full_generation` and `startup_api_returns_progress_and_partial_sessions_before_scan_finishes` | planned |
| 01-SNAP-01 | 01-09 T1/T2/T3 | 7 | atomic state/sessions/revision | four exact deterministic snapshot/runtime tests using the 01-05 injectable pre-commit barrier | planned |
| 01-UI-01 | 01-10 T1..T3 | 8 | D-01/D-02/D-05..D-08 | `lint`, task build, then post-final-TSX `build` + `scripts/smoke-e2e frontend-behavior` including Vite SSR/ReactDOMServer composition checks, under 30 seconds | planned |
| 01-PR-01 | 01-11 T1/T2 | 8 | PRIV-01 | `--list` guards plus exact security sentinel, multi-sink canary, and invalid-request GREEN executions | planned |
| 01-LB-01 | 01-11 T3 | 8 | PRIV-02, D-13..D-16 | three exact `port_*` tests with `--list` guards | planned |
| 01-RM-RED | 01-12 T1 | 9 | HIST-03, D-09..D-12 | exact management names; first RED only with `EXPECTED_MISSING_RECORD_MANAGEMENT` | planned |
| 01-RM-STALE | 01-12 T2 | 9 | delete/clear stale ingest | exact delete and clear stale-ingest tests | planned |
| 01-RM-GEN | 01-12 T3 | 9 | restore during active scan | exact next-generation restore and source-immutable tests | planned |
| 01-UI-02 | 01-13 T1..T3 | 10 | D-09..D-12 | frontend targeted gates + post-final-TSX build + render-level `management` + `list`/dry-run `all` dispatch checks | planned |

## Concurrency Proof Matrix

| Scenario | Required interleaving | Observable proof | Owner |
|---|---|---|---|
| Startup serve before scan completion | Commit non-terminal snapshot, start listener/API, emit first candidate/progress, pause adapter before terminal | While barrier is held, `/api/v1/catalog` returns non-terminal progress and partial sessions; browser readiness never awaits full generation | 01-06 / 01-08 |
| Terminal catalog commit | Inject the 01-05 `PreCommitBarrier`, hold writer transaction after session + terminal scan state + next revision are written but before commit; read before and after release | Every `/api/v1/catalog` envelope is wholly old or wholly new, never mixed | 01-05 / 01-09 |
| Stale ingest after delete/clear | Produce safe ingest before management commit, process it after ignore marker commits | Writer transaction rechecks ignore and leaves catalog/facts/revision unchanged | 01-12 |
| Restore during active generation | Pause generation `g`, commit restore and request rescan, finish `g`, then run `g+1` | Restore response remains pending through `g` and succeeds only after `g+1` terminal commit contains the record | 01-12 |

## Privacy Canary Matrix

| Canary | Required sinks with zero match | Planned owner |
|---|---|---|
| Short prompt under 120 chars | SafeTitle, safe payload, logs, DB/WAL, API | 01-03, 01-04, 01-08, 01-11 |
| Long prompt | queue, logs, DB/WAL, API | 01-11 |
| Reasoning/code/diff/command args/tool output | queue, logs, DB/WAL, API | 01-11 |
| Full source UUID | logs, diagnostics and browser DTO only; explicitly allowed in typed internal event/storage | 01-03, 01-04, 01-06, 01-11 |

## Wave 0 Resolution

不存在可在脚手架之前创建的独立 Wave 0。所有验证 owner 均先于对应 GREEN behavior 或与单元 TDD 同文件建立：

- `backend/tests/support/mod.rs`, `backend/tests/walking_skeleton.rs`, `scripts/smoke-e2e` — 01-03。
- `backend/tests/catalog_discovery.rs` — 01-08 Task 1。
- `backend/tests/catalog_snapshot.rs` — 01-09 Task 1。
- `backend/tests/privacy_boundary.rs` — 01-11 Task 1；`backend/tests/loopback_server.rs` — 01-11 Task 3。
- `backend/tests/record_management.rs` — 01-12 Task 1。
- frontend 不增加测试框架；使用 scaffold lint/build、Vite SSR + ReactDOMServer render-level checks、framework-free `frontend-behavior` controller scenario、两个 full-stack smoke scenarios 与 end-of-phase browser checks。

`wave_0_complete: true` 表示验证 owner 已映射；不表示测试已执行。

## End-of-Phase Human Checks

| Behavior | Requirement | Steps |
|---|---|---|
| 扫描增量与终态 | D-05/D-07/D-08 | 使用受控合成目录启动；在 adapter barrier 保持期间确认进度与 partial session 已出现，释放后 polling 停止；依次触发四类 terminal fixture 并核对对应文案。 |
| 单删确认 | D-09/D-10 | 打开记录，先 cancel 再 confirm；核对标题+短 ID、列表更新、重扫后仍隐藏、Codex 源历史未变。 |
| 清空和恢复 | D-11/D-12 | 错误文本不可提交；精确输入“清空”后重扫仍空；在进行中的扫描期间恢复一条，响应后仅该条出现。 |
| 动态端口与浏览器 | D-13/D-16 | 占用 4767 后运行 `scripts/run-local`，浏览器打开实际下一个 `127.0.0.1` 端口。 |

## Validation Sign-Off

- [x] 每个 task 的定向 automated verification 预期低于 30 秒。
- [x] 约 90 秒 full suite 仅用于最终 Phase gate。
- [x] walking skeleton GREEN 实际执行 source→SQLite→API，不使用 `--no-run` 代替行为验证。
- [x] startup barrier 与 `frontend-behavior` 在全量扫描结束前证明 progress/partial visibility，并证明 terminal 后停止 polling。
- [x] atomic snapshot、stale ingest 与 mid-scan restore 均有确定性交错验证。
- [x] `scripts/smoke-e2e all` 由 01-13 实现，顺序 dispatch `walking-skeleton`、`frontend-behavior`、`management`；task gate 只检查 list/dry-run，phase gate 才执行 all。
- [x] 短 prompt、完整 source identity、动态端口与 source immutability 有专项验证。

**Approval:** planned; execution evidence pending
