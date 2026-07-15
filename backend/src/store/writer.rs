use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
use sqlx::{Connection, SqliteConnection};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::domain::normalized_event::{
    NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, SourceKind, is_valid_safe_label,
    is_valid_source_revision,
};
use crate::domain::session::{RecordId, ScanGeneration, ScanProgress, ScanReason, ScanState};
use crate::domain::source_health::{Lag, SourceHealthUpdate, WarningCounts, WarningKind};
use crate::otlp::{OtlpCommitSummary, OtlpEvidence};
use crate::projection::session_catalog::{apply_normalized_event, refresh_catalog_identity};
use crate::source::rollout_contract::RolloutCursor;
use crate::store::{
    ClearAllAck, ClearAllConflict, ClearAllPayload, ClearAllResult, CommitAck, RestoreAck,
    RestorePayload, StoreCommand, StoreError, StoreHandle, StoreReply,
};

#[doc(hidden)]
#[async_trait]
pub trait PreCommitBarrier: Send + Sync {
    async fn before_terminal_commit(&self);
}

#[derive(Default)]
pub struct NoopPreCommitBarrier;

#[async_trait]
impl PreCommitBarrier for NoopPreCommitBarrier {
    async fn before_terminal_commit(&self) {}
}

#[doc(hidden)]
#[derive(Clone)]
pub struct WriterOptions {
    pub pre_commit_barrier: Arc<dyn PreCommitBarrier>,
    pub fault: Option<WriterFault>,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterFault {
    AfterFactInsert,
    AfterHealthPersist,
}

impl Default for WriterOptions {
    fn default() -> Self {
        Self {
            pre_commit_barrier: Arc::new(NoopPreCommitBarrier),
            fault: None,
        }
    }
}

pub struct SingleWriter {
    task: JoinHandle<()>,
}

impl Drop for SingleWriter {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn spawn_single_writer(
    database_path: impl AsRef<Path>,
) -> StoreReply<(SingleWriter, StoreHandle)> {
    spawn_single_writer_with_options(database_path, WriterOptions::default()).await
}

#[doc(hidden)]
pub async fn spawn_single_writer_with_options(
    database_path: impl AsRef<Path>,
    options: WriterOptions,
) -> StoreReply<(SingleWriter, StoreHandle)> {
    let database_path = database_path.as_ref().to_path_buf();
    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&database_path)
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .journal_mode(SqliteJournalMode::Wal)
            .pragma("secure_delete", "ON"),
    )
    .await
    .map_err(|_| StoreError::Database)?;
    sqlx::migrate!()
        .run(&mut connection)
        .await
        .map_err(|_| StoreError::Database)?;
    secure_database_permissions(&database_path)?;

    let (sender, receiver) = mpsc::channel(64);
    let task = tokio::spawn(run_writer(
        connection,
        receiver,
        options.pre_commit_barrier,
        options.fault,
    ));
    Ok((SingleWriter { task }, StoreHandle { sender }))
}

async fn run_writer(
    mut connection: SqliteConnection,
    mut receiver: mpsc::Receiver<StoreCommand>,
    pre_commit_barrier: Arc<dyn PreCommitBarrier>,
    mut fault: Option<WriterFault>,
) {
    while let Some(command) = receiver.recv().await {
        match command {
            StoreCommand::BeginScan { reason, reply } => {
                let result = begin_scan(&mut connection, reason).await;
                let _ = reply.send(result);
            }
            StoreCommand::Ingest {
                generation,
                event,
                reply,
            } => {
                let result =
                    ingest(&mut connection, generation, &event, None, None, &mut fault).await;
                let _ = reply.send(result);
            }
            StoreCommand::IngestRollout {
                generation,
                event,
                cursor,
                health,
                reply,
            } => {
                let result = ingest(
                    &mut connection,
                    generation,
                    &event,
                    Some(cursor),
                    health.as_deref(),
                    &mut fault,
                )
                .await;
                let _ = reply.send(result);
            }
            StoreCommand::CommitRolloutCursor {
                generation,
                source_session_id,
                cursor,
                health,
                reply,
            } => {
                let result = commit_rollout_cursor(
                    &mut connection,
                    generation,
                    source_session_id,
                    &cursor,
                    health.as_deref(),
                )
                .await;
                let _ = reply.send(result);
            }
            StoreCommand::ReconcileRolloutSources {
                generation,
                present,
                observed_at_ms,
                reply,
            } => {
                let result = reconcile_rollout_sources(
                    &mut connection,
                    generation,
                    &present,
                    observed_at_ms,
                )
                .await;
                let _ = reply.send(result);
            }
            StoreCommand::RefreshRolloutTitles {
                generation,
                titles,
                reply,
            } => {
                let result = refresh_rollout_titles(&mut connection, generation, &titles).await;
                let _ = reply.send(result);
            }
            StoreCommand::IngestOtlp {
                evidence,
                received_at_ms,
                reply,
            } => {
                let result = ingest_otlp(&mut connection, &evidence, received_at_ms).await;
                let _ = reply.send(result);
            }
            StoreCommand::UpdateScanProgress {
                generation,
                state,
                reply,
            } => {
                let result = update_scan_progress(&mut connection, generation, &state).await;
                let _ = reply.send(result);
            }
            StoreCommand::CompleteScan {
                generation,
                state,
                reply,
            } => {
                let result = complete_scan(
                    &mut connection,
                    generation,
                    &state,
                    pre_commit_barrier.as_ref(),
                )
                .await;
                let _ = reply.send(result);
            }
            StoreCommand::DeleteOne { record_id, reply } => {
                let result = delete_one(&mut connection, record_id).await;
                let _ = reply.send(result);
            }
            StoreCommand::ClearAll { payload, reply } => {
                let result = clear_all(&mut connection, payload).await;
                let _ = reply.send(result);
            }
            StoreCommand::Restore { payload, reply } => {
                let result = restore(&mut connection, payload).await;
                let _ = reply.send(result);
            }
        }
    }
}

