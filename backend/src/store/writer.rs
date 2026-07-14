use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;

use crate::store::{StoreError, StoreHandle, StoreReply};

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

#[derive(Clone)]
pub struct WriterOptions {
    pub pre_commit_barrier: Arc<dyn PreCommitBarrier>,
}

impl Default for WriterOptions {
    fn default() -> Self {
        Self {
            pre_commit_barrier: Arc::new(NoopPreCommitBarrier),
        }
    }
}

pub struct SingleWriter;

pub async fn spawn_single_writer(
    database_path: impl AsRef<Path>,
) -> StoreReply<(SingleWriter, StoreHandle)> {
    spawn_single_writer_with_options(database_path, WriterOptions::default()).await
}

#[doc(hidden)]
pub async fn spawn_single_writer_with_options(
    _database_path: impl AsRef<Path>,
    _options: WriterOptions,
) -> StoreReply<(SingleWriter, StoreHandle)> {
    Err(StoreError::ManagementUnavailable)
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
            source_revision,
            occurred_at_ms: 1_700_000_000_000,
            observed_at_ms: 1_700_000_000_100,
            archived: false,
            safe_title: None,
        })
    }

    const _: ScanGeneration = ScanGeneration(0);
}
