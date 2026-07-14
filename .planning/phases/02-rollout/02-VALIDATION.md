---
phase: 02
slug: rollout
status: draft
nyquist_compliant: false
wave_0_complete: false
created: 2026-07-14
---

# Phase 02 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in test harness + Tokio tests; frontend build and browser smoke |
| **Config file** | none |
| **Quick run command** | `cargo test --manifest-path backend/Cargo.toml rollout -q` |
| **Full suite command** | `cargo test --manifest-path backend/Cargo.toml --all-targets && npm --prefix frontend run build` |
| **Estimated runtime** | ~60 seconds |

## Sampling Rate

- **After every task commit:** Run `cargo test --manifest-path backend/Cargo.toml rollout -q`
- **After every plan wave:** Run `cargo test --manifest-path backend/Cargo.toml --all-targets`
- **Before `$gsd-verify-work`:** Run the full backend suite, frontend build, and browser smoke.
- **Max feedback latency:** 60 seconds

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Test Type | Automated Command | Status |
|---------|------|------|-------------|-----------|-------------------|--------|
| 02-01-01 | 01 | 1 | SRC-02, HIST-02 | integration | `cargo test --manifest-path backend/Cargo.toml rollout_tail_complete_line -q` | ⬜ pending |
| 02-01-02 | 01 | 1 | SRC-02, HIST-02 | integration | `cargo test --manifest-path backend/Cargo.toml rollout_restart_dedup -q` | ⬜ pending |
| 02-02-01 | 02 | 2 | SRC-04, ANLY-06 | integration/API | `cargo test --manifest-path backend/Cargo.toml source_health_snapshot -q` | ⬜ pending |
| 02-02-02 | 02 | 2 | ANLY-06, PRIV-01 | integration/privacy | `cargo test --manifest-path backend/Cargo.toml rollout_warning_privacy -q` | ⬜ pending |
| 02-03-01 | 03 | 3 | LIVE-01 | build/smoke | `npm --prefix frontend run build` | ⬜ pending |

## Wave 0 Requirements

- [ ] Redacted fixtures for active JSONL, partial final line, malformed line, unknown event, lifecycle variants, terminal/interrupted state, archive `.jsonl.zst`, and active-to-archive transition.
- [ ] Cursor/reconcile harness for append, truncate, replacement, rename, and restart without touching the real Codex directory.
- [ ] Source-health DTO fixture covering lag `unknown`, warning counts, `partial`, and `offline`.
- [ ] Frontend polling/selection smoke path for stable `recordId` selection and last-snapshot retention.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|-----------|-------------------|
| Real Codex Desktop rollout compatibility | SRC-02, SRC-04, HIST-02 | Installed Desktop fixture schema and macOS sleep/rename behavior are not guaranteed by repository fixtures | Run against a redacted fixture derived from the target Desktop build; append, rotate, compress, restart, and confirm no duplicate facts or sensitive正文. |

## Validation Sign-Off

- [ ] All tasks have automated verification or Wave 0 dependencies
- [ ] Sampling continuity has no 3 consecutive tasks without automated verification
- [ ] Wave 0 covers all missing fixture references
- [ ] No watch-mode flags
- [ ] Feedback latency < 60s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
