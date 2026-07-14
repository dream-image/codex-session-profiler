---
phase: 02
slug: rollout
status: planned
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

- **After every task commit:** Run the task command below, then `cargo test --manifest-path backend/Cargo.toml rollout -q` for backend tasks.
- **After every plan wave:** Run `cargo test --manifest-path backend/Cargo.toml --all-targets` and the frontend build after Plan 08–10.
- **Before `$gsd-verify-work`:** Run the full backend suite, frontend lint/build, `scripts/smoke-e2e all`, and the manual macOS source check.
- **Max feedback latency:** 60 seconds

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Test Type | Automated Command | Status |
|---------|------|------|-------------|-----------|-------------------|--------|
| 02-01-01 | 01 | 0 | SRC-02, HIST-02 | TDD RED/integration | `set +e; overall=0; count_matches() { local value="$1"; local pattern="$2"; local count; count=$(printf '%s\n' "$value" | rg -c -- "$pattern"); local rg_status=$?; if test "$rg_status" -eq 1; then printf '0'; return 0; fi; if test "$rg_status" -ne 0; then return "$rg_status"; fi; printf '%s' "$count"; }; for spec in 'rollout_tail_complete_line|RED_EXPECTED_ROLLOUT_TAIL' 'rollout_restart_dedup|RED_EXPECTED_ROLLOUT_RESTART_DEDUP'; do test_name=${spec%%|*}; marker=${spec#*|}; output=$(cargo test --manifest-path backend/Cargo.toml "$test_name" -- --exact 2>&amp;1); status=$?; target=$(count_matches "$output" "^test $test_name \.\.\. FAILED$"); target_status=$?; markers=$(count_matches "$output" "$marker"); markers_status=$?; assertions=$(count_matches "$output" 'assertion failed'); assertions_status=$?; panics=$(count_matches "$output" 'panicked at'); panics_status=$?; if test "$target_status" -ne 0; then overall=1; fi; if test "$markers_status" -ne 0; then overall=1; fi; if test "$assertions_status" -ne 0; then overall=1; fi; if test "$panics_status" -ne 0; then overall=1; fi; test "$status" -ne 0 || overall=1; test "$target" -eq 1 || overall=1; test "$markers" -eq 1 || overall=1; test "$assertions" -eq 1 || overall=1; test "$panics" -eq 1 || overall=1; printf '%s\n' "$output" | rg -q -- 'could not compile|error\[E[0-9]+\]|called `Result::unwrap`|called `Option::unwrap`|unreachable|PROMPT_CANARY|TOOL_OUTPUT_CANARY|rollout-path|physical-file|cursor-value|raw-payload'; forbidden_status=$?; if test "$forbidden_status" -eq 0; then overall=1; elif test "$forbidden_status" -ne 1; then overall=1; fi; done; exit "$overall"` | ⬜ red contract pending |
| 02-02-01 | 02 | 1 | SRC-02, HIST-02 | migration/writer focused integration | `cargo fmt --manifest-path backend/Cargo.toml --all -- --check && cargo test --manifest-path backend/Cargo.toml rollout_schema_constraints -- --exact && cargo test --manifest-path backend/Cargo.toml rollout_writer_atomicity -- --exact && cargo check --manifest-path backend/Cargo.toml --all-targets` | ⬜ pending |
| 02-03-01 | 03 | 2 | SRC-02, HIST-02 | real seam integration | `cargo test --manifest-path backend/Cargo.toml rollout_tail_complete_line -- --exact && cargo test --manifest-path backend/Cargo.toml rollout_real_tail_writer_connection -- --exact` | ⬜ pending |
| 02-04-01 | 04 | 3 | SRC-02, HIST-02 | watcher/reconcile integration | `cargo test --manifest-path backend/Cargo.toml rollout_watcher_callback_wake_only -- --exact && cargo test --manifest-path backend/Cargo.toml rollout_watcher_reconcile_lifecycle -- --exact && cargo check --manifest-path backend/Cargo.toml --all-targets && cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings` | ⬜ pending |
| 02-05-01 | 05 | 4 | HIST-02 | archive/recovery integration and active/archive overlap fixture | `cargo test --manifest-path backend/Cargo.toml rollout_restart_dedup -- --exact && cargo test --manifest-path backend/Cargo.toml rollout_archive_overlap -- --exact` | ⬜ pending |
| 02-06-01 | 06 | 5 | SRC-02, ANLY-06, HIST-02 | recovery fixture integration | `cargo test --manifest-path backend/Cargo.toml rollout_restart_dedup -- --exact` | ⬜ pending |
| 02-07-01 | 07 | 6 | SRC-04, ANLY-06 | compile/domain | `cargo fmt --manifest-path backend/Cargo.toml --all -- --check && cargo check --manifest-path backend/Cargo.toml --all-targets` | ⬜ pending |
| 02-07-02 | 07 | 6 | SRC-04, ANLY-06 | schema/projection/fault-injection integration | `cargo test --manifest-path backend/Cargo.toml source_health_snapshot -- --exact` | ⬜ pending |
| 02-07-03 | 07 | 6 | SRC-04, ANLY-06 | API/privacy integration | `cargo test --manifest-path backend/Cargo.toml source_health_snapshot -- --exact && cargo test --manifest-path backend/Cargo.toml rollout_warning_privacy -- --exact` | ⬜ pending |
| 02-08-01 | 08 | 7 | LIVE-01, SRC-04 | frontend lint/build | `npm --prefix frontend run lint && npm --prefix frontend run build` | ⬜ pending |
| 02-09-01 | 09 | 8 | LIVE-01, SRC-04, ANLY-06 | frontend wiring/lint/build/local copy | `npm --prefix frontend run lint && npm --prefix frontend run build && rg -F 'selectedRecordId' frontend/src/App.tsx frontend/src/components/SessionList.tsx frontend/src/components/SessionCard.tsx frontend/src/hooks/useSessionCatalog.ts && rg -F 'onSelect' frontend/src/App.tsx frontend/src/components/SessionList.tsx frontend/src/components/SessionCard.tsx && rg -F '本地运行' frontend/src/App.tsx && rg -F '数据保留在本机' frontend/src/App.tsx && rg -F '默认不存储提示词与工具输出正文。' frontend/src/App.tsx && rg -F 'CODEX_HOME' frontend/src/components/CatalogStatus.tsx` | ⬜ pending |
| 02-10-01 | 10 | 9 | LIVE-01, SRC-04, ANLY-06 | real browser/loopback smoke | `npm --prefix frontend run lint && npm --prefix frontend run build && node --input-type=module -e "import assert from 'node:assert/strict'; import('node:http'); import('node:child_process'); import('node:net'); import('node:crypto'); assert.equal(process.versions.node, '20.20.2');" && node scripts/browser-smoke.mjs && scripts/smoke-e2e all` | ⬜ pending |

