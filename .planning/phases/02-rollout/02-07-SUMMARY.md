---
phase: 02-rollout
plan: "07"
subsystem: source-health
tags: [rust, sqlite, rollout, health, privacy]
requires:
  - phase: 02-rollout
    provides: rollout tail, cursor recovery, archive replay, and warning fixture boundary
provides:
  - Typed rollout source-health model and lag union
  - Atomic health, observation, cursor, fact, projection, and revision persistence
  - Allowlisted catalog and session health DTOs with privacy coverage
affects: [02-08, 02-09, 02-10]
tech-stack:
  added: []
  patterns: [typed health state, atomic health snapshot, allowlist DTO]
key-files:
  created:
    - backend/src/domain/source_health.rs
  modified:
    - backend/migrations/0002_rollout.sql
    - backend/src/store/writer.rs
    - backend/src/store/queries.rs
    - backend/src/projection/session_catalog.rs
    - backend/src/api/dto.rs
    - backend/tests/rollout.rs
requirements-completed: [SRC-04, ANLY-06]
coverage:
  - id: H1
    description: "Six source states, six fixed warning identifiers/labels, and reliable or unknown lag are represented by typed backend values."
    requirement: SRC-04
    verification:
      - kind: unit
        ref: "backend/src/domain/source_health.rs#tests::status_and_warning_contracts_are_exhaustive"
        status: pass
  - id: H2
    description: "Health, observations, facts, cursor, projection, and revision remain invisible together when health persistence fails."
    requirement: SRC-04
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#source_health_snapshot"
        status: pass
  - id: H3
    description: "Projection replay restores the same session health and API DTOs expose only structured metadata."
    requirement: ANLY-06
    verification:
      - kind: integration
        ref: "backend/tests/rollout.rs#source_health_snapshot"
        status: pass
      - kind: integration
        ref: "backend/tests/rollout.rs#rollout_warning_privacy"
        status: pass
---

# Phase 2 Plan 7: Source Health Summary

## Accomplishments

- Added exhaustive source status, warning, observation, and lag domain types.
- Added constrained health and observation tables with fixed identifiers and no raw source internals.
- Added atomic health persistence to rollout ingest and health-aware session/catalog queries.
- Added projection replay coverage, exact unknown-lag copy checks, and warning privacy assertions.
- Updated catalog contract tests for the new health envelope.

## Task Commits

1. **Task 1-3: source health model, transaction, query, and API** - `edad529` (feat)

## Verification

- `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`
- `cargo check --manifest-path backend/Cargo.toml --all-targets`
- `cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings`
- `cargo test --manifest-path backend/Cargo.toml --all-targets`

## Deviations

None.

## Next Phase Readiness

Ready for 02-08 to consume the readonly health unions and committed selection identity in the React polling layer.

---
*Phase: 02-rollout*
*Completed: 2026-07-15*
