---
phase: 3
slug: otlp
status: ready
---

# Phase 3 Context

- OTLP is an opt-in loopback source. The receiver never binds a non-loopback address and remains disabled unless the user enables it through the local control surface or explicit startup configuration.
- `/v1/logs` accepts only bounded protobuf or JSON OTLP logs. The request body is decoded in memory and immediately projected to safe evidence; raw body, attributes, prompt, tool arguments, and tool output are never logged or stored.
- OTLP evidence stores exact duration and safe identity fields separately from rollout facts. Correlation is exact-first: explicit conversation/session, turn, item, or call identity is required; ambiguous and unmatched records stay unmatched.
- A late or duplicate OTLP batch is idempotent. Updating a matched evidence row advances the committed revision and only changes the affected session projection.
- Rollout remains usable when OTLP is disabled, unavailable, malformed, late, or incompatible. The UI exposes source health and match state without inferring duration or identity.

## Scope

Phase 3 does not add five-stage classification, timeline zooming, history detail, or raw telemetry inspection. Those are Phase 4 and Phase 5 responsibilities.
