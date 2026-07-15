use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use backend::api::security::{ApiSecurityState, ProcessSecurityState};
use backend::api::{ApiState, api_router};
use backend::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use backend::domain::session::{ScanProgress, ScanReason, ScanState};
use backend::privacy::SafeTitle;
use backend::source::{
    SafeEventSink, SourceAdapter, SourceAdapterError, spawn_catalog_scanner_owner,
};
use backend::store::queries::{CatalogDbSnapshot, CatalogQuery};
use backend::store::writer::{
    PreCommitBarrier, WriterOptions, spawn_single_writer, spawn_single_writer_with_options,
};
use serde_json::Value;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, Row, SqliteConnection};
use tempfile::TempDir;
use tokio::sync::{mpsc, oneshot};
use tower::ServiceExt;

const FIRST_SOURCE_ID: &str = "11111111-2222-4333-8444-555555555555";
const SECOND_SOURCE_ID: &str = "22222222-3333-4444-8555-666666666666";

#[tokio::test]
async fn terminal_commit_interleaving() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (entered_sender, entered_receiver) = oneshot::channel();
    let (release_sender, release_receiver) = oneshot::channel();
    let barrier = Arc::new(TerminalBarrier {
        entered: Mutex::new(Some(entered_sender)),
        release: Mutex::new(Some(release_receiver)),
    });
    let (_writer, store) = spawn_single_writer_with_options(
        &database_path,
        WriterOptions {
            pre_commit_barrier: barrier,
            fault: None,
        },
    )
    .await
    .unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(
            generation,
            observed_event(FIRST_SOURCE_ID, 1, "Atomic catalog"),
        )
        .await
        .unwrap();
    let progress = ScanProgress {
        examined: 1,
        discovered: 1,
    };
    store
        .update_scan_progress(
            generation,
            ScanState::Scanning {
                generation,
                progress,
            },
        )
        .await
        .unwrap();
    let previous = query.catalog_snapshot().await.unwrap();
    let previous_head = storage_head(&database_path).await;

    let completing_store = store.clone();
    let completion = tokio::spawn(async move {
        completing_store
            .complete_scan(
                generation,
                ScanState::Complete {
                    generation,
                    progress,
                },
            )
            .await
            .unwrap()
    });
    entered_receiver.await.unwrap();

    let during = query.catalog_snapshot().await.unwrap();
    let during_head = storage_head(&database_path).await;
    assert_snapshot_eq(&during, &previous);
    assert_eq!(during_head, previous_head);
    assert!(!completion.is_finished());

    release_sender.send(()).unwrap();
    let committed = completion.await.unwrap();
    let next = query.catalog_snapshot().await.unwrap();
    let next_head = storage_head(&database_path).await;

    assert_eq!(next.revision, committed.revision);
    assert_eq!(next.revision, previous.revision + 1);
    assert!(next.sessions == previous.sessions);
    assert_eq!(next.ignored, previous.ignored);
    assert_eq!(
        next.scan,
        ScanState::Complete {
            generation,
            progress,
        }
    );
    assert_eq!(next_head.revision, committed.revision);
    assert_eq!(next_head.completed_generation, generation.0);
    assert_eq!(next_head.scan_state, "complete");
}