async fn begin_scan(
    connection: &mut SqliteConnection,
    _reason: ScanReason,
) -> StoreReply<ScanGeneration> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    let generation = state
        .accepted_generation
        .max(state.generation_fence)
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query(
        "UPDATE app_state SET revision = ?, accepted_generation = ?, scan_state = 'resolving', scan_generation = ?, scan_examined = 0, scan_discovered = 0 WHERE singleton_id = 1",
    )
    .bind(to_storage_u64(revision)?)
    .bind(to_storage_u64(generation)?)
    .bind(to_storage_u64(generation)?)
    .execute(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    Ok(ScanGeneration(generation))
}

async fn ingest(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    event: &NormalizedEvent,
    cursor: Option<RolloutCursor>,
    health: Option<&SourceHealthUpdate>,
    fault: &mut Option<WriterFault>,
) -> StoreReply<CommitAck> {
    let NormalizedEvent::V1(event_v1) = event;
    if event_v1.schema_version != NORMALIZED_EVENT_SCHEMA_V1
        || event_v1.source_kind != SourceKind::CodexDesktop
        || !is_valid_source_revision(&event_v1.source_revision)
        || !valid_event_labels(event_v1)
        || health.is_some_and(|value| value.source_session_id != event_v1.source_session_id)
    {
        return Err(StoreError::InvalidScanState);
    }
    let generation_value = generation.0;
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    if !state.accepts(generation_value) {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }
    let ignored: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM ignored_sessions WHERE source_session_id = ?)",
    )
    .bind(event_v1.source_session_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    if ignored != 0 {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let existing_record_id: Option<String> = sqlx::query_scalar(
        "SELECT record_id FROM normalized_events WHERE source_session_id = ? ORDER BY CAST(substr(source_revision, 4) AS INTEGER) LIMIT 1",
    )
    .bind(event_v1.source_session_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    let record_id = existing_record_id
        .as_deref()
        .and_then(|value| Uuid::parse_str(value).ok())
        .map(RecordId)
        .unwrap_or_else(|| RecordId(Uuid::new_v4()));
    let safe_payload = serde_json::json!({
        "archived": event_v1.archived,
        "safeTitle": event_v1.safe_title.as_ref().map(|title| title.as_str()),
    })
    .to_string();
    let event_kind = event_v1.event_kind.as_str();
    let idempotency_key = format!(
        "codex_desktop:{}:{}:{}",
        event_v1.source_session_id.as_string(),
        event_kind,
        event_v1.source_revision
    );
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO normalized_events (idempotency_key, record_id, schema_version, source_kind, event_kind, source_session_id, source_revision, occurred_at_ms, observed_at_ms, archived, explicit_title, safe_payload, lifecycle_kind, lifecycle_id, turn_id, item_id, item_kind, status, tool_kind, duration_ms, time_to_first_token_ms) VALUES (?, ?, ?, 'codex_desktop', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&idempotency_key)
    .bind(record_id.0.to_string())
    .bind(i64::from(event_v1.schema_version))
    .bind(event_kind)
    .bind(event_v1.source_session_id)
    .bind(&event_v1.source_revision)
    .bind(event_v1.occurred_at_ms)
    .bind(event_v1.observed_at_ms)
    .bind(event_v1.archived)
    .bind(event_v1.safe_title.as_ref().map(|title| title.as_str()))
    .bind(&safe_payload)
    .bind(event_v1.event_kind.lifecycle_kind().as_str())
    .bind(event_v1.lifecycle_id.as_deref())
    .bind(event_v1.turn_id.as_deref())
    .bind(event_v1.item_id.as_deref())
    .bind(event_v1.item_kind.as_deref())
    .bind(event_v1.status.as_deref())
    .bind(event_v1.tool_kind.as_deref())
    .bind(event_v1.duration_ms.map(to_storage_u64).transpose()?)
    .bind(
        event_v1
            .time_to_first_token_ms
            .map(to_storage_u64)
            .transpose()?,
    )
    .execute(&mut *transaction)
    .await
    .map_err(store_database_error)?
    .rows_affected();
    let archived_upgrade = if inserted == 0 && event_v1.archived {
        sqlx::query(
            "UPDATE normalized_events SET archived = 1, explicit_title = COALESCE(explicit_title, ?), safe_payload = ? WHERE idempotency_key = ? AND archived = 0",
        )
        .bind(event_v1.safe_title.as_ref().map(|title| title.as_str()))
        .bind(&safe_payload)
        .bind(&idempotency_key)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?
        .rows_affected()
            > 0
    } else {
        false
    };
    let otlp_match_updates = refresh_otlp_matches(
        &mut transaction,
        event_v1.source_session_id,
        record_id,
        event_v1.turn_id.as_deref(),
        event_v1.item_id.as_deref(),
    )
    .await?;
    if inserted > 0 && fault.is_some_and(|value| value == WriterFault::AfterFactInsert) {
        *fault = None;
        return Err(StoreError::Database);
    }

    if let Some(cursor) = cursor {
        persist_rollout_cursor(&mut transaction, event_v1.source_session_id, &cursor).await?;
    }

    let health_persisted = health.is_some_and(|_| inserted > 0 || archived_upgrade);
    if health_persisted {
        let health = health.expect("health is present when persistence is enabled");
        persist_source_health(&mut transaction, health).await?;
        if fault.is_some_and(|value| value == WriterFault::AfterHealthPersist) {
            *fault = None;
            return Err(StoreError::Database);
        }
    }

    if inserted == 0 && !archived_upgrade && !health_persisted && otlp_match_updates == 0 {
        transaction.commit().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    if inserted > 0 || archived_upgrade {
        apply_normalized_event(&mut transaction, event, record_id, revision)
            .await
            .map_err(store_database_error)?;
    }
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    Ok(CommitAck { revision })
}

async fn ingest_otlp(
    connection: &mut SqliteConnection,
    evidence: &[OtlpEvidence],
    received_at_ms: i64,
) -> StoreReply<OtlpCommitSummary> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    let mut summary = OtlpCommitSummary {
        accepted_records: evidence.len() as u64,
        revision: state.revision,
        ..OtlpCommitSummary::default()
    };
    let mut changed = false;
    for item in evidence {
        summary.max_observed_at_ms = Some(
            summary
                .max_observed_at_ms
                .unwrap_or(item.observed_at_ms)
                .max(item.observed_at_ms),
        );
        if !valid_otlp_evidence(item) {
            return Err(StoreError::InvalidScanState);
        }
        if let Some(source_session_id) = item.source_session_id
            && is_ignored(&mut transaction, source_session_id).await?
        {
            continue;
        }
        let (match_state, record_id) = correlate_otlp(&mut transaction, item).await?;
        match match_state {
            OtlpMatchState::Matched => summary.matched_records += 1,
            OtlpMatchState::Unmatched => summary.unmatched_records += 1,
            OtlpMatchState::Ambiguous => summary.ambiguous_records += 1,
        }
        let record_id = record_id.map(|value| value.0.to_string());
        let state_name = match_state.as_str();
        let changed_rows = sqlx::query(
            "INSERT INTO otlp_evidence (fingerprint, source_session_id, conversation_id, turn_id, item_id, call_id, event_name, tool_kind, status, duration_ms, occurred_at_ms, observed_at_ms, match_state, record_id, received_at_ms, updated_at_ms) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(fingerprint) DO UPDATE SET source_session_id = excluded.source_session_id, conversation_id = excluded.conversation_id, turn_id = excluded.turn_id, item_id = excluded.item_id, call_id = excluded.call_id, event_name = excluded.event_name, tool_kind = excluded.tool_kind, status = excluded.status, duration_ms = excluded.duration_ms, occurred_at_ms = excluded.occurred_at_ms, observed_at_ms = excluded.observed_at_ms, match_state = excluded.match_state, record_id = excluded.record_id, received_at_ms = excluded.received_at_ms, updated_at_ms = excluded.updated_at_ms WHERE otlp_evidence.match_state <> excluded.match_state OR COALESCE(otlp_evidence.record_id, '') <> COALESCE(excluded.record_id, '')",
        )
        .bind(&item.fingerprint)
        .bind(item.source_session_id.map(|value| value.as_string()))
        .bind(&item.conversation_id)
        .bind(&item.turn_id)
        .bind(&item.item_id)
        .bind(&item.call_id)
        .bind(&item.event_name)
        .bind(&item.tool_kind)
        .bind(&item.status)
        .bind(item.duration_ms.map(to_storage_u64).transpose()?)
        .bind(item.occurred_at_ms)
        .bind(item.observed_at_ms)
        .bind(state_name)
        .bind(&record_id)
        .bind(received_at_ms)
        .bind(received_at_ms)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?
        .rows_affected();
        changed |= changed_rows > 0;
    }
    if changed {
        summary.revision = state
            .revision
            .checked_add(1)
            .ok_or(StoreError::NumericOverflow)?;
        sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
            .bind(to_storage_u64(summary.revision)?)
            .execute(&mut *transaction)
            .await
            .map_err(store_database_error)?;
    }
    transaction.commit().await.map_err(store_database_error)?;
    Ok(summary)
}

#[derive(Clone, Copy)]
enum OtlpMatchState {
    Matched,
    Unmatched,
    Ambiguous,
}

impl OtlpMatchState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Matched => "matched",
            Self::Unmatched => "unmatched",
            Self::Ambiguous => "ambiguous",
        }
    }
}

