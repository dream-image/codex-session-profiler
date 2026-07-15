ALTER TABLE rollout_cursors ADD COLUMN complete INTEGER NOT NULL DEFAULT 0 CHECK (complete IN (0, 1));

DELETE FROM normalized_events;
DELETE FROM session_catalog;
DELETE FROM ignored_sessions;
DELETE FROM otlp_evidence;
DELETE FROM rollout_cursors;
DELETE FROM rollout_source_health;
DELETE FROM rollout_source_observations;

UPDATE app_state
SET revision = 0,
    accepted_generation = 0,
    completed_generation = 0,
    generation_fence = 0,
    scan_state = 'resolving',
    scan_generation = 0,
    scan_examined = 0,
    scan_discovered = 0
WHERE singleton_id = 1;

DROP TABLE IF EXISTS rollout_warnings;
