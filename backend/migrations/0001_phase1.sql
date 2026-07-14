CREATE TABLE normalized_events (
    idempotency_key TEXT PRIMARY KEY NOT NULL,
    record_id TEXT NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version = 1),
    source_kind TEXT NOT NULL CHECK (source_kind = 'codex_desktop'),
    event_kind TEXT NOT NULL CHECK (event_kind = 'session_observed'),
    source_session_id TEXT NOT NULL,
    source_revision INTEGER NOT NULL CHECK (source_revision >= 0),
    occurred_at_ms INTEGER NOT NULL,
    observed_at_ms INTEGER NOT NULL,
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    explicit_title TEXT,
    safe_payload TEXT NOT NULL,
    UNIQUE (source_kind, source_session_id, event_kind, source_revision)
);

CREATE TABLE session_catalog (
    record_id TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT NOT NULL UNIQUE,
    source_revision INTEGER NOT NULL CHECK (source_revision >= 0),
    short_id TEXT NOT NULL,
    explicit_title TEXT,
    display_title TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    revision INTEGER NOT NULL CHECK (revision >= 0)
);

CREATE TABLE ignored_sessions (
    ignored_id TEXT PRIMARY KEY NOT NULL,
    source_session_id TEXT NOT NULL UNIQUE,
    short_id TEXT NOT NULL,
    ignored_at_ms INTEGER NOT NULL
);

CREATE TABLE app_state (
    singleton_id INTEGER PRIMARY KEY NOT NULL CHECK (singleton_id = 1),
    projection_version INTEGER NOT NULL CHECK (projection_version >= 1),
    revision INTEGER NOT NULL CHECK (revision >= 0),
    accepted_generation INTEGER NOT NULL CHECK (accepted_generation >= 0),
    completed_generation INTEGER NOT NULL CHECK (completed_generation >= 0),
    generation_fence INTEGER NOT NULL CHECK (generation_fence >= 0),
    scan_state TEXT NOT NULL CHECK (
        scan_state IN (
            'resolving',
            'enumerating',
            'scanning',
            'complete',
            'missing_directory',
            'no_sessions',
            'permission_denied',
            'incompatible_format'
        )
    ),
    scan_generation INTEGER NOT NULL CHECK (scan_generation >= 0),
    scan_examined INTEGER NOT NULL CHECK (scan_examined >= 0),
    scan_discovered INTEGER NOT NULL CHECK (scan_discovered >= 0)
);

INSERT INTO app_state (
    singleton_id,
    projection_version,
    revision,
    accepted_generation,
    completed_generation,
    generation_fence,
    scan_state,
    scan_generation,
    scan_examined,
    scan_discovered
) VALUES (1, 1, 0, 0, 0, 0, 'resolving', 0, 0, 0);