async fn correlate_otlp(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    item: &OtlpEvidence,
) -> StoreReply<(OtlpMatchState, Option<RecordId>)> {
    let Some(source_session_id) = item.source_session_id else {
        return Ok((OtlpMatchState::Unmatched, None));
    };
    let candidates = if let Some(turn_id) = item.turn_id.as_deref() {
        sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT record_id FROM normalized_events WHERE source_session_id = ? AND turn_id = ? ORDER BY record_id",
        )
        .bind(source_session_id)
        .bind(turn_id)
        .fetch_all(&mut **transaction)
        .await
        .map_err(store_database_error)?
    } else if let Some(item_id) = item.item_id.as_deref() {
        sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT record_id FROM normalized_events WHERE source_session_id = ? AND item_id = ? ORDER BY record_id",
        )
        .bind(source_session_id)
        .bind(item_id)
        .fetch_all(&mut **transaction)
        .await
        .map_err(store_database_error)?
    } else {
        sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT record_id FROM normalized_events WHERE source_session_id = ? ORDER BY record_id",
        )
        .bind(source_session_id)
        .fetch_all(&mut **transaction)
        .await
        .map_err(store_database_error)?
    };
    match candidates.as_slice() {
        [record_id] => Ok((
            OtlpMatchState::Matched,
            Uuid::parse_str(record_id).ok().map(RecordId),
        )),
        [] => Ok((OtlpMatchState::Unmatched, None)),
        _ => Ok((OtlpMatchState::Ambiguous, None)),
    }
}

