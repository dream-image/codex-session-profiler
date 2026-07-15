---
phase: 6
source: inline
---

# Phase 6 Research

## Existing implementation

- `backend/src/api/handlers.rs` currently checks `x-codex-profiler-token` inside `/v1/logs`; that token is generated for browser mutations and is not part of the Codex exporter configuration.
- `backend/src/api/security.rs` already exempts `/v1/logs` from browser Origin/token mutation checks while still enforcing the bound Host.
- `backend/src/otlp.rs` already bounds protobuf/JSON input and projects safe evidence, but its event/attribute mapping is narrower than the current Codex telemetry shape.
- `backend/src/analysis.rs` already treats matched OTLP durations as exact and maps API requests/tool results into the analysis stages.
- `frontend/src/components/CatalogStatus.tsx` currently exposes only a toggle and counters; it does not expose the exporter endpoint or configuration handoff.
- `frontend/src/components/SessionAnalysisPanel.tsx` already renders source and evidence for a selected segment. The selected panel must remain directly below the selected card in `SessionList`.

## External contract

Codex telemetry is opt-in through the user-level `~/.codex/config.toml` `[otel]` table. The supported OTLP HTTP exporter accepts an endpoint, binary protocol, optional headers, and `log_user_prompt = false`; export is asynchronous and requires restarting Codex after configuration changes. The documented events include `codex.api_request`, `codex.sse_event`, and `codex.tool_result`, with duration metadata on API/tool events.

Source: [Codex advanced configuration](https://developers.openai.com/codex/config-advanced)

## Planning conclusion

The smallest safe closure is to remove the unreachable browser token requirement from the loopback-only ingestion route, expose the concrete endpoint/config handoff, and align the allowlist with the real event attributes. No profiler mutation credential is copied into Codex configuration.
