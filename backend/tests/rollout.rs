mod support;

use backend::api::dto::{CatalogSnapshotDto, LagDto};
use backend::api::security::ProcessSecurityState;
use backend::domain::normalized_event::NormalizedEvent;
use backend::domain::source_health::{
    HealthStatus, Lag, LagUnknownReason, ObservationState, SourceHealthUpdate, WarningCounts,
    WarningKind,
};
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::rollout_contract::{StoreHandleRolloutWriter, run_rollout_cycle};
use backend::source::rollout_tail::JsonlRolloutTailer;
use backend::source::{ScanReason, SourceAdapter};
use backend::store::StoreError;
use backend::store::queries::CatalogQuery;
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

#[tokio::test]
async fn rollout_fixture_matrix_invalid_lines_continue() {
    let fixture = support::RolloutRecoveryFixture::new().unwrap();
    let valid_first = support::session_meta_line(SOURCE_SESSION_ID, "2026-07-14T00:00:00.000Z");
    let valid_second = support::session_meta_line(SOURCE_SESSION_ID, "2026-07-14T00:00:01.000Z");
    let canary = "PROMPT_CANARY_DO_NOT_PERSIST_02_06";
    let mut oversized = vec![b'x'; 1024 * 1024 + 1];
    oversized.push(b'\n');
    let mut prefix = Vec::new();
    prefix.extend_from_slice(b"not-json\n");
    prefix.extend_from_slice(
        format!(
            "{}\n",
            serde_json::json!({
                "type": "future_event",
                "payload": {"text": canary}
            })
        )
        .as_bytes(),
    );
    prefix.extend_from_slice(
        br#"{"type":"session_meta","payload":{"timestamp":"2026-07-14T00:00:00.000Z"}}
"#,
    );
    prefix.extend_from_slice(&oversized);
    prefix.extend_from_slice(&valid_first);
    fixture.write_active(&prefix).unwrap();

    let (_writer, store) =
        spawn_single_writer_with_options(fixture.database_path(), WriterOptions::default())
            .await
            .unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let mut tailer = JsonlRolloutTailer::new(
        fixture.active_path(),
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    let mut sink = StoreHandleRolloutWriter::new(store, generation);
    assert!(
        run_rollout_cycle(&mut tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );

    let partial = &valid_second[..valid_second.len() - 1];
    fixture.append_active(partial).unwrap();
    assert!(
        run_rollout_cycle(&mut tailer, &mut sink)
            .await
            .unwrap()
            .is_none()
    );
    fixture.append_active(b"\n").unwrap();
    assert!(
        run_rollout_cycle(&mut tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );

    let mut connection = connect(fixture.database_path()).await;
    assert_eq!(count(&mut connection, "normalized_events").await, 2);
    let source_revisions: Vec<String> = sqlx::query_scalar(
        "SELECT source_revision FROM normalized_events ORDER BY source_revision",
    )
    .fetch_all(&mut connection)
    .await
    .unwrap();
    assert_eq!(source_revisions, vec!["l1:5", "l1:6"]);
    let payloads: Vec<String> = sqlx::query_scalar("SELECT safe_payload FROM normalized_events")
        .fetch_all(&mut connection)
        .await
        .unwrap();
    assert!(payloads.iter().all(|payload| !payload.contains(canary)));
}

#[tokio::test]
async fn rollout_fixture_matrix_recovery() {
    let fixture = support::RolloutRecoveryFixture::new().unwrap();
    let first = support::session_meta_line(SOURCE_SESSION_ID, "2026-07-14T00:00:00.000Z");
    let second = support::session_meta_line(SOURCE_SESSION_ID, "2026-07-14T00:00:01.000Z");
    fixture.write_active(&first).unwrap();

    let (_writer, store) =
        spawn_single_writer_with_options(fixture.database_path(), WriterOptions::default())
            .await
            .unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let mut tailer = JsonlRolloutTailer::new(
        fixture.active_path(),
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    let mut sink = StoreHandleRolloutWriter::new(store, generation);
    assert!(
        run_rollout_cycle(&mut tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );

    let renamed_path = fixture.rename_active().unwrap();
    let mut renamed_tailer = JsonlRolloutTailer::new(
        &renamed_path,
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    assert!(
        run_rollout_cycle(&mut renamed_tailer, &mut sink)
            .await
            .unwrap()
            .is_none()
    );

    fixture
        .write_active(&[first.as_slice(), second.as_slice()].concat())
        .unwrap();
    let mut replacement_tailer = JsonlRolloutTailer::new(
        fixture.active_path(),
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    assert!(
        run_rollout_cycle(&mut replacement_tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        run_rollout_cycle(&mut replacement_tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );

    fixture.write_active(&first).unwrap();
    let mut truncated_tailer = JsonlRolloutTailer::new(
        fixture.active_path(),
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    assert!(
        run_rollout_cycle(&mut truncated_tailer, &mut sink)
            .await
            .unwrap()
            .is_some()
    );

    let mut restarted_tailer = JsonlRolloutTailer::new(
        fixture.active_path(),
        false,
        HashMap::new(),
        fixture.database_path(),
    );
    assert!(
        run_rollout_cycle(&mut restarted_tailer, &mut sink)
            .await
            .unwrap()
            .is_none()
    );

    let mut connection = connect(fixture.database_path()).await;
    assert_eq!(count(&mut connection, "normalized_events").await, 2);
    assert_eq!(count(&mut connection, "session_catalog").await, 1);
}

#[tokio::test]
async fn source_health_snapshot() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer_with_options(
        &database_path,
        WriterOptions {
            fault: Some(WriterFault::AfterHealthPersist),
            ..WriterOptions::default()
        },
    )
    .await
    .unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let event = support::rollout_event(1);
    let health = SourceHealthUpdate::for_event(&event);
    let cursor = backend::source::rollout_contract::RolloutCursor::new(128, 1);
    let mut connection = connect(&database_path).await;
    for query in [
        "PRAGMA table_info(rollout_source_health)",
        "PRAGMA table_info(rollout_source_observations)",
    ] {
        assert!(
            !sqlx::query(query)
                .fetch_all(&mut connection)
                .await
                .unwrap()
                .is_empty()
        );
    }
    let revision_before: i64 =
        sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
            .fetch_one(&mut connection)
            .await
            .unwrap();

    assert_eq!(
        store
            .ingest_rollout_with_health(generation, event.clone(), cursor.clone(), health.clone())
            .await,
        Err(StoreError::Database)
    );
    assert_eq!(count(&mut connection, "normalized_events").await, 0);
    assert_eq!(count(&mut connection, "session_catalog").await, 0);
    assert_eq!(count(&mut connection, "rollout_cursors").await, 0);
    assert_eq!(count(&mut connection, "rollout_source_health").await, 0);
    assert_eq!(
        count(&mut connection, "rollout_source_observations").await,
        0
    );
    let revision_after_failure: i64 =
        sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(revision_after_failure, revision_before);

    let ack = store
        .ingest_rollout_with_health(generation, event, cursor, health)
        .await
        .unwrap();
    assert_eq!(count(&mut connection, "normalized_events").await, 1);
    assert_eq!(count(&mut connection, "session_catalog").await, 1);
    assert_eq!(count(&mut connection, "rollout_cursors").await, 1);
    assert_eq!(count(&mut connection, "rollout_source_health").await, 1);
    assert_eq!(
        count(&mut connection, "rollout_source_observations").await,
        1
    );
    let observation_sequence: i64 =
        sqlx::query_scalar("SELECT observation_sequence FROM rollout_source_health")
            .fetch_one(&mut connection)
            .await
            .unwrap();
    assert_eq!(observation_sequence, 1);
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let snapshot = query.catalog_snapshot().await.unwrap();
    assert_eq!(snapshot.revision, ack.revision);
    assert_eq!(snapshot.rollout.status, HealthStatus::Active);
    assert_eq!(snapshot.rollout.lag, Lag::Reliable { lag_ms: 100 });
    assert_eq!(snapshot.sessions[0].health, snapshot.rollout);
    let replayed =
        backend::projection::session_catalog::replay_session_catalog(&mut connection, ack.revision)
            .await
            .unwrap();
    assert_eq!(replayed[0].health, snapshot.sessions[0].health);
}

#[tokio::test]
async fn rollout_warning_privacy() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) =
        spawn_single_writer_with_options(&database_path, WriterOptions::default())
            .await
            .unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let event = support::rollout_event(1);
    let source_session_id = match &event {
        NormalizedEvent::V1(event) => event.source_session_id,
    };
    let health = SourceHealthUpdate {
        source_session_id,
        status: HealthStatus::Offline,
        enabled: false,
        readable: false,
        lag: Lag::Unknown {
            reason: Some(LagUnknownReason::SourceMissing),
        },
        warning_deltas: WarningCounts {
            unknown_event: 1,
            parse_failure: 1,
            cursor_rebuild: 1,
            clock_anomaly: 1,
            source_unreadable: 1,
            source_missing: 1,
        },
        partial_reason: Some(WarningKind::SourceMissing),
        observation_state: ObservationState::Missing,
        event_at_ms: None,
        observed_at_ms: 1_720_958_400_100,
        committed_at_ms: 1_720_958_400_100,
        successful: false,
    };
    store
        .ingest_rollout_with_health(
            generation,
            event,
            backend::source::rollout_contract::RolloutCursor::new(128, 1),
            health,
        )
        .await
        .unwrap();
    let snapshot = CatalogQuery::connect(&database_path)
        .await
        .unwrap()
        .catalog_snapshot()
        .await
        .unwrap();
    let security = ProcessSecurityState::new();
    let json = serde_json::to_string(&CatalogSnapshotDto::from_db_snapshot(
        snapshot,
        "/safe/codex-home",
        &security,
    ))
    .unwrap();
    for (reason, label) in [
        ("clock_anomaly", "时钟异常"),
        ("source_unreadable", "来源不可读"),
        ("source_missing", "来源消失"),
    ] {
        assert!(json.contains(reason));
        assert!(json.contains(label));
    }
    for forbidden in [
        "PROMPT_CANARY",
        "raw rollout line",
        "/private/source",
        "physical_identity",
        "byte_offset",
    ] {
        assert!(!json.contains(forbidden));
    }
    assert!(json.contains("采集延迟：unknown（来源消失）"));
    for reason in [
        LagUnknownReason::ClockAnomaly,
        LagUnknownReason::SourceUnreadable,
        LagUnknownReason::SourceMissing,
    ] {
        let serialized = serde_json::to_value(LagDto::from(Lag::Unknown {
            reason: Some(reason),
        }))
        .unwrap();
        assert_eq!(serialized["reason"], reason.as_str());
        assert_eq!(serialized["label"], reason.label());
        assert!(
            serialized["display"]
                .as_str()
                .unwrap()
                .contains(reason.label())
        );
    }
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
        "rollout_source_health" => "SELECT COUNT(*) FROM rollout_source_health",
        "rollout_source_observations" => "SELECT COUNT(*) FROM rollout_source_observations",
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