#[tokio::test]
async fn stale_generation_is_noop() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let stale_generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(
            stale_generation,
            observed_event(FIRST_SOURCE_ID, 1, "Retained session"),
        )
        .await
        .unwrap();
    let completed_progress = ScanProgress {
        examined: 1,
        discovered: 1,
    };
    store
        .complete_scan(
            stale_generation,
            ScanState::Complete {
                generation: stale_generation,
                progress: completed_progress,
            },
        )
        .await
        .unwrap();
    let current_generation = store.begin_scan(ScanReason::Rescan).await.unwrap();
    let baseline = query.catalog_snapshot().await.unwrap();
    let baseline_head = storage_head(&database_path).await;

    let candidate_ack = store
        .ingest(
            stale_generation,
            observed_event(SECOND_SOURCE_ID, 1, "Stale candidate"),
        )
        .await
        .unwrap();
    assert_eq!(candidate_ack.revision, baseline.revision);
    assert_storage_unchanged(&query, &database_path, &baseline, &baseline_head).await;

    let stale_progress = ScanProgress {
        examined: 99,
        discovered: 99,
    };
    let progress_ack = store
        .update_scan_progress(
            stale_generation,
            ScanState::Scanning {
                generation: stale_generation,
                progress: stale_progress,
            },
        )
        .await
        .unwrap();
    assert_eq!(progress_ack.revision, baseline.revision);
    assert_storage_unchanged(&query, &database_path, &baseline, &baseline_head).await;

    let terminal_ack = store
        .complete_scan(
            stale_generation,
            ScanState::Complete {
                generation: stale_generation,
                progress: stale_progress,
            },
        )
        .await
        .unwrap();
    assert_eq!(terminal_ack.revision, baseline.revision);
    assert_storage_unchanged(&query, &database_path, &baseline, &baseline_head).await;

    let retained_record_id = baseline.sessions[0].record_id;
    store.delete_one(retained_record_id).await.unwrap();
    let ignored_baseline = query.catalog_snapshot().await.unwrap();
    let ignored_head = storage_head(&database_path).await;
    let ignored_ack = store
        .ingest(
            current_generation,
            observed_event(FIRST_SOURCE_ID, 2, "Must remain ignored"),
        )
        .await
        .unwrap();
    assert_eq!(ignored_ack.revision, ignored_baseline.revision);
    assert_storage_unchanged(&query, &database_path, &ignored_baseline, &ignored_head).await;
}

#[tokio::test]
async fn snapshot_endpoint_single_revision() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(
            generation,
            observed_event(FIRST_SOURCE_ID, 1, "Endpoint catalog"),
        )
        .await
        .unwrap();
    let progress = ScanProgress {
        examined: 1,
        discovered: 1,
    };
    let committed = store
        .complete_scan(
            generation,
            ScanState::Complete {
                generation,
                progress,
            },
        )
        .await
        .unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let (event_sender, _event_receiver) = mpsc::channel(1);
    let (_owner, scan_handle) =
        spawn_catalog_scanner_owner(Box::new(IdleAdapter), SafeEventSink::new(event_sender));
    let security = ProcessSecurityState::new();
    let router = api_router(
        ApiState::new(
            query,
            store,
            scan_handle,
            "/safe/codex-home",
            security.clone(),
        ),
        ApiSecurityState::unrestricted(&security),
    );

    let (catalog, serialized) = get_catalog(router.clone()).await;
    assert_eq!(catalog["revision"], committed.revision);
    assert_eq!(catalog["scan"]["state"], "complete");
    assert_eq!(catalog["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(catalog["serverInstanceId"], security.server_instance_id());
    assert_eq!(catalog["mutationToken"], security.mutation_token());
    assert_eq!(serialized.matches("\"revision\"").count(), 1);

    for path in ["/api/v1/bootstrap", "/api/v1/sessions"] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn server_instance_rotates_runtime_token() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    store.begin_scan(ScanReason::Startup).await.unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let (event_sender, _event_receiver) = mpsc::channel(1);
    let (_owner, scan_handle) =
        spawn_catalog_scanner_owner(Box::new(IdleAdapter), SafeEventSink::new(event_sender));
    let first_security = ProcessSecurityState::new();
    let first_request_security = ApiSecurityState::unrestricted(&first_security);
    let first_router = api_router(
        ApiState::new(
            query.clone(),
            store.clone(),
            scan_handle.clone(),
            "/safe/codex-home",
            first_security,
        ),
        first_request_security,
    );
    let second_security = ProcessSecurityState::new();
    let second_request_security = ApiSecurityState::unrestricted(&second_security);
    let second_router = api_router(
        ApiState::new(
            query,
            store,
            scan_handle,
            "/safe/codex-home",
            second_security,
        ),
        second_request_security,
    );

    let (first, _) = get_catalog(first_router.clone()).await;
    let (first_again, _) = get_catalog(first_router).await;
    let (second, _) = get_catalog(second_router).await;

    assert_eq!(first["revision"], second["revision"]);
    assert_eq!(first["serverInstanceId"], first_again["serverInstanceId"]);
    assert_eq!(first["mutationToken"], first_again["mutationToken"]);
    assert_ne!(first["serverInstanceId"], second["serverInstanceId"]);
    assert_ne!(first["mutationToken"], second["mutationToken"]);
}

struct TerminalBarrier {
    entered: Mutex<Option<oneshot::Sender<()>>>,
    release: Mutex<Option<oneshot::Receiver<()>>>,
}

#[async_trait]
impl PreCommitBarrier for TerminalBarrier {
    async fn before_terminal_commit(&self) {
        self.entered
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .send(())
            .unwrap();
        let release = self.release.lock().unwrap().take().unwrap();
        release.await.unwrap();
    }
}

struct IdleAdapter;

#[async_trait]
impl SourceAdapter for IdleAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        _sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        Ok(ScanProgress::default())
    }
}

