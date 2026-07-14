---
phase: 3
slug: otlp
---

# Phase 3 Research

- Use the approved `opentelemetry-proto 0.32.0` and `prost 0.14.4` versions from `research/STACK.md`.
- Decode `ExportLogsServiceRequest` from `opentelemetry_proto::tonic::collector::logs::v1`; JSON support uses the same generated DTOs and does not create a second event model.
- OTLP is an asynchronous batch source. Receiver acknowledgement, duplicate delivery, late records, and bounded body size are part of the contract.
- The existing single-writer and revision boundary remains the only persistence path. The receiver hands safe evidence commands to the writer and never writes SQLite directly.
- Existing rollout session identity and lifecycle fields are the only correlation inputs. Time proximity alone cannot match an OTLP record to a session.
