---
phase: 1
slug: session
status: draft
nyquist_compliant: false
wave_0_complete: false
created: 2026-07-14
---

# Phase 1 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in libtest; frontend ESLint + TypeScript/Vite build |
| **Config file** | None — Wave 0 creates backend integration targets after Cargo/Vite scaffolding |
| **Quick run command** | `cargo test --manifest-path backend/Cargo.toml privacy -- --test-threads=1` |
| **Full suite command** | `cargo test --manifest-path backend/Cargo.toml && npm --prefix frontend run lint && npm --prefix frontend run build` |
| **Estimated runtime** | ~90 seconds |

## Sampling Rate

- **After every task commit:** Run the task's targeted integration command or frontend lint/build.
- **After every plan wave:** Run the full suite command.
- **Before `$gsd-verify-work`:** Full suite must be green and real Codex data must pass one read-only UAT.
- **Max feedback latency:** 90 seconds.

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 01-W0-01 | TBD | 0 | SRC-01 | T-01 / T-02 | Scanner stays under the configured root, ignores symlinks and never logs payloads | integration | `cargo test --manifest-path backend/Cargo.toml --test catalog_discovery` | ❌ W0 | ⬜ pending |
| 01-W0-02 | TBD | 0 | HIST-03 | T-07 / T-08 | Delete and clear preserve source files and atomically persist ignore markers | integration | `cargo test --manifest-path backend/Cargo.toml --test record_management` | ❌ W0 | ⬜ pending |
| 01-W0-03 | TBD | 0 | PRIV-01 | T-03 / T-08 | Canary prompt, code, command and tool-output values never reach DB, WAL, logs or API JSON | integration/security | `cargo test --manifest-path backend/Cargo.toml --test privacy_boundary -- --test-threads=1` | ❌ W0 | ⬜ pending |
| 01-W0-04 | TBD | 0 | PRIV-02 | T-05 / T-09 | Listener binds only to 127.0.0.1 and rejects invalid Host/Origin/CSRF mutation requests | integration/security | `cargo test --manifest-path backend/Cargo.toml --test loopback_server` | ❌ W0 | ⬜ pending |
| 01-W0-05 | TBD | 0 | D-05 / D-07 | Frontend builds with scanning and incremental catalog states | build | `npm --prefix frontend run lint && npm --prefix frontend run build` | ❌ W0 | ⬜ pending |

## Wave 0 Requirements

- [ ] `backend/src/lib.rs` — thin binary and testable module boundary.
- [ ] `backend/tests/fixtures/codex_home/` — synthetic fixtures without real prompt, code, command or tool-output content.
- [ ] `backend/tests/catalog_discovery.rs` — SRC-01 discovery, fallback, format and empty-state coverage.
- [ ] `backend/tests/record_management.rs` — HIST-03 delete, clear, ignore and explicit re-import coverage.
- [ ] `backend/tests/privacy_boundary.rs` — PRIV-01 canary scanning across DB, WAL, logs and API JSON.
- [ ] `backend/tests/loopback_server.rs` — PRIV-02 bind, Host, Origin and CSRF coverage.
- [ ] Backend dev dependencies: `tower`, `tempfile`.

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Single delete confirmation displays title and short ID | HIST-03 / D-09 | Final wording and focus behavior are interaction details | Open one record, delete it, verify the confirmation identity, cancel once, then confirm and verify the source rollout remains unchanged. |
| Clear-all requires the exact text `清空` and shows the affected count | HIST-03 / D-11 | Destructive confirmation interaction needs browser validation | Attempt with empty and incorrect text, then enter `清空`; verify all known records disappear and remain ignored after rescan. |
| Startup opens the browser at the actual fallback port | D-13 / D-16 | Depends on the local OS browser and port state | Occupy the default port, start the app, and verify the browser opens the next loopback port. |

## Validation Sign-Off

- [ ] All tasks have automated verification or explicit manual-only justification.
- [ ] Sampling continuity: no 3 consecutive tasks without automated verification.
- [ ] Wave 0 covers all missing references.
- [ ] No watch-mode flags.
- [ ] Feedback latency < 90 seconds.
- [ ] `nyquist_compliant: true` set in frontmatter after Wave 0 is implemented.

**Approval:** pending
