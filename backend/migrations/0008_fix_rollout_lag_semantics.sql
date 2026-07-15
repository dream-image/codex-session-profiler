UPDATE rollout_source_health
SET lag_ms = 0
WHERE lag_kind = 'reliable';

UPDATE rollout_source_observations
SET lag_ms = 0
WHERE lag_kind = 'reliable';