async fn refresh_otlp_matches(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    source_session_id: crate::domain::normalized_event::SourceSessionId,
    record_id: RecordId,
    turn_id: Option<&str>,
    item_id: Option<&str>,
) -> StoreReply<u64> {
    let changed = match (turn_id, item_id) {
        (Some(turn_id), _) => {
            sqlx::query("UPDATE otlp_evidence SET match_state = 'matched', record_id = ? WHERE source_session_id = ? AND match_state = 'unmatched' AND (turn_id IS NULL OR turn_id = ?)")
                .bind(record_id.0.to_string())
                .bind(source_session_id)
                .bind(turn_id)
                .execute(&mut **transaction)
                .await
                .map_err(store_database_error)?
                .rows_affected()
        }
        (None, Some(item_id)) => {
            sqlx::query("UPDATE otlp_evidence SET match_state = 'matched', record_id = ? WHERE source_session_id = ? AND match_state = 'unmatched' AND (item_id IS NULL OR item_id = ?)")
                .bind(record_id.0.to_string())
                .bind(source_session_id)
                .bind(item_id)
                .execute(&mut **transaction)
                .await
                .map_err(store_database_error)?
                .rows_affected()
        }
        (None, None) => {
            sqlx::query("UPDATE otlp_evidence SET match_state = 'matched', record_id = ? WHERE source_session_id = ? AND match_state = 'unmatched'")
                .bind(record_id.0.to_string())
                .bind(source_session_id)
                .execute(&mut **transaction)
                .await
                .map_err(store_database_error)?
                .rows_affected()
        }
    };
    Ok(changed)
}

async fn is_ignored(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    source_session_id: crate::domain::normalized_event::SourceSessionId,
) -> StoreReply<bool> {
    sqlx::query_scalar::<_, i64>(
        "SELECT EXISTS(SELECT 1 FROM ignored_sessions WHERE source_session_id = ?)",
    )
    .bind(source_session_id)
    .fetch_one(&mut **transaction)
    .await
    .map(|value| value != 0)
    .map_err(store_database_error)
}

fn valid_otlp_evidence(item: &OtlpEvidence) -> bool {
    item.fingerprint.len() <= 512
        && is_otlp_token(&item.fingerprint)
        && item.conversation_id.as_deref().is_none_or(is_otlp_token)
        && item.turn_id.as_deref().is_none_or(is_otlp_token)
        && item.item_id.as_deref().is_none_or(is_otlp_token)
        && item.call_id.as_deref().is_none_or(is_otlp_token)
        && item.tool_kind.as_deref().is_none_or(is_otlp_token)
        && item.status.as_deref().is_none_or(is_otlp_token)
        && (item.source_session_id.is_some()
            || item.turn_id.is_some()
            || item.item_id.is_some()
            || item.call_id.is_some())
        && matches!(
            item.event_name.as_str(),
            "codex.api_request"
                | "codex.websocket_request"
                | "codex.sse_event"
                | "codex.tool_result"
        )
}

fn is_otlp_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':'))
}

