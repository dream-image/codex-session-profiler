use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::domain::session::{IgnoredSessionRecord, ScanState, SessionRecord};
use crate::store::{StoreError, StoreReply};

#[derive(Clone, PartialEq, Eq)]
pub struct CatalogDbSnapshot {
    pub revision: u64,
    pub scan: ScanState,
    pub sessions: Vec<SessionRecord>,
    pub ignored: Vec<IgnoredSessionRecord>,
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
        let _ = &self.pool;
        Err(StoreError::Database)
    }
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
            source_revision,
            occurred_at_ms: 1_700_000_000_000 + source_revision as i64,
            observed_at_ms: 1_700_000_000_100 + source_revision as i64,
            archived,
            safe_title: explicit_title.and_then(SafeTitle::from_session_index_thread_name),
        })
    }
}
