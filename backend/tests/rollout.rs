mod support;

use backend::domain::normalized_event::NormalizedEvent;
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::rollout_contract::{StoreHandleRolloutWriter, run_rollout_cycle};
use backend::source::rollout_tail::JsonlRolloutTailer;
use backend::source::{ScanReason, SourceAdapter};
use backend::store::StoreError;
use backend::store::writer::{WriterFault, WriterOptions, spawn_single_writer_with_options};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, Row, SqliteConnection};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use tempfile::TempDir;

#[tokio::test]
async fn rollout_tail_complete_line() {
    let fixture = support::RolloutTestFixture::complete_line(1);
    let mut source = fixture.into_tailer();
    let mut sink = support::FakeRolloutCommitSink::default();

    let receipt = run_rollout_cycle(&mut source, &mut sink)
        .await
        .unwrap()
        .unwrap();

    assert!(receipt.committed);
    assert_eq!(receipt.fact_count, 1);
    assert_eq!(sink.receipts().len(), 1);
    assert!(!format!("{receipt:?}").contains("PROMPT_CANARY"));
}

#[tokio::test]
async fn rollout_restart_dedup() {
    let fixture = support::RolloutTestFixture::restart_duplicate(1);
    let mut source = fixture.into_tailer();
    let mut sink = support::FakeRolloutCommitSink::default();

    let first = run_rollout_cycle(&mut source, &mut sink).await.unwrap();
    let second = run_rollout_cycle(&mut source, &mut sink).await.unwrap();

    assert!(first.is_some());
    assert!(second.is_some());
    assert_eq!(
        sink.receipts()
            .iter()
            .map(|receipt| receipt.fact_count)
            .sum::<u64>(),
        1
    );
}

#[tokio::test]
async fn rollout_real_tail_writer_connection() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let source_path = root
        .path()
        .join("rollout-2026-07-14T00-00-00-11111111-2222-4333-8444-555555555555.jsonl");
    let line = br#"{"timestamp":"2026-07-14T00:00:00.000Z","type":"session_meta","payload":{"id":"11111111-2222-4333-8444-555555555555","timestamp":"2026-07-14T00:00:00.000Z"}}
"#;
    std::fs::write(&source_path, line).unwrap();
    let (_writer, store) =
        spawn_single_writer_with_options(&database_path, WriterOptions::default())
            .await
            .unwrap();
    let generation = store
        .begin_scan(backend::source::ScanReason::Startup)
        .await
        .unwrap();
    let mut tailer = JsonlRolloutTailer::new(&source_path, false, HashMap::new(), &database_path);
    let mut sink = StoreHandleRolloutWriter::new(store, generation);
    let receipt = run_rollout_cycle(&mut tailer, &mut sink)
        .await
        .unwrap()
        .unwrap();
    assert!(receipt.committed);
    assert_eq!(receipt.fact_count, 1);

    let mut source = OpenOptions::new().append(true).open(&source_path).unwrap();
    source
        .write_all(
            br#"{"type":"event_msg","payload":{"type":"user_message","message":"PROMPT_CANARY"}}"#,
        )
        .unwrap();
    source.flush().unwrap();
    assert!(
        run_rollout_cycle(&mut tailer, &mut sink)
            .await
            .unwrap()
            .is_none()
    );

    let mut connection = connect(&database_path).await;
    let cursor: (i64, i64) = sqlx::query_as(
        "SELECT byte_offset, logical_line_ordinal FROM rollout_cursors WHERE source_session_id = ?",
    )
    .bind(SOURCE_SESSION_ID)
    .fetch_one(&mut connection)
    .await
    .unwrap();
    assert_eq!(cursor.0 as usize, line.len());
    assert_eq!(cursor.1, 1);
    assert_eq!(count(&mut connection, "normalized_events").await, 1);
    let payload: String = sqlx::query_scalar("SELECT safe_payload FROM normalized_events")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert!(!payload.contains("PROMPT_CANARY"));
}

#[tokio::test]
async fn rollout_schema_constraints() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) =
        spawn_single_writer_with_options(&database_path, WriterOptions::default())
            .await
            .unwrap();
    let mut connection = connect(&database_path).await;
    let source_revision_type: String = sqlx::query("PRAGMA table_info(normalized_events)")
        .fetch_all(&mut connection)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.try_get::<String, _>("name").unwrap() == "source_revision")
        .unwrap()
        .try_get("type")
        .unwrap();
    assert_eq!(source_revision_type, "TEXT");

    for (index, revision) in ["o1:1", "l1:1"].into_iter().enumerate() {
        insert_raw_fact(&mut connection, index, revision)
            .await
            .unwrap();
    }
    let long_revision = format!("o1:1{}", "0".repeat(61));
    for (index, revision) in ["o1:", "l1:", "o1:0", "l1:-1", "o1:abc", &long_revision]
        .into_iter()
        .enumerate()
    {
        assert!(
            insert_raw_fact(&mut connection, index + 10, revision)
                .await
                .is_err()
        );
    }

    let generation = store
        .begin_scan(backend::source::ScanReason::Startup)
        .await
        .unwrap();
    let active = support::rollout_event(1);
    let mut archived = active.clone();
    let NormalizedEvent::V1(event) = &mut archived;
    event.archived = true;
    store
        .ingest_rollout(
            generation,
            active,
            backend::source::rollout_contract::RolloutCursor::new(128, 1),
        )
        .await
        .unwrap();
    store
        .ingest_rollout(
            generation,
            archived,
            backend::source::rollout_contract::RolloutCursor::new(128, 1),
        )
        .await
        .unwrap();
    let fact_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM normalized_events WHERE source_session_id = ?")
            .bind(SOURCE_SESSION_ID)
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(fact_count, 1);
    let revision: String = sqlx::query_scalar(
        "SELECT source_revision FROM normalized_events WHERE source_session_id = ?",
    )
    .bind(SOURCE_SESSION_ID)
    .fetch_one(&mut connection)
    .await
    .unwrap();
    assert_eq!(revision, "o1:1");
}

