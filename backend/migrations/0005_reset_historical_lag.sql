UPDATE rollout_source_health
SET lag_kind = 'reliable',
    lag_ms = 0,
    lag_reason = NULL;