## Wave 0 Requirements

- [ ] Plan 02-01 creates the shared `RolloutEventSource`/`RolloutCommitSink` production seam plus redacted active JSONL, partial-line, restart, and privacy-canary fixtures; both named RED tests must compile and fail by assertion.
- [ ] Plan 02-03 replaces the fake ports with `JsonlRolloutTailer` and `StoreHandleRolloutWriter`; Plan 02-05 connects archive replay to the same writer seam before the named tests turn green.
- [ ] Plan 02-06 extends the same harness with malformed/unknown/schema-drift, lifecycle status, truncate/replacement/rename, zstd, and active-to-archive overlap fixtures.
- [ ] Plan 02-07 creates the source-health contract fixture for lag `unknown`, warning counts, partial, and offline.
- [ ] Plan 02-04 creates executable watcher/reconcile integration coverage for callback wake-only behavior, dropped and duplicate notifications, rename/remove/truncate, and periodic recovery before its compile gates pass.
- [ ] Plan 02-10 provides a real DOM/browser event path for stable `recordId` selection and last-snapshot retention; SSR rendering, lint, and build are not accepted as event evidence.
- [ ] Plans 02-03, 02-04, 02-09, and 02-10 preserve exact local-only/privacy copy and verify loopback binding plus sensitive-response exclusion while allowing the existing resolved `CODEX_HOME` display.
- [ ] Plans 02-07–02-10 assert the fixed delay warning identifiers `clock_anomaly`, `source_unreadable`, and `source_missing` and their exact `采集延迟：unknown（...）` copy; this remains pending execution evidence.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|-----------|-------------------|
| Real Codex Desktop rollout compatibility | SRC-02, SRC-04, HIST-02 | Installed Desktop fixture schema and macOS sleep/rename behavior are not guaranteed by repository fixtures | Run the built profiler against a redacted fixture derived from the target Desktop build; append, rotate, compress, sleep/wake, restart, and confirm no duplicate facts, correct health transitions, and no sensitive正文. |

## Source Coverage Audit

| Source | Item | Plan | Status |
|--------|------|------|--------|
| GOAL | Multiple-session near-real-time observation with source health and completeness | 02-03, 02-07, 02-08, 02-09, 02-10 | COVERED |
| REQ | SRC-02 | 02-01, 02-03, 02-04, 02-06 | COVERED |
| REQ | SRC-04 | 02-07, 02-08, 02-09, 02-10 | COVERED |
| REQ | ANLY-06 | 02-06, 02-07, 02-09, 02-10 | COVERED |
| REQ | LIVE-01 | 02-08, 02-09, 02-10 | COVERED |
| REQ | HIST-02 | 02-01, 02-02, 02-03, 02-04, 02-05, 02-06 | COVERED |
| RESEARCH | bounded active tail, complete-line cursor, replacement/truncate recovery | 02-03, 02-06 | COVERED |
| RESEARCH | notify wake-up plus periodic reconcile | 02-04 | COVERED |
| RESEARCH | zstd sequential replay and active/archive deduplication | 02-05, 02-06 | COVERED |
| RESEARCH | backend health precedence, lag unknown, structured warnings | 02-07 | COVERED |
| RESEARCH | DTO-only polling, recordId selection, browser smoke | 02-08, 02-09, 02-10 | COVERED |
| CONTEXT | D-01–D-09 rollout parsing, privacy, cursor, identity, replay | 02-01–02-06 | COVERED |
| CONTEXT | D-10–D-13 backend health and lag semantics | 02-07 | COVERED |
| CONTEXT | D-14–D-16 selection, polling, and failure retention | 02-08–02-10 | COVERED |

## Validation Sign-Off

- [x] Every actual plan task has an explicit automated command.
- [x] Sampling continuity has no 3 consecutive tasks without automated verification.
- [x] The validation matrix includes frontend smoke and the Wave 0 red-test/harness dependency.
- [x] No watch-mode flags.
- [x] Feedback latency is designed to stay below 60 seconds.
- [ ] Wave 0 fixture and harness artifacts exist and pass.
- [ ] `nyquist_compliant: true` can be set after execution evidence is recorded.

**Approval:** pending execution
