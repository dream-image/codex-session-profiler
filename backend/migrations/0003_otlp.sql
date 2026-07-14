CREATE TABLE otlp_evidence (
    fingerprint TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT,
    conversation_id TEXT,
    turn_id TEXT,
    item_id TEXT,
    call_id TEXT,
    event_name TEXT NOT NULL CHECK (event_name IN (
        'codex.api_request',
        'codex.tool_result',
        'codex.tool_call',
        'codex.turn',
        'codex.stream',
        'codex.reasoning'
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

CREATE INDEX otlp_evidence_session
    ON otlp_evidence (source_session_id, observed_at_ms, fingerprint);

CREATE INDEX otlp_evidence_record
    ON otlp_evidence (record_id, observed_at_ms, fingerprint);
