use std::path::Path;

use backend::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use backend::domain::session::ScanReason;
use backend::otlp::OtlpEvidence;
use backend::store::writer::spawn_single_writer;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tempfile::TempDir;

#[tokio::test]
async fn otlp_late_match_is_idempotent() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let source_session_id = SourceSessionId::parse("11111111-2222-4333-8444-555555555555").unwrap();

    let first = store
        .ingest_otlp(
            vec![evidence(source_session_id, "otlp:test")],
            1_700_000_000_100,
        )
        .await
        .unwrap();
    assert_eq!(first.unmatched_records, 1);

    let event = NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id,
        source_revision: "o1:1".to_owned(),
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
    });
    store.ingest(generation, event).await.unwrap();

    let mut reader = connect(&database_path).await;
    let state: String =
        sqlx::query_scalar("SELECT match_state FROM otlp_evidence WHERE fingerprint = 'otlp:test'")
            .fetch_one(&mut reader)
            .await
            .unwrap();
    assert_eq!(state, "matched");
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM app_state WHERE singleton_id = 1")
        .fetch_one(&mut reader)
        .await
        .unwrap();

    let duplicate = store
        .ingest_otlp(
            vec![evidence(source_session_id, "otlp:test")],
            1_700_000_000_200,
        )
        .await
        .unwrap();
    assert_eq!(duplicate.revision, revision as u64);
    assert_eq!(duplicate.matched_records, 1);
}

#[tokio::test]
async fn otlp_does_not_cross_session_identity() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    let first = SourceSessionId::parse("11111111-2222-4333-8444-555555555555").unwrap();
    let second = SourceSessionId::parse("66666666-7777-4888-8999-000000000000").unwrap();
    store
        .ingest(generation, observed_event(first))
        .await
        .unwrap();

    let summary = store
        .ingest_otlp(vec![evidence(second, "otlp:other")], 1_700_000_000_100)
        .await
        .unwrap();
    assert_eq!(summary.unmatched_records, 1);
    assert_eq!(summary.matched_records, 0);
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

fn evidence(source_session_id: SourceSessionId, fingerprint: &str) -> OtlpEvidence {
    OtlpEvidence {
        fingerprint: fingerprint.to_owned(),
        source_session_id: Some(source_session_id),
        conversation_id: None,
        turn_id: None,
        item_id: None,
        call_id: Some("call-1".to_owned()),
        event_name: "codex.api_request".to_owned(),
        tool_kind: None,
        status: Some("ok".to_owned()),
        duration_ms: Some(42),
        occurred_at_ms: 1_700_000_000_000,
        observed_at_ms: 1_700_000_000_100,
    }
}

fn observed_event(source_session_id: SourceSessionId) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id,
        source_revision: "o1:1".to_owned(),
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