#[derive(Debug, PartialEq, Eq)]
struct StorageHead {
    revision: u64,
    accepted_generation: u64,
    completed_generation: u64,
    generation_fence: u64,
    scan_state: String,
    scan_generation: u64,
    scan_examined: u64,
    scan_discovered: u64,
    event_count: u64,
    session_count: u64,
    ignored_count: u64,
}

async fn storage_head(database_path: &Path) -> StorageHead {
    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(database_path)
            .read_only(true),
    )
    .await
    .unwrap();
    let row = sqlx::query(
        "SELECT revision, accepted_generation, completed_generation, generation_fence, scan_state, scan_generation, scan_examined, scan_discovered, (SELECT COUNT(*) FROM normalized_events) AS event_count, (SELECT COUNT(*) FROM session_catalog) AS session_count, (SELECT COUNT(*) FROM ignored_sessions) AS ignored_count FROM app_state WHERE singleton_id = 1",
    )
    .fetch_one(&mut connection)
    .await
    .unwrap();
    StorageHead {
        revision: read_u64(&row, "revision"),
        accepted_generation: read_u64(&row, "accepted_generation"),
        completed_generation: read_u64(&row, "completed_generation"),
        generation_fence: read_u64(&row, "generation_fence"),
        scan_state: row.try_get("scan_state").unwrap(),
        scan_generation: read_u64(&row, "scan_generation"),
        scan_examined: read_u64(&row, "scan_examined"),
        scan_discovered: read_u64(&row, "scan_discovered"),
        event_count: read_u64(&row, "event_count"),
        session_count: read_u64(&row, "session_count"),
        ignored_count: read_u64(&row, "ignored_count"),
    }
}

fn read_u64(row: &sqlx::sqlite::SqliteRow, column: &str) -> u64 {
    u64::try_from(row.try_get::<i64, _>(column).unwrap()).unwrap()
}

async fn assert_storage_unchanged(
    query: &CatalogQuery,
    database_path: &Path,
    expected_snapshot: &CatalogDbSnapshot,
    expected_head: &StorageHead,
) {
    let actual_snapshot = query.catalog_snapshot().await.unwrap();
    assert_snapshot_eq(&actual_snapshot, expected_snapshot);
    assert_eq!(&storage_head(database_path).await, expected_head);
}

fn assert_snapshot_eq(actual: &CatalogDbSnapshot, expected: &CatalogDbSnapshot) {
    assert_eq!(actual.revision, expected.revision);
    assert_eq!(actual.scan, expected.scan);
    assert!(actual.sessions == expected.sessions);
    assert_eq!(actual.ignored, expected.ignored);
}

async fn get_catalog(router: Router) -> (Value, String) {
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    let serialized = String::from_utf8(body.to_vec()).unwrap();
    let value = serde_json::from_slice(&body).unwrap();
    (value, serialized)
}

fn observed_event(source_id: &str, source_revision: u64, title: &str) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id: SourceSessionId::parse(source_id).unwrap(),
        source_revision: format!("o1:{source_revision}"),
        occurred_at_ms: 1_720_958_400_000 + source_revision as i64,
        observed_at_ms: 1_720_958_400_100 + source_revision as i64,
        archived: false,
        safe_title: SafeTitle::from_session_index_thread_name(title),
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
