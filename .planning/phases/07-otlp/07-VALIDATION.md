---
phase: 7
slug: otlp
status: draft
nyquist_compliant: true
wave_0_complete: true
created: 2026-07-15
---

# Phase 7 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in tests、Tokio integration tests、Oxlint、TypeScript/Vite build |
| **Config file** | `backend/Cargo.toml`、`frontend/package.json` |
| **Quick run command** | `cargo check --locked --manifest-path backend/Cargo.toml --all-targets && npm --prefix frontend run lint` |
| **Full suite command** | `cargo fmt --manifest-path backend/Cargo.toml --all -- --check && cargo clippy --locked --manifest-path backend/Cargo.toml --all-targets -- -D warnings && cargo test --locked --manifest-path backend/Cargo.toml --all-targets && npm --prefix frontend run lint && npm --prefix frontend run build && node scripts/browser-smoke.mjs && scripts/smoke-e2e all` |
| **Estimated runtime** | ~120 seconds |

## Sampling Rate

- **After every task:** Run the quick command or the frontend lint/build commands for frontend-only work.
- **After every plan wave:** Run the full suite.
- **Before `$gsd-verify-work`:** Full suite and real loopback acceptance must be green.
- **Max feedback latency:** 120 seconds.

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 07-01-01 | 01 | 1 | SRC-03, SRC-05, PRIV-01, PRIV-02 | T-07-01, T-07-02, T-07-03 | 新事件名无损持久化、历史 NULL 保留、正文不落库且关联边界不变 | migration + existing tests | temporary SQLite pre/post inspection + unchanged OTLP tests | ✅ | ⬜ pending |
| 07-01-02 | 01 | 1 | ANLY-02, ANLY-03, LIVE-04 | T-07-04 | exact 区间由完成点回推且互斥 | authorized existing assertion + runtime inspection | targeted cargo command + API/SQLite comparison | ✅ | ⬜ pending |
| 07-02-01 | 02 | 2 | SRC-04, ANLY-06, PRIV-01 | T-07-05, T-07-06, T-07-08 | 传输活跃与兼容证据状态分离、非小写 success 保持 NULL 且只暴露聚合 | existing tests + runtime smoke | targeted cargo command + isolated camelCase unknown/success POST + SQLite inspection | ✅ | ⬜ pending |
| 07-02-02 | 02 | 2 | SRC-04, LIVE-04 | T-07-06 | UI 不从传输计数推导兼容状态 | lint + build | frontend lint/build | ✅ | ⬜ pending |
| 07-02-03 | 02 | 2 | SRC-03, SRC-05, LIVE-04, PRIV-02 | T-07-07 | 真实 exporter 产生 API/tool exact 且不污染其他 Session | runtime checkpoint | status API + analysis API + SQLite inspection | ✅ | ⬜ pending |

## Wave 0 Requirements

Existing infrastructure covers all phase requirements; no new test files or dependencies are required.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| 当前 Codex Desktop exporter 的真实事件闭环 | SRC-03, SRC-04, LIVE-04 | 依赖正在运行的外部 Desktop exporter | 重启新 backend，触发一次模型请求和工具调用，检查 `/api/v1/otlp`、SQLite evidence 与所选 session analysis |

## Validation Sign-Off

- [x] All tasks have automated verification or an explicit runtime smoke.
- [x] Sampling continuity has no gap of three tasks.
- [x] Wave 0 has no missing dependencies.
- [x] No watch-mode flags are used.
- [x] Feedback latency target is under 120 seconds.
- [x] `nyquist_compliant: true` is set.

**Approval:** pending
