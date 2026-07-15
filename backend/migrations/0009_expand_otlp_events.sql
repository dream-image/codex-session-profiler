ALTER TABLE otlp_evidence RENAME TO otlp_evidence_phase7;

CREATE TABLE otlp_evidence (
    fingerprint TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT,
    conversation_id TEXT,
    turn_id TEXT,
    item_id TEXT,
    call_id TEXT,
    event_name TEXT NOT NULL CHECK (event_name IN (
        'codex.api_request',
        'codex.websocket_request',
        'codex.sse_event',
        'codex.tool_result'
    )),
    tool_kind TEXT,
    status TEXT,
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    occurred_at_ms INTEGER NOT NULL,
    observed_at_ms INTEGER NOT NULL,
    match_state TEXT NOT NULL CHECK (match_state IN ('matched', 'unmatched', 'ambiguous')),
    record_id TEXT,
    received_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK (source_session_id IS NOT NULL OR turn_id IS NOT NULL OR item_id IS NOT NULL OR call_id IS NOT NULL),
    CHECK ((match_state = 'matched' AND record_id IS NOT NULL) OR (match_state <> 'matched'))
);

INSERT INTO otlp_evidence (
    fingerprint,
    source_session_id,
    conversation_id,
    turn_id,
    item_id,
    call_id,
    event_name,
    tool_kind,
    status,
    duration_ms,
    occurred_at_ms,
    observed_at_ms,
    match_state,
    record_id,
    received_at_ms,
    updated_at_ms
)
SELECT
    fingerprint,
    source_session_id,
    conversation_id,
    turn_id,
    item_id,
    call_id,
    event_name,
    tool_kind,
    status,
    duration_ms,
    occurred_at_ms,
    observed_at_ms,
    match_state,
    record_id,
    received_at_ms,
    updated_at_ms
FROM otlp_evidence_phase7;

DROP TABLE otlp_evidence_phase7;

CREATE INDEX otlp_evidence_session
    ON otlp_evidence (source_session_id, observed_at_ms, fingerprint);

CREATE INDEX otlp_evidence_record
    ON otlp_evidence (record_id, observed_at_ms, fingerprint);
