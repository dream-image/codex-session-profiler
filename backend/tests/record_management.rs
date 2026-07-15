mod support;

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, HOST};
use axum::http::{Method, Request, StatusCode};
use backend::api::security::{ApiSecurityState, ProcessSecurityState};
use backend::api::{ApiState, api_router};
use backend::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use backend::domain::session::{ScanGeneration, ScanProgress, ScanReason, ScanState};
use backend::privacy::SafeTitle;
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::{
    SafeEventSink, SourceAdapter, SourceAdapterError, spawn_managed_catalog_scanner_owner,
};
use backend::store::queries::CatalogQuery;
use backend::store::writer::spawn_single_writer;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tempfile::TempDir;
use tokio::sync::{mpsc, oneshot};
use tower::ServiceExt;

use support::{SyntheticCodexHome, assert_source_tree_unchanged};

const FIRST_SOURCE_ID: &str = "11111111-2222-4333-8444-555555555555";
const SECOND_SOURCE_ID: &str = "22222222-3333-4444-8555-666666666666";

#[tokio::test]
async fn stale_ingest_delete_does_not_recreate_session() {
    let root = TempDir::new().unwrap();
    let database = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(generation, observed_event(FIRST_SOURCE_ID, 1, "Original"))
        .await
        .unwrap();
    let before = query.catalog_snapshot().await.unwrap();
    let record_id = before.sessions[0].record_id;
    let (ready_sender, ready_receiver) = oneshot::channel();
    let (release_sender, release_receiver) = oneshot::channel();
    let stale_store = store.clone();
    let stale_ingest = tokio::spawn(async move {
        ready_sender.send(()).unwrap();
        release_receiver.await.unwrap();
        stale_store
            .ingest(
                generation,
                observed_event(FIRST_SOURCE_ID, 2, "Stale update"),
            )
            .await
            .unwrap()
    });
    ready_receiver.await.unwrap();

    let deleted = store.delete_one(record_id).await.unwrap();
    release_sender.send(()).unwrap();
    let stale = stale_ingest.await.unwrap();
    let after = query.catalog_snapshot().await.unwrap();

    assert_eq!(stale.revision, deleted.revision);
    assert_eq!(after.revision, deleted.revision);
    assert!(after.sessions.is_empty());
    assert_eq!(after.ignored.len(), 1);
    assert_eq!(fact_count(&database).await, 0);
}

#[tokio::test]
async fn stale_ingest_clear_does_not_recreate_sessions() {
    let root = TempDir::new().unwrap();
    let database = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(generation, observed_event(FIRST_SOURCE_ID, 1, "First"))
        .await
        .unwrap();
    store
        .ingest(generation, observed_event(SECOND_SOURCE_ID, 1, "Second"))
        .await
        .unwrap();
    let (entered_sender, mut entered_receiver) = mpsc::unbounded_channel();
    let (scan_release_sender, scan_release_receiver) = mpsc::unbounded_channel();
    let adapter = Box::new(BarrierAdapter {
        calls: 0,
        entered: entered_sender,
        release: scan_release_receiver,
        emit: false,
    });
    let (_owner, handle) = spawn_managed_catalog_scanner_owner(adapter, store.clone(), None);
    let first_scan = handle.enqueue(ScanReason::Rescan).await.unwrap();
    assert_eq!(entered_receiver.recv().await.unwrap(), 1);
    let expected = query.catalog_snapshot().await.unwrap();
    let active_generation = scan_generation(&expected.scan);
    let process = ProcessSecurityState::new();
    let router = api_router(
        ApiState::new(
            query.clone(),
            store.clone(),
            handle,
            "/safe/root",
            process.clone(),
        ),
        ApiSecurityState::unrestricted(&process),
    );
    let (ready_sender, ready_receiver) = oneshot::channel();
    let (stale_release_sender, stale_release_receiver) = oneshot::channel();
    let stale_store = store.clone();
    let stale_ingest = tokio::spawn(async move {
        ready_sender.send(()).unwrap();
        stale_release_receiver.await.unwrap();
        stale_store
            .ingest(
                active_generation,
                observed_event(FIRST_SOURCE_ID, 2, "Stale after clear"),
            )
            .await
            .unwrap()
    });
    ready_receiver.await.unwrap();
    let clearing_router = router.clone();
    let clear_request = json_request(
        Method::POST,
        "/api/v1/sessions/clear",
        json!({
            "confirmation": "清空",
            "expectedRevision": expected.revision,
            "expectedCount": expected.sessions.len(),
        }),
    );
    let clearing =
        tokio::spawn(async move { clearing_router.oneshot(clear_request).await.unwrap() });
    tokio::task::yield_now().await;
    assert!(!clearing.is_finished());

    scan_release_sender.send(()).unwrap();
    first_scan.wait().await.unwrap();
    let conflict = clearing.await.unwrap();
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    let conflict_body = response_json(conflict).await;
    let latest = query.catalog_snapshot().await.unwrap();
    assert_eq!(conflict_body["currentRevision"], latest.revision);
    assert_eq!(conflict_body["currentCount"], 2);
    assert_eq!(latest.sessions.len(), 2);
    assert!(latest.ignored.is_empty());

    let committed = router
        .oneshot(json_request(
            Method::POST,
            "/api/v1/sessions/clear",
            json!({
                "confirmation": "清空",
                "expectedRevision": latest.revision,
                "expectedCount": latest.sessions.len(),
            }),
        ))
        .await
        .unwrap();
    assert_eq!(committed.status(), StatusCode::OK);
    let committed_body = response_json(committed).await;
    stale_release_sender.send(()).unwrap();
    let stale = stale_ingest.await.unwrap();
    let after = query.catalog_snapshot().await.unwrap();

    assert_eq!(committed_body["clearedCount"], 2);
    assert_eq!(stale.revision, committed_body["revision"]);
    assert_eq!(after.revision, committed_body["revision"]);
    assert!(after.sessions.is_empty());
    assert_eq!(after.ignored.len(), 2);
    assert_eq!(fact_count(&database).await, 0);
}

