use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::domain::session::{
    IgnoredId, IgnoredSessionRecord, RecordId, ScanGeneration, ScanProgress, ScanState,
    SessionRecord,
};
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

        let session_rows = sqlx::query(
            "SELECT record_id, short_id, display_title, explicit_title IS NOT NULL AS has_explicit_title, created_at_ms, updated_at_ms, archived FROM session_catalog ORDER BY archived ASC, updated_at_ms DESC, record_id ASC",
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(store_database_error)?;
        let sessions = session_rows
            .into_iter()
            .map(|row| {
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
            sessions,
            ignored,
        })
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
        })
    }
}