async fn commit_rollout_cursor(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    source_session_id: crate::domain::normalized_event::SourceSessionId,
    cursor: &RolloutCursor,
    health: Option<&SourceHealthUpdate>,
) -> StoreReply<CommitAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    if !state.accepts(generation.0) {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let previous_cursor: Option<(String, i64, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT physical_identity, byte_offset, logical_line_ordinal, file_size, file_mtime_ms, archived, complete FROM rollout_cursors WHERE source_session_id = ?",
    )
    .bind(source_session_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    let cursor_changed = previous_cursor
        != Some((
            cursor.physical_identity.clone(),
            to_storage_u64(cursor.byte_offset)?,
            to_storage_u64(cursor.logical_line_ordinal)?,
            to_storage_u64(cursor.file_size)?,
            to_storage_u64(cursor.file_mtime_ms)?,
            cursor.archived,
            cursor.complete,
        ));

    let health_changed = if let Some(health) = health {
        let existing: Option<PersistedHealthKey> = sqlx::query_as(
            "SELECT health_status, enabled, readable, lag_kind, lag_ms, lag_reason, partial_reason, observation_state FROM rollout_source_health WHERE source_session_id = ?",
        )
        .bind(source_session_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        existing
            != Some((
                health.status.as_str().to_owned(),
                health.enabled,
                health.readable,
                match health.lag {
                    Lag::Reliable { .. } => "reliable".to_owned(),
                    Lag::Unknown { .. } => "unknown".to_owned(),
                },
                match health.lag {
                    Lag::Reliable { lag_ms } => Some(to_storage_u64(lag_ms)?),
                    Lag::Unknown { .. } => None,
                },
                match health.lag {
                    Lag::Reliable { .. } => None,
                    Lag::Unknown { reason } => reason.map(|reason| reason.as_str().to_owned()),
                },
                health
                    .partial_reason
                    .map(|reason| reason.as_str().to_owned()),
                health.observation_state.as_str().to_owned(),
            ))
    } else {
        false
    };

    if cursor_changed {
        persist_rollout_cursor(&mut transaction, source_session_id, cursor).await?;
    }
    if health_changed {
        persist_source_health(
            &mut transaction,
            health.expect("health is present when persistence is enabled"),
        )
        .await?;
    }
    if !health_changed {
        transaction.commit().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    Ok(CommitAck { revision })
}

type PersistedHealthKey = (
    String,
    bool,
    bool,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
);

async fn reconcile_rollout_sources(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    present: &[crate::domain::normalized_event::SourceSessionId],
    observed_at_ms: i64,
) -> StoreReply<CommitAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    if !state.accepts(generation.0) {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT source_session_id FROM rollout_source_health UNION SELECT source_session_id FROM normalized_events",
    )
    .fetch_all(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    let mut changed = false;
    for id in ids {
        let source_session_id = crate::domain::normalized_event::SourceSessionId::parse(&id)
            .ok_or(StoreError::Database)?;
        if present.contains(&source_session_id) {
            continue;
        }
        let existing: Option<(String, bool, Option<String>)> = sqlx::query_as(
            "SELECT health_status, readable, partial_reason FROM rollout_source_health WHERE source_session_id = ?",
        )
        .bind(source_session_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        if existing.as_ref().is_some_and(|(status, readable, reason)| {
            status == "offline" && !readable && reason.as_deref() == Some("source_missing")
        }) {
            continue;
        }
        persist_source_health(
            &mut transaction,
            &SourceHealthUpdate::for_missing(source_session_id, observed_at_ms),
        )
        .await?;
        changed = true;
    }

    if !changed {
        transaction.commit().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    Ok(CommitAck { revision })
}

async fn refresh_rollout_titles(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    titles: &std::collections::HashMap<
        crate::domain::normalized_event::SourceSessionId,
        crate::privacy::SafeTitle,
    >,
) -> StoreReply<CommitAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    if !state.accepts(generation.0) {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }

    let mut changed = false;
    for (source_session_id, title) in titles {
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "SELECT idempotency_key, archived FROM normalized_events WHERE source_session_id = ? AND (explicit_title IS NULL OR explicit_title <> ?)",
        )
        .bind(source_session_id)
        .bind(title.as_str())
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        for (idempotency_key, archived) in rows {
            let safe_payload = serde_json::json!({
                "archived": archived,
                "safeTitle": title.as_str(),
            })
            .to_string();
            sqlx::query(
                "UPDATE normalized_events SET explicit_title = ?, safe_payload = ? WHERE idempotency_key = ?",
            )
            .bind(title.as_str())
            .bind(safe_payload)
            .bind(idempotency_key)
            .execute(&mut *transaction)
            .await
            .map_err(store_database_error)?;
            changed = true;
        }
        let display_changed = sqlx::query(
            "UPDATE session_catalog SET explicit_title = ?, display_title = ? WHERE source_session_id = ? AND (explicit_title IS NULL OR explicit_title <> ?)",
        )
        .bind(title.as_str())
        .bind(title.as_str())
        .bind(source_session_id)
        .bind(title.as_str())
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?
        .rows_affected();
        changed |= display_changed > 0;
    }

    if !changed {
        transaction.commit().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    Ok(CommitAck { revision })
}

async fn persist_source_health(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    health: &SourceHealthUpdate,
) -> StoreReply<()> {
    let previous_event_at_ms: Option<i64> = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT last_event_at_ms FROM rollout_source_health WHERE source_session_id = ?",
    )
    .bind(health.source_session_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(store_database_error)?
    .flatten();
    let effective_event_at_ms = match (previous_event_at_ms, health.event_at_ms) {
        (Some(previous), Some(current)) => Some(previous.max(current)),
        (Some(previous), None) => Some(previous),
        (None, current) => current,
    };
    let previous_sequence: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(observation_sequence), 0) FROM rollout_source_observations WHERE source_session_id = ?",
    )
    .bind(health.source_session_id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(store_database_error)?;
    let observation_sequence = from_storage_u64(previous_sequence)?
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    let counts = health.warning_deltas;
    let warning_count = to_storage_u64(counts.total())?;
    let (lag_kind, lag_ms, lag_reason) = match health.lag {
        Lag::Reliable { lag_ms } => ("reliable", Some(to_storage_u64(lag_ms)?), None),
        Lag::Unknown { reason } => ("unknown", None, reason.map(|reason| reason.as_str())),
    };
    let warning_kind = first_warning_kind(counts);
    sqlx::query(
        r#"INSERT INTO rollout_source_health (
            source_session_id, health_status, enabled, readable, lag_kind, lag_ms, lag_reason,
            warning_count, unknown_event_count, parse_failure_count, cursor_rebuild_count,
            clock_anomaly_count, source_unreadable_count, source_missing_count, partial_reason,
            last_event_at_ms, last_observed_at_ms, last_committed_at_ms, observation_state,
            observation_sequence
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(source_session_id) DO UPDATE SET
            health_status = excluded.health_status,
            enabled = excluded.enabled,
            readable = excluded.readable,
            lag_kind = excluded.lag_kind,
            lag_ms = excluded.lag_ms,
            lag_reason = excluded.lag_reason,
            warning_count = rollout_source_health.warning_count + excluded.warning_count,
            unknown_event_count = rollout_source_health.unknown_event_count + excluded.unknown_event_count,
            parse_failure_count = rollout_source_health.parse_failure_count + excluded.parse_failure_count,
            cursor_rebuild_count = rollout_source_health.cursor_rebuild_count + excluded.cursor_rebuild_count,
            clock_anomaly_count = rollout_source_health.clock_anomaly_count + excluded.clock_anomaly_count,
            source_unreadable_count = rollout_source_health.source_unreadable_count + excluded.source_unreadable_count,
            source_missing_count = rollout_source_health.source_missing_count + excluded.source_missing_count,
            partial_reason = excluded.partial_reason,
            last_event_at_ms = CASE
                WHEN excluded.last_event_at_ms IS NULL THEN rollout_source_health.last_event_at_ms
                WHEN rollout_source_health.last_event_at_ms IS NULL THEN excluded.last_event_at_ms
                ELSE MAX(rollout_source_health.last_event_at_ms, excluded.last_event_at_ms)
            END,
            last_observed_at_ms = MAX(rollout_source_health.last_observed_at_ms, excluded.last_observed_at_ms),
            last_committed_at_ms = MAX(rollout_source_health.last_committed_at_ms, excluded.last_committed_at_ms),
            observation_state = excluded.observation_state,
            observation_sequence = excluded.observation_sequence"#,
    )
    .bind(health.source_session_id)
    .bind(health.status.as_str())
    .bind(health.enabled)
    .bind(health.readable)
    .bind(lag_kind)
    .bind(lag_ms)
    .bind(lag_reason)
    .bind(warning_count)
    .bind(to_storage_u64(counts.unknown_event)?)
    .bind(to_storage_u64(counts.parse_failure)?)
    .bind(to_storage_u64(counts.cursor_rebuild)?)
    .bind(to_storage_u64(counts.clock_anomaly)?)
    .bind(to_storage_u64(counts.source_unreadable)?)
    .bind(to_storage_u64(counts.source_missing)?)
    .bind(health.partial_reason.map(|reason| reason.as_str()))
    .bind(effective_event_at_ms)
    .bind(health.observed_at_ms)
    .bind(health.committed_at_ms)
    .bind(health.observation_state.as_str())
    .bind(to_storage_u64(observation_sequence)?)
    .execute(&mut **transaction)
    .await
    .map_err(store_database_error)?;

    sqlx::query(
        "INSERT INTO rollout_source_observations (source_session_id, observation_sequence, observation_state, successful, event_at_ms, observed_at_ms, committed_at_ms, lag_kind, lag_ms, lag_reason, warning_kind, warning_label) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(health.source_session_id)
    .bind(to_storage_u64(observation_sequence)?)
    .bind(health.observation_state.as_str())
    .bind(health.successful)
    .bind(health.event_at_ms)
    .bind(health.observed_at_ms)
    .bind(health.committed_at_ms)
    .bind(lag_kind)
    .bind(lag_ms)
    .bind(lag_reason)
    .bind(warning_kind.map(WarningKind::as_str))
    .bind(warning_kind.map(WarningKind::label))
    .execute(&mut **transaction)
    .await
    .map_err(store_database_error)?;
    Ok(())
}

fn first_warning_kind(counts: WarningCounts) -> Option<WarningKind> {
    WarningKind::all()
        .into_iter()
        .find(|kind| counts.get(*kind) > 0)
}

async fn persist_rollout_cursor(
    connection: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    source_session_id: crate::domain::normalized_event::SourceSessionId,
    cursor: &RolloutCursor,
) -> StoreReply<()> {
    sqlx::query(
        "INSERT INTO rollout_cursors (source_session_id, source_file_key, physical_identity, byte_offset, logical_line_ordinal, file_size, file_mtime_ms, archived, complete, updated_at_ms) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(source_session_id) DO UPDATE SET source_file_key = excluded.source_file_key, physical_identity = excluded.physical_identity, byte_offset = excluded.byte_offset, logical_line_ordinal = excluded.logical_line_ordinal, file_size = excluded.file_size, file_mtime_ms = excluded.file_mtime_ms, archived = excluded.archived, complete = excluded.complete, updated_at_ms = excluded.updated_at_ms",
    )
    .bind(source_session_id)
    .bind(&cursor.source_file_key)
    .bind(&cursor.physical_identity)
    .bind(to_storage_u64(cursor.byte_offset)?)
    .bind(to_storage_u64(cursor.logical_line_ordinal)?)
    .bind(to_storage_u64(cursor.file_size)?)
    .bind(to_storage_u64(cursor.file_mtime_ms)?)
    .bind(cursor.archived)
    .bind(cursor.complete)
    .bind(Utc::now().timestamp_millis())
    .execute(&mut **connection)
    .await
    .map_err(store_database_error)?;
    Ok(())
}

fn valid_event_labels(event: &crate::domain::normalized_event::NormalizedEventV1) -> bool {
    event
        .lifecycle_id
        .as_deref()
        .is_none_or(is_valid_safe_label)
        && event.turn_id.as_deref().is_none_or(is_valid_safe_label)
        && event.item_id.as_deref().is_none_or(is_valid_safe_label)
        && event.item_kind.as_deref().is_none_or(is_valid_safe_label)
        && event.status.as_deref().is_none_or(is_valid_safe_label)
        && event.tool_kind.as_deref().is_none_or(is_valid_safe_label)
}

fn secure_database_permissions(database_path: &Path) -> StoreReply<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(database_path, fs::Permissions::from_mode(0o600))
            .map_err(|_| StoreError::Database)?;
    }
    Ok(())
}

async fn update_scan_progress(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    scan_state: &ScanState,
) -> StoreReply<CommitAck> {
    let parts = ScanStateParts::from_state(scan_state)?;
    if parts.generation != generation || parts.terminal {
        return Err(StoreError::InvalidScanState);
    }
    write_scan_state(connection, generation, parts, None).await
}

async fn complete_scan(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    scan_state: &ScanState,
    pre_commit_barrier: &dyn PreCommitBarrier,
) -> StoreReply<CommitAck> {
    let parts = ScanStateParts::from_state(scan_state)?;
    if parts.generation != generation || !parts.terminal {
        return Err(StoreError::InvalidScanState);
    }
    write_scan_state(connection, generation, parts, Some(pre_commit_barrier)).await
}

async fn write_scan_state(
    connection: &mut SqliteConnection,
    generation: ScanGeneration,
    parts: ScanStateParts,
    pre_commit_barrier: Option<&dyn PreCommitBarrier>,
) -> StoreReply<CommitAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    if !state.accepts(generation.0) {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(CommitAck {
            revision: state.revision,
        });
    }
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    let completed_generation = parts.terminal.then_some(generation.0);
    sqlx::query(
        "UPDATE app_state SET revision = ?, completed_generation = COALESCE(?, completed_generation), scan_state = ?, scan_generation = ?, scan_examined = ?, scan_discovered = ? WHERE singleton_id = 1",
    )
    .bind(to_storage_u64(revision)?)
    .bind(completed_generation.map(to_storage_u64).transpose()?)
    .bind(parts.name)
    .bind(to_storage_u64(generation.0)?)
    .bind(to_storage_u64(parts.progress.examined)?)
    .bind(to_storage_u64(parts.progress.discovered)?)
    .execute(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    if let Some(barrier) = pre_commit_barrier {
        barrier.before_terminal_commit().await;
    }
    transaction.commit().await.map_err(store_database_error)?;
    Ok(CommitAck { revision })
}

async fn delete_one(
    connection: &mut SqliteConnection,
    record_id: RecordId,
) -> StoreReply<CommitAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    let record: Option<(String, String)> = sqlx::query_as(
        "SELECT source_session_id, short_id FROM session_catalog WHERE record_id = ?",
    )
    .bind(record_id.0.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    let (source_session_id, short_id) = record.ok_or(StoreError::RecordNotFound)?;
    sqlx::query(
        "INSERT INTO ignored_sessions (ignored_id, source_session_id, short_id, ignored_at_ms) VALUES (?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&source_session_id)
    .bind(short_id)
    .bind(Utc::now().timestamp_millis())
    .execute(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    sqlx::query("DELETE FROM session_catalog WHERE record_id = ?")
        .bind(record_id.0.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM normalized_events WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM otlp_evidence WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_cursors WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_health WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_observations WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    refresh_catalog_identity(&mut transaction)
        .await
        .map_err(store_database_error)?;
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    checkpoint_wal(connection).await;
    Ok(CommitAck { revision })
}

async fn clear_all(
    connection: &mut SqliteConnection,
    payload: ClearAllPayload,
) -> StoreReply<ClearAllResult> {
    let _ = payload.confirmation;
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    let current_count = from_storage_u64(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM session_catalog")
            .fetch_one(&mut *transaction)
            .await
            .map_err(store_database_error)?,
    )?;
    if state.revision != payload.expected_revision || current_count != payload.expected_count {
        transaction.rollback().await.map_err(store_database_error)?;
        return Ok(ClearAllResult::Conflict(ClearAllConflict {
            current_revision: state.revision,
            current_count,
        }));
    }

    let identities = sqlx::query_as::<_, (String, String)>(
        "SELECT source_session_id, short_id FROM session_catalog ORDER BY source_session_id",
    )
    .fetch_all(&mut *transaction)
    .await
    .map_err(store_database_error)?;
    let ignored_at_ms = Utc::now().timestamp_millis();
    for (source_session_id, short_id) in identities {
        sqlx::query(
            "INSERT OR IGNORE INTO ignored_sessions (ignored_id, source_session_id, short_id, ignored_at_ms) VALUES (?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(source_session_id)
        .bind(short_id)
        .bind(ignored_at_ms)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    }
    sqlx::query("DELETE FROM normalized_events")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM otlp_evidence")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM session_catalog")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_cursors")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_health")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_observations")
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    let generation_fence = state
        .accepted_generation
        .max(state.generation_fence)
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ?, generation_fence = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .bind(to_storage_u64(generation_fence)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    checkpoint_wal(connection).await;
    Ok(ClearAllResult::Committed(ClearAllAck {
        revision,
        cleared_count: current_count,
    }))
}

async fn restore(
    connection: &mut SqliteConnection,
    payload: RestorePayload,
) -> StoreReply<RestoreAck> {
    let mut transaction = connection.begin().await.map_err(store_database_error)?;
    let state = load_state_head(&mut transaction).await?;
    let source_session_id: Option<String> =
        sqlx::query_scalar("SELECT source_session_id FROM ignored_sessions WHERE ignored_id = ?")
            .bind(payload.ignored_id.0.to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(store_database_error)?;
    let deleted = sqlx::query("DELETE FROM ignored_sessions WHERE ignored_id = ?")
        .bind(payload.ignored_id.0.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?
        .rows_affected();
    if deleted == 0 {
        transaction.rollback().await.map_err(store_database_error)?;
        return Err(StoreError::RecordNotFound);
    }
    let source_session_id = source_session_id.ok_or(StoreError::RecordNotFound)?;
    sqlx::query("DELETE FROM rollout_cursors WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_health WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    sqlx::query("DELETE FROM rollout_source_observations WHERE source_session_id = ?")
        .bind(&source_session_id)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    let revision = state
        .revision
        .checked_add(1)
        .ok_or(StoreError::NumericOverflow)?;
    sqlx::query("UPDATE app_state SET revision = ? WHERE singleton_id = 1")
        .bind(to_storage_u64(revision)?)
        .execute(&mut *transaction)
        .await
        .map_err(store_database_error)?;
    transaction.commit().await.map_err(store_database_error)?;
    checkpoint_wal(connection).await;
    Ok(RestoreAck {
        revision,
        restored_ignored_id: payload.ignored_id,
    })
}

async fn checkpoint_wal(connection: &mut SqliteConnection) {
    let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(connection)
        .await;
}

#[derive(Clone, Copy)]
struct StateHead {
    revision: u64,
    accepted_generation: u64,
    generation_fence: u64,
}

impl StateHead {
    fn accepts(self, generation: u64) -> bool {
        generation == self.accepted_generation && generation >= self.generation_fence
    }
}

async fn load_state_head(connection: &mut SqliteConnection) -> StoreReply<StateHead> {
    let (revision, accepted_generation, generation_fence): (i64, i64, i64) = sqlx::query_as(
        "SELECT revision, accepted_generation, generation_fence FROM app_state WHERE singleton_id = 1",
    )
    .fetch_one(connection)
    .await
    .map_err(store_database_error)?;
    Ok(StateHead {
        revision: from_storage_u64(revision)?,
        accepted_generation: from_storage_u64(accepted_generation)?,
        generation_fence: from_storage_u64(generation_fence)?,
    })
}

#[derive(Clone, Copy)]
struct ScanStateParts {
    generation: ScanGeneration,
    progress: ScanProgress,
    name: &'static str,
    terminal: bool,
}

impl ScanStateParts {
    fn from_state(state: &ScanState) -> StoreReply<Self> {
        let parts = match state {
            ScanState::Resolving {
                generation,
                progress,
            } => (*generation, *progress, "resolving", false),
            ScanState::Enumerating {
                generation,
                progress,
            } => (*generation, *progress, "enumerating", false),
            ScanState::Scanning {
                generation,
                progress,
            } => (*generation, *progress, "scanning", false),
            ScanState::Complete {
                generation,
                progress,
            } => (*generation, *progress, "complete", true),
            ScanState::MissingDirectory {
                generation,
                progress,
            } => (*generation, *progress, "missing_directory", true),
            ScanState::NoSessions {
                generation,
                progress,
            } => (*generation, *progress, "no_sessions", true),
            ScanState::PermissionDenied {
                generation,
                progress,
            } => (*generation, *progress, "permission_denied", true),
            ScanState::IncompatibleFormat {
                generation,
                progress,
            } => (*generation, *progress, "incompatible_format", true),
        };
        Ok(Self {
            generation: parts.0,
            progress: parts.1,
            name: parts.2,
            terminal: parts.3,
        })
    }
}

fn to_storage_u64(value: u64) -> StoreReply<i64> {
    i64::try_from(value).map_err(|_| StoreError::NumericOverflow)
}

fn from_storage_u64(value: i64) -> StoreReply<u64> {
    u64::try_from(value).map_err(|_| StoreError::Database)
}

fn store_database_error(_: sqlx::Error) -> StoreError {
    StoreError::Database
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Connection, SqliteConnection};
    use tempfile::TempDir;
    use uuid::Uuid;

    use crate::domain::normalized_event::{
        EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
        SourceSessionId,
    };
    use crate::domain::session::{ScanGeneration, ScanProgress, ScanReason, ScanState};

    use super::spawn_single_writer;

    #[tokio::test]
    async fn ingest_rechecks_ignore_in_transaction() {
        let root = TempDir::new().unwrap();
        let database_path = root.path().join("catalog.sqlite3");
        let (_writer, handle) = spawn_single_writer(&database_path).await.unwrap();
        let generation = handle.begin_scan(ScanReason::Startup).await.unwrap();
        let source_session_id = source_session_id(0x11);
        let mut setup = connect(&database_path).await;
        sqlx::query(
            "INSERT INTO ignored_sessions (ignored_id, source_session_id, short_id, ignored_at_ms) VALUES (?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(source_session_id)
        .bind(source_session_id.short_id())
        .bind(1_700_000_000_000_i64)
        .execute(&mut setup)
        .await
        .unwrap();
        let revision_before = revision(&mut setup).await;

        let ack = handle
            .ingest(generation, observed_event(source_session_id, 1))
            .await
            .unwrap();

        assert_eq!(ack.revision, revision_before);
        assert_eq!(row_count(&mut setup, "normalized_events").await, 0);
        assert_eq!(row_count(&mut setup, "session_catalog").await, 0);
        assert_eq!(revision(&mut setup).await, revision_before);
    }

    #[tokio::test]
    async fn stale_generation_does_not_advance_revision() {
        let root = TempDir::new().unwrap();
        let database_path = root.path().join("catalog.sqlite3");
        let (_writer, handle) = spawn_single_writer(&database_path).await.unwrap();
        let stale = handle.begin_scan(ScanReason::Startup).await.unwrap();
        let current = handle.begin_scan(ScanReason::Rescan).await.unwrap();
        assert!(current > stale);
        let mut reader = connect(&database_path).await;
        let revision_before = revision(&mut reader).await;

        let ingest = handle
            .ingest(stale, observed_event(source_session_id(0x22), 1))
            .await
            .unwrap();
        let progress = ScanProgress {
            examined: 9,
            discovered: 8,
        };
        let update = handle
            .update_scan_progress(
                stale,
                ScanState::Scanning {
                    generation: stale,
                    progress,
                },
            )
            .await
            .unwrap();
        let terminal = handle
            .complete_scan(
                stale,
                ScanState::Complete {
                    generation: stale,
                    progress,
                },
            )
            .await
            .unwrap();

        assert_eq!(ingest.revision, revision_before);
        assert_eq!(update.revision, revision_before);
        assert_eq!(terminal.revision, revision_before);
        assert_eq!(row_count(&mut reader, "normalized_events").await, 0);
        assert_eq!(row_count(&mut reader, "session_catalog").await, 0);
        assert_eq!(revision(&mut reader).await, revision_before);
        let state: (i64, String, i64, i64) = sqlx::query_as(
            "SELECT accepted_generation, scan_state, scan_examined, scan_discovered FROM app_state WHERE singleton_id = 1",
        )
        .fetch_one(&mut reader)
        .await
        .unwrap();
        assert_eq!(state, (current.0 as i64, "resolving".to_owned(), 0, 0));
    }

    async fn connect(path: &Path) -> SqliteConnection {
        SqliteConnection::connect_with(
            &SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false),
        )
        .await
        .unwrap()
    }

    async fn revision(connection: &mut SqliteConnection) -> u64 {
        let value: i64 =
            sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
                .fetch_one(connection)
                .await
                .unwrap();
        value as u64
    }

    async fn row_count(connection: &mut SqliteConnection, table: &str) -> i64 {
        match table {
            "normalized_events" => sqlx::query_scalar("SELECT COUNT(*) FROM normalized_events")
                .fetch_one(connection)
                .await
                .unwrap(),
            "session_catalog" => sqlx::query_scalar("SELECT COUNT(*) FROM session_catalog")
                .fetch_one(connection)
                .await
                .unwrap(),
            _ => unreachable!(),
        }
    }

    fn source_session_id(suffix: u8) -> SourceSessionId {
        let value = format!("01234567-89ab-cdef-0123-456789abcd{suffix:02x}");
        SourceSessionId::parse(&value).unwrap()
    }

    fn observed_event(source_session_id: SourceSessionId, source_revision: u64) -> NormalizedEvent {
        NormalizedEvent::V1(NormalizedEventV1 {
            schema_version: NORMALIZED_EVENT_SCHEMA_V1,
            source_kind: SourceKind::CodexDesktop,
            event_kind: EventKind::SessionObserved,
            source_session_id,
            source_revision: format!("o1:{source_revision}"),
            occurred_at_ms: 1_700_000_000_000,
            observed_at_ms: 1_700_000_000_100,
            archived: false,
            safe_title: None,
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

    const _: ScanGeneration = ScanGeneration(0);
}