#[tokio::test]
async fn mid_scan_restore_waits_for_next_generation() {
    let root = TempDir::new().unwrap();
    let database = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store
        .ingest(generation, observed_event(FIRST_SOURCE_ID, 1, "Restored"))
        .await
        .unwrap();
    let record_id = query.catalog_snapshot().await.unwrap().sessions[0].record_id;
    store.delete_one(record_id).await.unwrap();
    let ignored_id = query.catalog_snapshot().await.unwrap().ignored[0].ignored_id;
    let (entered_sender, mut entered_receiver) = mpsc::unbounded_channel();
    let (release_sender, release_receiver) = mpsc::unbounded_channel();
    let adapter = Box::new(BarrierAdapter {
        calls: 0,
        entered: entered_sender,
        release: release_receiver,
        emit: true,
    });
    let (_owner, handle) = spawn_managed_catalog_scanner_owner(adapter, store.clone(), None);
    let first_scan = handle.enqueue(ScanReason::Rescan).await.unwrap();
    assert_eq!(entered_receiver.recv().await.unwrap(), 1);
    wait_for_scanning(&query, 1).await;
    let first_generation = scan_generation(&query.catalog_snapshot().await.unwrap().scan);
    let process = ProcessSecurityState::new();
    let router = api_router(
        ApiState::new(query.clone(), store, handle, "/safe/root", process.clone()),
        ApiSecurityState::unrestricted(&process),
    );
    let restoring_router = router.clone();
    let restore_request = json_request(
        Method::POST,
        &format!("/api/v1/ignored/{}/restore", ignored_id.0),
        json!({}),
    );
    let restoring =
        tokio::spawn(async move { restoring_router.oneshot(restore_request).await.unwrap() });
    wait_for_ignored_count(&query, 0).await;
    assert!(!restoring.is_finished());

    release_sender.send(()).unwrap();
    first_scan.wait().await.unwrap();
    assert!(!restoring.is_finished());
    assert_eq!(entered_receiver.recv().await.unwrap(), 2);
    wait_for_scanning(&query, 1).await;
    let second_generation = scan_generation(&query.catalog_snapshot().await.unwrap().scan);
    assert!(second_generation > first_generation);
    assert!(!restoring.is_finished());

    release_sender.send(()).unwrap();
    let response = restoring.await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert_eq!(body["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(body["ignored"].as_array().unwrap().len(), 0);
    assert_eq!(body["scan"]["state"], "complete");
    assert_eq!(body["scan"]["generation"], second_generation.0);
}

#[tokio::test]
async fn source_immutable_across_management() {
    let fixture = SyntheticCodexHome::with_explicit_title_and_prompt_canary().unwrap();
    let before = fixture.source_snapshot().clone();
    let database = fixture.data_dir().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let (_owner, handle) = spawn_managed_catalog_scanner_owner(
        Box::new(CodexCatalogAdapter::new(fixture.codex_home())),
        store.clone(),
        None,
    );
    handle.request(ScanReason::Startup).await.unwrap();
    let process = ProcessSecurityState::new();
    let state = ApiState::new(
        query.clone(),
        store,
        handle,
        fixture.codex_home().to_string_lossy().into_owned(),
        process.clone(),
    );
    let protected = api_router(
        state.clone(),
        ApiSecurityState::new("127.0.0.1:4767", &process),
    );
    let local_id = query.catalog_snapshot().await.unwrap().sessions[0].record_id;
    for (method, path, body) in [
        (
            Method::DELETE,
            format!("/api/v1/sessions/{}", local_id.0),
            json!({}),
        ),
        (
            Method::POST,
            "/api/v1/sessions/clear".to_owned(),
            json!({"confirmation":"清空","expectedRevision":0,"expectedCount":0}),
        ),
        (
            Method::POST,
            format!("/api/v1/ignored/{}/restore", uuid::Uuid::new_v4()),
            json!({}),
        ),
    ] {
        let mut request = json_request(method, &path, body);
        request
            .headers_mut()
            .insert(HOST, "evil.example".parse().unwrap());
        let response = protected.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let router = api_router(state, ApiSecurityState::unrestricted(&process));
    let deleted = router
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            &format!("/api/v1/sessions/{}", local_id.0),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let ignored_id = query.catalog_snapshot().await.unwrap().ignored[0].ignored_id;
    let restored = router
        .clone()
        .oneshot(json_request(
            Method::POST,
            &format!("/api/v1/ignored/{}/restore", ignored_id.0),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(restored.status(), StatusCode::OK);
    let restored_text = response_text(restored).await;
    assert!(!restored_text.contains(fixture.source_session_id()));
    assert!(!restored_text.contains("rollout-"));
    let latest = query.catalog_snapshot().await.unwrap();
    let cleared = router
        .oneshot(json_request(
            Method::POST,
            "/api/v1/sessions/clear",
            json!({
                "confirmation": "清空",
                "expectedRevision": latest.revision,
                "expectedCount": latest.sessions.len(),
            }),
        ))
        .await
        .unwrap();
    assert_eq!(cleared.status(), StatusCode::OK);
    assert_source_tree_unchanged(&fixture, &before);
}

struct BarrierAdapter {
    calls: u64,
    entered: mpsc::UnboundedSender<u64>,
    release: mpsc::UnboundedReceiver<()>,
    emit: bool,
}

#[async_trait]
impl SourceAdapter for BarrierAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        self.calls += 1;
        if self.emit {
            sink.send(observed_event(FIRST_SOURCE_ID, 1, "Restored"))
                .await?;
        }
        self.entered.send(self.calls).unwrap();
        self.release.recv().await.unwrap();
        Ok(ScanProgress {
            examined: u64::from(self.emit),
            discovered: u64::from(self.emit),
        })
    }
}

fn observed_event(id: &str, revision: u64, title: &str) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id: SourceSessionId::parse(id).unwrap(),
        source_revision: format!("o1:{revision}"),
        occurred_at_ms: 1_720_958_400_000,
        observed_at_ms: 1_720_958_400_100 + revision as i64,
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

fn json_request(method: Method, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

async fn response_json(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 64 * 1024).await.unwrap()).unwrap()
}

async fn response_text(response: axum::response::Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

fn scan_generation(state: &ScanState) -> ScanGeneration {
    match state {
        ScanState::Resolving { generation, .. }
        | ScanState::Enumerating { generation, .. }
        | ScanState::Scanning { generation, .. }
        | ScanState::Complete { generation, .. }
        | ScanState::MissingDirectory { generation, .. }
        | ScanState::NoSessions { generation, .. }
        | ScanState::PermissionDenied { generation, .. }
        | ScanState::IncompatibleFormat { generation, .. } => *generation,
    }
}

async fn wait_for_scanning(query: &CatalogQuery, discovered: u64) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let snapshot = query.catalog_snapshot().await.unwrap();
            if matches!(
                snapshot.scan,
                ScanState::Scanning { progress, .. } if progress.discovered == discovered
            ) {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn wait_for_ignored_count(query: &CatalogQuery, expected: usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if query.catalog_snapshot().await.unwrap().ignored.len() == expected {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn fact_count(database: &Path) -> i64 {
    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(database)
            .read_only(true),
    )
    .await
    .unwrap();
    sqlx::query_scalar("SELECT COUNT(*) FROM normalized_events")
        .fetch_one(&mut connection)
        .await
        .unwrap()
}
