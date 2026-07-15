use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteRow};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::analysis::{AnalysisSnapshot, OtlpAnalysisFact, RolloutAnalysisFact, build_analysis};
use crate::domain::session::{
    IgnoredId, IgnoredSessionRecord, RecordId, ScanGeneration, ScanProgress, ScanState,
    SessionRecord,
};
use crate::domain::source_health::{
    HealthStatus, Lag, LagUnknownReason, ObservationState, SourceHealth, SourceHealthParts,
    WarningCounts, WarningKind,
};
use crate::store::{StoreError, StoreReply};

#[derive(Clone, PartialEq, Eq)]
pub struct CatalogDbSnapshot {
    pub revision: u64,
    pub scan: ScanState,
    pub rollout: SourceHealth,
    pub sessions: Vec<SessionRecord>,
    pub ignored: Vec<IgnoredSessionRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtlpEvidenceRecord {
    pub event_name: String,
    pub tool_kind: Option<String>,
    pub status: Option<String>,
    pub duration_ms: Option<u64>,
    pub occurred_at_ms: i64,
    pub observed_at_ms: i64,
    pub match_state: String,
}

#[derive(Clone)]
pub struct CatalogQuery {
    pool: SqlitePool,
}

impl CatalogQuery {
    pub async fn connect(database_path: impl AsRef<Path>) -> StoreReply<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(database_path)
                    .read_only(true)
                    .foreign_keys(true)
                    .busy_timeout(Duration::from_secs(5))
                    .pragma("query_only", "ON"),
            )
            .await
            .map_err(|_| StoreError::Database)?;
        Ok(Self { pool })
    }

    pub async fn catalog_snapshot(&self) -> StoreReply<CatalogDbSnapshot> {
        let mut transaction = self.pool.begin().await.map_err(store_database_error)?;
        let state = sqlx::query(
            "SELECT revision, scan_state, scan_generation, scan_examined, scan_discovered FROM app_state WHERE singleton_id = 1",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let revision = from_storage_u64(state.try_get("revision").map_err(store_database_error)?)?;
        let generation = ScanGeneration(from_storage_u64(
            state
                .try_get("scan_generation")
                .map_err(store_database_error)?,
        )?);
        let progress = ScanProgress {
            examined: from_storage_u64(
                state
                    .try_get("scan_examined")
                    .map_err(store_database_error)?,
            )?,
            discovered: from_storage_u64(
                state
                    .try_get("scan_discovered")
                    .map_err(store_database_error)?,
            )?,
        };
        let scan = decode_scan_state(
            state
                .try_get::<String, _>("scan_state")
                .map_err(store_database_error)?,
            generation,
            progress,
        )?;

        let health_by_session = load_source_health(&mut transaction).await?;
        let rollout = aggregate_source_health(health_by_session.values());

        let session_rows = sqlx::query(
            "SELECT record_id, source_session_id, short_id, display_title, explicit_title IS NOT NULL AS has_explicit_title, created_at_ms, updated_at_ms, archived FROM session_catalog ORDER BY archived ASC, updated_at_ms DESC, record_id ASC",
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let sessions = session_rows
            .into_iter()
            .map(|row| {
                let source_session_id: String = row
                    .try_get("source_session_id")
                    .map_err(store_database_error)?;
                Ok(SessionRecord {
                    record_id: parse_record_id(
                        row.try_get("record_id").map_err(store_database_error)?,
                    )?,
                    short_id: row.try_get("short_id").map_err(store_database_error)?,
                    display_title: row.try_get("display_title").map_err(store_database_error)?,
                    has_explicit_title: row
                        .try_get("has_explicit_title")
                        .map_err(store_database_error)?,
                    created_at_ms: row.try_get("created_at_ms").map_err(store_database_error)?,
                    updated_at_ms: row.try_get("updated_at_ms").map_err(store_database_error)?,
                    archived: row.try_get("archived").map_err(store_database_error)?,
                    health: health_by_session
                        .get(&source_session_id)
                        .cloned()
                        .unwrap_or_else(SourceHealth::disabled),
                })
            })
            .collect::<StoreReply<Vec<_>>>()?;

        let ignored_rows = sqlx::query(
            "SELECT ignored_id, short_id, ignored_at_ms FROM ignored_sessions ORDER BY ignored_at_ms DESC, ignored_id ASC",
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let ignored = ignored_rows
            .into_iter()
            .map(|row| {
                Ok(IgnoredSessionRecord {
                    ignored_id: parse_ignored_id(
                        row.try_get("ignored_id").map_err(store_database_error)?,
                    )?,
                    short_id: row.try_get("short_id").map_err(store_database_error)?,
                    ignored_at_ms: row.try_get("ignored_at_ms").map_err(store_database_error)?,
                })
            })
            .collect::<StoreReply<Vec<_>>>()?;

        transaction.commit().await.map_err(store_database_error)?;
        Ok(CatalogDbSnapshot {
            revision,
            scan,
            rollout,
            sessions,
            ignored,
        })
    }

    pub async fn otlp_evidence_for_record(
        &self,
        record_id: RecordId,
    ) -> StoreReply<Vec<OtlpEvidenceRecord>> {
        let rows = sqlx::query(
            "SELECT event_name, tool_kind, status, duration_ms, occurred_at_ms, observed_at_ms, match_state FROM otlp_evidence WHERE record_id = ? ORDER BY observed_at_ms ASC, event_name ASC",
        )
        .bind(record_id.0.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(store_database_error)?;
        rows.into_iter()
            .map(|row| {
                Ok(OtlpEvidenceRecord {
                    event_name: row.try_get("event_name").map_err(store_database_error)?,
                    tool_kind: row.try_get("tool_kind").map_err(store_database_error)?,
                    status: row.try_get("status").map_err(store_database_error)?,
                    duration_ms: row
                        .try_get::<Option<i64>, _>("duration_ms")
                        .map_err(store_database_error)?
                        .map(from_storage_u64)
                        .transpose()?,
                    occurred_at_ms: row
                        .try_get("occurred_at_ms")
                        .map_err(store_database_error)?,
                    observed_at_ms: row
                        .try_get("observed_at_ms")
                        .map_err(store_database_error)?,
                    match_state: row.try_get("match_state").map_err(store_database_error)?,
                })
            })
            .collect()
    }

    pub async fn analysis_for_record(&self, record_id: RecordId) -> StoreReply<AnalysisSnapshot> {
        let mut transaction = self.pool.begin().await.map_err(store_database_error)?;
        let revision: i64 =
            sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
                .fetch_one(&mut *transaction)
                .await
                .map_err(store_database_error)?;
        let rollout_rows = sqlx::query(
            "SELECT event_kind, lifecycle_kind, lifecycle_id, turn_id, item_id, item_kind, occurred_at_ms, duration_ms, time_to_first_token_ms FROM normalized_events WHERE record_id = ? ORDER BY occurred_at_ms ASC, CAST(substr(source_revision, 4) AS INTEGER) ASC",
        )
        .bind(record_id.0.to_string())
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let rollout_facts = rollout_rows
            .into_iter()
            .map(|row| {
                Ok(RolloutAnalysisFact {
                    event_kind: row.try_get("event_kind").map_err(store_database_error)?,
                    lifecycle_kind: row
                        .try_get("lifecycle_kind")
                        .map_err(store_database_error)?,
                    lifecycle_id: row.try_get("lifecycle_id").map_err(store_database_error)?,
                    turn_id: row.try_get("turn_id").map_err(store_database_error)?,
                    item_id: row.try_get("item_id").map_err(store_database_error)?,
                    item_kind: row.try_get("item_kind").map_err(store_database_error)?,
                    occurred_at_ms: row
                        .try_get("occurred_at_ms")
                        .map_err(store_database_error)?,
                    duration_ms: row
                        .try_get::<Option<i64>, _>("duration_ms")
                        .map_err(store_database_error)?
                        .map(from_storage_u64)
                        .transpose()?,
                    time_to_first_token_ms: row
                        .try_get::<Option<i64>, _>("time_to_first_token_ms")
                        .map_err(store_database_error)?
                        .map(from_storage_u64)
                        .transpose()?,
                })
            })
            .collect::<StoreReply<Vec<_>>>()?;
        let otlp_rows = sqlx::query(
            "SELECT event_name, tool_kind, duration_ms, occurred_at_ms FROM otlp_evidence WHERE record_id = ? ORDER BY occurred_at_ms ASC, fingerprint ASC",
        )
        .bind(record_id.0.to_string())
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let otlp_facts = otlp_rows
            .into_iter()
            .map(|row| {
                Ok(OtlpAnalysisFact {
                    event_name: row.try_get("event_name").map_err(store_database_error)?,
                    tool_kind: row.try_get("tool_kind").map_err(store_database_error)?,
                    duration_ms: row
                        .try_get::<Option<i64>, _>("duration_ms")
                        .map_err(store_database_error)?
                        .map(from_storage_u64)
                        .transpose()?,
                    occurred_at_ms: row
                        .try_get("occurred_at_ms")
                        .map_err(store_database_error)?,
                })
            })
            .collect::<StoreReply<Vec<_>>>()?;
        let mut analysis = build_analysis(&rollout_facts, &otlp_facts);
        analysis.revision = from_storage_u64(revision)?;
        transaction.commit().await.map_err(store_database_error)?;
        Ok(analysis)
    }
}

async fn load_source_health(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
) -> StoreReply<HashMap<String, SourceHealth>> {
    let rows = sqlx::query(SOURCE_HEALTH_SELECT)
        .fetch_all(&mut **transaction)
        .await
        .map_err(store_database_error)?;
    rows.into_iter()
        .map(|row| {
            let source_session_id = row
                .try_get("source_session_id")
                .map_err(store_database_error)?;
            Ok((source_session_id, decode_source_health_row(&row)?))
        })
        .collect()
}

pub(crate) const SOURCE_HEALTH_SELECT: &str = "SELECT source_session_id, health_status, enabled, readable, lag_kind, lag_ms, lag_reason, warning_count, unknown_event_count, parse_failure_count, cursor_rebuild_count, clock_anomaly_count, source_unreadable_count, source_missing_count, partial_reason, last_event_at_ms, last_observed_at_ms, last_committed_at_ms, observation_state, observation_sequence FROM rollout_source_health";

pub(crate) fn decode_source_health_row(row: &SqliteRow) -> StoreReply<SourceHealth> {
    let counts = WarningCounts {
        unknown_event: from_storage_u64(
            row.try_get("unknown_event_count")
                .map_err(store_database_error)?,
        )?,
        parse_failure: from_storage_u64(
            row.try_get("parse_failure_count")
                .map_err(store_database_error)?,
        )?,
        cursor_rebuild: from_storage_u64(
            row.try_get("cursor_rebuild_count")
                .map_err(store_database_error)?,
        )?,
        clock_anomaly: from_storage_u64(
            row.try_get("clock_anomaly_count")
                .map_err(store_database_error)?,
        )?,
        source_unreadable: from_storage_u64(
            row.try_get("source_unreadable_count")
                .map_err(store_database_error)?,
        )?,
        source_missing: from_storage_u64(
            row.try_get("source_missing_count")
                .map_err(store_database_error)?,
        )?,
    };
    let stored_warning_count =
        from_storage_u64(row.try_get("warning_count").map_err(store_database_error)?)?;
    if counts.total() != stored_warning_count {
        return Err(StoreError::Database);
    }
    Ok(SourceHealth::from_parts(SourceHealthParts {
        status: parse_health_status(
            row.try_get::<String, _>("health_status")
                .map_err(store_database_error)?,
        )?,
        enabled: row.try_get("enabled").map_err(store_database_error)?,
        readable: row.try_get("readable").map_err(store_database_error)?,
        lag: parse_lag(
            row.try_get::<String, _>("lag_kind")
                .map_err(store_database_error)?,
            row.try_get("lag_ms").map_err(store_database_error)?,
            row.try_get("lag_reason").map_err(store_database_error)?,
        )?,
        counts,
        partial_reason: row
            .try_get::<Option<String>, _>("partial_reason")
            .map_err(store_database_error)?
            .map(parse_warning_kind)
            .transpose()?,
        last_event_at_ms: row
            .try_get("last_event_at_ms")
            .map_err(store_database_error)?,
        last_observed_at_ms: row
            .try_get("last_observed_at_ms")
            .map_err(store_database_error)?,
        last_committed_at_ms: row
            .try_get("last_committed_at_ms")
            .map_err(store_database_error)?,
        observation_state: parse_observation_state(
            row.try_get::<String, _>("observation_state")
                .map_err(store_database_error)?,
        )?,
        observation_sequence: from_storage_u64(
            row.try_get("observation_sequence")
                .map_err(store_database_error)?,
        )?,
    }))
}

fn aggregate_source_health<'a>(healths: impl Iterator<Item = &'a SourceHealth>) -> SourceHealth {
    let mut aggregate: Option<SourceHealth> = None;
    let mut lag_source: Option<&SourceHealth> = None;
    for health in healths {
        let Some(current) = aggregate.as_mut() else {
            aggregate = Some(health.clone());
            lag_source = Some(health);
            continue;
        };
        current.status = aggregate_health_status(current.status, health.status);
        current.enabled |= health.enabled;
        current.readable |= health.readable;
        current.warning_count = current.warning_count.saturating_add(health.warning_count);
        let counts = current.warning_counts().merge(health.warning_counts());
        current.warnings = crate::domain::source_health::warning_summaries(counts);
        current.partial_reason = current.partial_reason.or(health.partial_reason);
        current.last_event_at_ms = max_optional(current.last_event_at_ms, health.last_event_at_ms);
        current.last_observed_at_ms =
            max_optional(current.last_observed_at_ms, health.last_observed_at_ms);
        current.last_committed_at_ms =
            max_optional(current.last_committed_at_ms, health.last_committed_at_ms);
        if lag_source.is_none_or(|source| observation_key(health) >= observation_key(source)) {
            current.lag = health.lag;
            current.observation_state = health.observation_state;
            current.observation_sequence = health.observation_sequence;
            lag_source = Some(health);
        }
    }
    aggregate.unwrap_or_else(SourceHealth::disabled)
}

fn observation_key(health: &SourceHealth) -> (Option<i64>, Option<i64>, Option<i64>, u64) {
    (
        health.last_event_at_ms,
        health.last_observed_at_ms,
        health.last_committed_at_ms,
        health.observation_sequence,
    )
}

fn aggregate_health_status(left: HealthStatus, right: HealthStatus) -> HealthStatus {
    if left == HealthStatus::Offline {
        return right;
    }
    if right == HealthStatus::Offline {
        return left;
    }
    crate::domain::source_health::aggregate_status(left, right)
}

fn max_optional(left: Option<i64>, right: Option<i64>) -> Option<i64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn parse_health_status(value: String) -> StoreReply<HealthStatus> {
    match value.as_str() {
        "collecting" => Ok(HealthStatus::Collecting),
        "active" => Ok(HealthStatus::Active),
        "idle" => Ok(HealthStatus::Idle),
        "completed" => Ok(HealthStatus::Completed),
        "partial" => Ok(HealthStatus::Partial),
        "offline" => Ok(HealthStatus::Offline),
        _ => Err(StoreError::Database),
    }
}

fn parse_lag(kind: String, lag_ms: Option<i64>, reason: Option<String>) -> StoreReply<Lag> {
    match kind.as_str() {
        "reliable" => Ok(Lag::Reliable {
            lag_ms: from_storage_u64(lag_ms.ok_or(StoreError::Database)?)?,
        }),
        "unknown" => Ok(Lag::Unknown {
            reason: reason.map(parse_lag_reason).transpose()?,
        }),
        _ => Err(StoreError::Database),
    }
}

fn parse_lag_reason(value: String) -> StoreReply<LagUnknownReason> {
    match value.as_str() {
        "clock_anomaly" => Ok(LagUnknownReason::ClockAnomaly),
        "source_unreadable" => Ok(LagUnknownReason::SourceUnreadable),
        "source_missing" => Ok(LagUnknownReason::SourceMissing),
        _ => Err(StoreError::Database),
    }
}

fn parse_warning_kind(value: String) -> StoreReply<WarningKind> {
    match value.as_str() {
        "unknown_event" => Ok(WarningKind::UnknownEvent),
        "parse_failure" => Ok(WarningKind::ParseFailure),
        "cursor_rebuild" => Ok(WarningKind::CursorRebuild),
        "clock_anomaly" => Ok(WarningKind::ClockAnomaly),
        "source_unreadable" => Ok(WarningKind::SourceUnreadable),
        "source_missing" => Ok(WarningKind::SourceMissing),
        _ => Err(StoreError::Database),
    }
}

fn parse_observation_state(value: String) -> StoreReply<ObservationState> {
    match value.as_str() {
        "startup" => Ok(ObservationState::Startup),
        "reconcile" => Ok(ObservationState::Reconcile),
        "watcher" => Ok(ObservationState::Watcher),
        "unreadable" => Ok(ObservationState::Unreadable),
        "missing" => Ok(ObservationState::Missing),
        _ => Err(StoreError::Database),
    }
}

fn decode_scan_state(
    state: String,
    generation: ScanGeneration,
    progress: ScanProgress,
) -> StoreReply<ScanState> {
    match state.as_str() {
        "resolving" => Ok(ScanState::Resolving {
            generation,
            progress,
        }),
        "enumerating" => Ok(ScanState::Enumerating {
            generation,
            progress,
        }),
        "scanning" => Ok(ScanState::Scanning {
            generation,
            progress,
        }),
        "complete" => Ok(ScanState::Complete {
            generation,
            progress,
        }),
        "missing_directory" => Ok(ScanState::MissingDirectory {
            generation,
            progress,
        }),
        "no_sessions" => Ok(ScanState::NoSessions {
            generation,
            progress,
        }),
        "permission_denied" => Ok(ScanState::PermissionDenied {
            generation,
            progress,
        }),
        "incompatible_format" => Ok(ScanState::IncompatibleFormat {
            generation,
            progress,
        }),
        _ => Err(StoreError::Database),
    }
}

fn parse_record_id(value: String) -> StoreReply<RecordId> {
    Uuid::parse_str(&value)
        .map(RecordId)
        .map_err(|_| StoreError::Database)
}

fn parse_ignored_id(value: String) -> StoreReply<IgnoredId> {
    Uuid::parse_str(&value)
        .map(IgnoredId)
        .map_err(|_| StoreError::Database)
}

fn from_storage_u64(value: i64) -> StoreReply<u64> {
    u64::try_from(value).map_err(|_| StoreError::Database)
}

fn store_database_error(_: sqlx::Error) -> StoreError {
    StoreError::Database
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Connection, SqliteConnection};
    use tempfile::TempDir;
    use uuid::Uuid;

    use crate::domain::normalized_event::{
        EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
        SourceSessionId,
    };
    use crate::domain::session::{RecordId, ScanProgress, ScanReason, ScanState};
    use crate::privacy::SafeTitle;
    use crate::store::writer::spawn_single_writer;

    use super::CatalogQuery;

    #[tokio::test]
    async fn catalog_snapshot_uses_one_read_transaction() {
        let root = TempDir::new().unwrap();
        let database_path = root.path().join("catalog.sqlite3");
        let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
        let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
        let retained_source = source_session_id("11111111-1111-4111-8111-111111111111");
        let deleted_source = source_session_id("22222222-2222-4222-8222-222222222222");
        store
            .ingest(
                generation,
                observed_event(retained_source, 10, false, Some("Retained")),
            )
            .await
            .unwrap();
        store
            .ingest(generation, observed_event(deleted_source, 20, true, None))
            .await
            .unwrap();
        let mut setup = connect(&database_path).await;
        let deleted_record_id: String =
            sqlx::query_scalar("SELECT record_id FROM session_catalog WHERE source_session_id = ?")
                .bind(deleted_source)
                .fetch_one(&mut setup)
                .await
                .unwrap();
        store
            .delete_one(RecordId(Uuid::parse_str(&deleted_record_id).unwrap()))
            .await
            .unwrap();
        let progress = ScanProgress {
            examined: 2,
            discovered: 2,
        };
        let committed = store
            .update_scan_progress(
                generation,
                ScanState::Scanning {
                    generation,
                    progress,
                },
            )
            .await
            .unwrap();

        let query = CatalogQuery::connect(&database_path).await.unwrap();
        let snapshot = query.catalog_snapshot().await.unwrap();

        assert_eq!(snapshot.revision, committed.revision);
        assert_eq!(
            snapshot.scan,
            ScanState::Scanning {
                generation,
                progress,
            }
        );
        assert_eq!(snapshot.sessions.len(), 1);
        assert_eq!(snapshot.sessions[0].display_title, "Retained");
        assert_eq!(snapshot.ignored.len(), 1);
        assert_eq!(snapshot.ignored[0].short_id, deleted_source.short_id());
    }

    async fn connect(path: &std::path::Path) -> SqliteConnection {
        SqliteConnection::connect_with(
            &SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false),
        )
        .await
        .unwrap()
    }

    fn source_session_id(value: &str) -> SourceSessionId {
        SourceSessionId::parse(value).unwrap()
    }

    fn observed_event(
        source_session_id: SourceSessionId,
        source_revision: u64,
        archived: bool,
        explicit_title: Option<&str>,
    ) -> NormalizedEvent {
        NormalizedEvent::V1(NormalizedEventV1 {
            schema_version: NORMALIZED_EVENT_SCHEMA_V1,
            source_kind: SourceKind::CodexDesktop,
            event_kind: EventKind::SessionObserved,
            source_session_id,
            source_revision: format!("o1:{source_revision}"),
            occurred_at_ms: 1_700_000_000_000 + source_revision as i64,
            observed_at_ms: 1_700_000_000_100 + source_revision as i64,
            archived,
            safe_title: explicit_title.and_then(SafeTitle::from_session_index_thread_name),
            lifecycle_id: None,
            turn_id: None,
            item_id: None,
            item_kind: None,
            status: None,
            tool_kind: None,
            duration_ms: None,
            time_to_first_token_ms: None,
        })
    }
}
