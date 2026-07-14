ALTER TABLE normalized_events RENAME TO normalized_events_phase1;
ALTER TABLE session_catalog RENAME TO session_catalog_phase1;

CREATE TABLE normalized_events (
    idempotency_key TEXT PRIMARY KEY NOT NULL,
    record_id TEXT NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version = 1),
    source_kind TEXT NOT NULL CHECK (source_kind = 'codex_desktop'),
    event_kind TEXT NOT NULL CHECK (event_kind IN (
        'session_observed',
        'turn_started',
        'turn_completed',
        'item_started',
        'item_completed'
    )),
    source_session_id TEXT NOT NULL,
    source_revision TEXT NOT NULL CHECK (
        length(source_revision) BETWEEN 4 AND 64
        AND substr(source_revision, 1, 3) IN ('o1:', 'l1:')
        AND substr(source_revision, 4) GLOB '[1-9]*'
        AND substr(source_revision, 4) NOT GLOB '*[^0-9]*'
    ),
    occurred_at_ms INTEGER NOT NULL,
    observed_at_ms INTEGER NOT NULL,
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    explicit_title TEXT,
    safe_payload TEXT NOT NULL,
    lifecycle_kind TEXT NOT NULL DEFAULT 'session' CHECK (lifecycle_kind IN ('session', 'turn', 'item')),
    lifecycle_id TEXT,
    turn_id TEXT,
    item_id TEXT,
    item_kind TEXT,
    status TEXT,
    tool_kind TEXT,
    CHECK (lifecycle_id IS NULL OR (
        length(lifecycle_id) BETWEEN 1 AND 128
        AND lifecycle_id NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    CHECK (turn_id IS NULL OR (
        length(turn_id) BETWEEN 1 AND 128
        AND turn_id NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    CHECK (item_id IS NULL OR (
        length(item_id) BETWEEN 1 AND 128
        AND item_id NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    CHECK (item_kind IS NULL OR (
        length(item_kind) BETWEEN 1 AND 64
        AND item_kind NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    CHECK (status IS NULL OR (
        length(status) BETWEEN 1 AND 64
        AND status NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    CHECK (tool_kind IS NULL OR (
        length(tool_kind) BETWEEN 1 AND 64
        AND tool_kind NOT GLOB '*[^A-Za-z0-9_.-]*'
    )),
    UNIQUE (source_kind, source_session_id, event_kind, source_revision)
);

INSERT INTO normalized_events (
    idempotency_key,
    record_id,
    schema_version,
    source_kind,
    event_kind,
    source_session_id,
    source_revision,
    occurred_at_ms,
    observed_at_ms,
    archived,
    explicit_title,
    safe_payload,
    lifecycle_kind,
    lifecycle_id,
    turn_id,
    item_id,
    item_kind,
    status,
    tool_kind
)
SELECT
    'codex_desktop:' || source_session_id || ':' || event_kind || ':o1:' || CAST(MAX(source_revision, 1) AS TEXT),
    record_id,
    schema_version,
    source_kind,
    event_kind,
    source_session_id,
    'o1:' || CAST(MAX(source_revision, 1) AS TEXT),
    occurred_at_ms,
    observed_at_ms,
    archived,
    explicit_title,
    safe_payload,
    'session',
    NULL,
    NULL,
    NULL,
    NULL,
    NULL,
    NULL
FROM normalized_events_phase1;

CREATE TABLE session_catalog (
    record_id TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT NOT NULL UNIQUE,
    source_revision TEXT NOT NULL CHECK (
        length(source_revision) BETWEEN 4 AND 64
        AND substr(source_revision, 1, 3) IN ('o1:', 'l1:')
        AND substr(source_revision, 4) GLOB '[1-9]*'
        AND substr(source_revision, 4) NOT GLOB '*[^0-9]*'
    ),
    short_id TEXT NOT NULL,
    explicit_title TEXT,
    display_title TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    revision INTEGER NOT NULL CHECK (revision >= 0)
);

INSERT INTO session_catalog (
    record_id,
    source_session_id,
    source_revision,
    short_id,
    explicit_title,
    display_title,
    created_at_ms,
    updated_at_ms,
    archived,
    revision
)
SELECT
    record_id,
    source_session_id,
    'o1:' || CAST(MAX(source_revision, 1) AS TEXT),
    short_id,
    explicit_title,
    display_title,
    created_at_ms,
    updated_at_ms,
    archived,
    revision
FROM session_catalog_phase1;

DROP TABLE normalized_events_phase1;
DROP TABLE session_catalog_phase1;

CREATE TABLE rollout_cursors (
    source_session_id TEXT PRIMARY KEY NOT NULL,
    source_file_key TEXT NOT NULL,
    physical_identity TEXT NOT NULL,
    byte_offset INTEGER NOT NULL CHECK (byte_offset >= 0),
    logical_line_ordinal INTEGER NOT NULL CHECK (logical_line_ordinal >= 0),
    file_size INTEGER NOT NULL CHECK (file_size >= 0),
    file_mtime_ms INTEGER NOT NULL CHECK (file_mtime_ms >= 0),
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE rollout_warnings (
    source_session_id TEXT NOT NULL,
    warning_kind TEXT NOT NULL CHECK (warning_kind IN (
        'unknown_event',
        'parse_failure',
        'cursor_rebuild',
        'clock_anomaly',
        'source_unreadable',
        'source_missing'
    )),
    warning_count INTEGER NOT NULL CHECK (warning_count >= 0),
    last_observed_at_ms INTEGER NOT NULL,
    PRIMARY KEY (source_session_id, warning_kind)
);

CREATE INDEX rollout_events_session_revision
    ON normalized_events (source_session_id, source_revision, observed_at_ms);

CREATE INDEX rollout_warnings_session
    ON rollout_warnings (source_session_id, warning_kind);

CREATE TABLE rollout_source_health (
    source_session_id TEXT PRIMARY KEY NOT NULL,
    health_status TEXT NOT NULL CHECK (health_status IN ('collecting', 'active', 'idle', 'completed', 'partial', 'offline')),
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    readable INTEGER NOT NULL CHECK (readable IN (0, 1)),
    lag_kind TEXT NOT NULL CHECK (lag_kind IN ('reliable', 'unknown')),
    lag_ms INTEGER CHECK (lag_ms IS NULL OR lag_ms >= 0),
    lag_reason TEXT CHECK (lag_reason IS NULL OR lag_reason IN ('clock_anomaly', 'source_unreadable', 'source_missing')),
    warning_count INTEGER NOT NULL CHECK (warning_count >= 0),
    unknown_event_count INTEGER NOT NULL CHECK (unknown_event_count >= 0),
    parse_failure_count INTEGER NOT NULL CHECK (parse_failure_count >= 0),
    cursor_rebuild_count INTEGER NOT NULL CHECK (cursor_rebuild_count >= 0),
    clock_anomaly_count INTEGER NOT NULL CHECK (clock_anomaly_count >= 0),
    source_unreadable_count INTEGER NOT NULL CHECK (source_unreadable_count >= 0),
    source_missing_count INTEGER NOT NULL CHECK (source_missing_count >= 0),
    partial_reason TEXT CHECK (partial_reason IS NULL OR partial_reason IN ('unknown_event', 'parse_failure', 'cursor_rebuild', 'clock_anomaly', 'source_unreadable', 'source_missing')),
    last_event_at_ms INTEGER,
    last_observed_at_ms INTEGER,
    last_committed_at_ms INTEGER,
    observation_state TEXT NOT NULL CHECK (observation_state IN ('startup', 'reconcile', 'watcher', 'unreadable', 'missing')),
    observation_sequence INTEGER NOT NULL CHECK (observation_sequence >= 0),
    CHECK ((lag_kind = 'reliable' AND lag_ms IS NOT NULL AND lag_reason IS NULL) OR (lag_kind = 'unknown' AND lag_ms IS NULL)),
    CHECK (warning_count = unknown_event_count + parse_failure_count + cursor_rebuild_count + clock_anomaly_count + source_unreadable_count + source_missing_count)
);

CREATE TABLE rollout_source_observations (
    source_session_id TEXT NOT NULL,
    observation_sequence INTEGER NOT NULL CHECK (observation_sequence > 0),
    observation_state TEXT NOT NULL CHECK (observation_state IN ('startup', 'reconcile', 'watcher', 'unreadable', 'missing')),
    successful INTEGER NOT NULL CHECK (successful IN (0, 1)),
    event_at_ms INTEGER,
    observed_at_ms INTEGER NOT NULL,
    committed_at_ms INTEGER NOT NULL,
    lag_kind TEXT NOT NULL CHECK (lag_kind IN ('reliable', 'unknown')),
    lag_ms INTEGER CHECK (lag_ms IS NULL OR lag_ms >= 0),
    lag_reason TEXT CHECK (lag_reason IS NULL OR lag_reason IN ('clock_anomaly', 'source_unreadable', 'source_missing')),
    warning_kind TEXT CHECK (warning_kind IS NULL OR warning_kind IN ('unknown_event', 'parse_failure', 'cursor_rebuild', 'clock_anomaly', 'source_unreadable', 'source_missing')),
    warning_label TEXT CHECK (warning_label IS NULL OR warning_label IN ('未知事件', '格式解析失败', '游标重建', '时钟异常', '来源不可读', '来源消失')),
    PRIMARY KEY (source_session_id, observation_sequence),
    CHECK ((lag_kind = 'reliable' AND lag_ms IS NOT NULL AND lag_reason IS NULL) OR (lag_kind = 'unknown' AND lag_ms IS NULL))
);

CREATE INDEX rollout_source_observations_session
    ON rollout_source_observations (source_session_id, observation_sequence DESC);