#[tokio::test]
async fn rollout_writer_atomicity() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer_with_options(
        &database_path,
        WriterOptions {
            fault: Some(WriterFault::AfterFactInsert),
            ..WriterOptions::default()
        },
    )
    .await
    .unwrap();
    let generation = store
        .begin_scan(backend::source::ScanReason::Startup)
        .await
        .unwrap();
    let event = support::rollout_event(1);
    let cursor = backend::source::rollout_contract::RolloutCursor::new(128, 1);
    let mut connection = connect(&database_path).await;
    let revision_before: i64 =
        sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
            .fetch_one(&mut connection)
            .await
            .unwrap();

    assert_eq!(
        store
            .ingest_rollout(generation, event.clone(), cursor.clone())
            .await,
        Err(StoreError::Database)
    );
    assert_eq!(count(&mut connection, "normalized_events").await, 0);
    assert_eq!(count(&mut connection, "session_catalog").await, 0);
    assert_eq!(count(&mut connection, "rollout_cursors").await, 0);
    let revision_after_failure: i64 =
        sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(revision_after_failure, revision_before);

    let receipt = store
        .ingest_rollout(generation, event, cursor)
        .await
        .unwrap();
    assert!(receipt.revision > revision_before as u64);
    assert_eq!(count(&mut connection, "normalized_events").await, 1);
    assert_eq!(count(&mut connection, "session_catalog").await, 1);
    assert_eq!(count(&mut connection, "rollout_cursors").await, 1);
    let revision_after_retry: i64 =
        sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(revision_after_retry as u64, receipt.revision);
}

#[tokio::test]
async fn rollout_archive_overlap() {
    let fixture = support::RolloutArchiveOverlapFixture::new().unwrap();
    let (_writer, store) =
        spawn_single_writer_with_options(fixture.database_path(), WriterOptions::default())
            .await
            .unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let mut adapter =
        CodexCatalogAdapter::new(fixture.codex_home()).with_database_path(fixture.database_path());
    adapter
        .scan_rollout(ScanReason::Startup, generation, store)
        .await
        .unwrap()
        .unwrap();

    let mut connection = connect(fixture.database_path()).await;
    assert_eq!(count(&mut connection, "normalized_events").await, 1);
    assert_eq!(count(&mut connection, "session_catalog").await, 1);
    let source_revision: String =
        sqlx::query_scalar("SELECT source_revision FROM normalized_events")
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(source_revision, "l1:1");
    let archived: bool = sqlx::query_scalar("SELECT archived FROM normalized_events")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert!(archived);
    let catalog_archived: bool = sqlx::query_scalar("SELECT archived FROM session_catalog")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert!(catalog_archived);
}

const SOURCE_SESSION_ID: &str = "11111111-2222-4333-8444-555555555555";

async fn connect(path: &std::path::Path) -> SqliteConnection {
    SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(false),
    )
    .await
    .unwrap()
}

async fn count(connection: &mut SqliteConnection, table: &str) -> i64 {
    let query = match table {
        "normalized_events" => "SELECT COUNT(*) FROM normalized_events",
        "session_catalog" => "SELECT COUNT(*) FROM session_catalog",
        "rollout_cursors" => "SELECT COUNT(*) FROM rollout_cursors",
        _ => unreachable!(),
    };
    sqlx::query_scalar(query)
        .fetch_one(connection)
        .await
        .unwrap()
}

async fn insert_raw_fact(
    connection: &mut SqliteConnection,
    index: usize,
    source_revision: &str,
) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
    let source_session_id = format!("00000000-0000-4000-8000-{index:012x}");
    sqlx::query(
        "INSERT INTO normalized_events (idempotency_key, record_id, schema_version, source_kind, event_kind, source_session_id, source_revision, occurred_at_ms, observed_at_ms, archived, explicit_title, safe_payload) VALUES (?, ?, 1, 'codex_desktop', 'session_observed', ?, ?, 1, 1, 0, NULL, '{}')",
    )
    .bind(format!("raw:{index}:{source_revision}"))
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(source_session_id)
    .bind(source_revision)
    .execute(connection)
    .await
}
