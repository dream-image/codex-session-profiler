---
phase: 05-timeline
status: ready
---

# Phase 5 Context

- Selected sessions use the committed analysis endpoint as the history source; no raw rollout or OTLP payload reaches React.
- Timeline supports live refresh, follow/pause, zoom, and a bounded visible range while preserving the full session summary.
- Each segment keeps stage, start/end, duration, evidence, and source labels from the backend projection.
- History is reopened by selecting an existing catalog record after restart; no browser persistence of sensitive content is added.
