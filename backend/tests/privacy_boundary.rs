use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{Method, Request, StatusCode};
use backend::api::security::{ApiSecurityState, ProcessSecurityState};
use backend::api::{ApiState, api_router};
use backend::config::{database_path, ensure_private_data_permissions};
use backend::domain::normalized_event::{NormalizedEvent, SourceSessionId};
use backend::domain::session::{ScanProgress, ScanReason};
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::{
    SafeEventSink, SourceAdapter, SourceAdapterError, spawn_catalog_scanner_owner,
    spawn_managed_catalog_scanner_owner,
};
use backend::store::queries::CatalogQuery;
use backend::store::writer::spawn_single_writer;
use serde_json::json;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tempfile::TempDir;
use tokio::sync::mpsc;
use tower::ServiceExt;

const SOURCE_ID: &str = "77777777-8888-4999-8aaa-bbbbbbbbbbbb";
const TITLE_CANARY: &str = "ALLOWED_TITLE_CANARY_01";
const SHORT_PROMPT: &str = "SHORT_PROMPT_CANARY_02";
const LONG_PROMPT: &str = "LONG_PROMPT_CANARY_03_LONG_PROMPT_CANARY_03";
const REASONING: &str = "REASONING_CANARY_04";
const CODE: &str = "CODE_CANARY_05";
const DIFF: &str = "DIFF_CANARY_06";
const COMMAND_ARG: &str = "COMMAND_ARG_CANARY_07";
const TOOL_OUTPUT: &str = "TOOL_OUTPUT_CANARY_08";
const CWD_PATH: &str = "/private/CWD_PATH_CANARY_09";
const ROLLOUT_PATH: &str = "ROLLOUT_PATH_CANARY_10";

#[tokio::test]
async fn security_red_contract() {
    let root = TempDir::new().unwrap();
    ensure_private_data_permissions(root.path()).unwrap();
    let database = database_path(root.path());
    let (_writer, _store) = spawn_single_writer(&database).await.unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(root.path()).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&database).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&database)
            .read_only(true),
    )
    .await
    .unwrap();
    let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert_eq!(journal_mode, "wal");

    let process = ProcessSecurityState::new();
    let security = ApiSecurityState::new("127.0.0.1:4767", &process);
    assert_eq!(security.authority(), Some("127.0.0.1:4767"));
    assert_eq!(security.origin(), Some("http://127.0.0.1:4767"));
}

#[tokio::test]
async fn privacy_canaries_never_cross_safe_boundaries() {
    let source = TempDir::new().unwrap();
    write_privacy_fixture(source.path());

    let (event_sender, mut event_receiver) = mpsc::channel(4);
    let event_sink = SafeEventSink::new(event_sender);
    let mut direct_adapter = CodexCatalogAdapter::new(source.path());
    direct_adapter
        .scan(ScanReason::Startup, &event_sink)
        .await
        .unwrap();
    drop(event_sink);
    let event = event_receiver.recv().await.unwrap();
    assert_safe_diagnostics(&event);

    let data = TempDir::new().unwrap();
    ensure_private_data_permissions(data.path()).unwrap();
    let database = database_path(data.path());
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let (_owner, scan_handle) = spawn_managed_catalog_scanner_owner(
        Box::new(CodexCatalogAdapter::new(source.path())),
        store.clone(),
        None,
    );
    scan_handle.request(ScanReason::Startup).await.unwrap();
    let process = ProcessSecurityState::new();
    let request_security = ApiSecurityState::unrestricted(&process);
    let router = api_router(
        ApiState::new(
            query.clone(),
            store.clone(),
            scan_handle,
            source.path().to_string_lossy().into_owned(),
            process,
        ),
        request_security,
    );
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let api = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let api_text = String::from_utf8(api.to_vec()).unwrap();
    let storage = database_bytes(data.path());

    assert!(api_text.contains(TITLE_CANARY));
    assert!(api_text.contains(&source.path().to_string_lossy().into_owned()));
    assert!(contains_bytes(&storage, TITLE_CANARY.as_bytes()));
    assert!(contains_bytes(&storage, SOURCE_ID.as_bytes()));
    assert!(!contains_bytes(
        &storage,
        source.path().to_string_lossy().as_bytes()
    ));
    for forbidden in private_canaries() {
        assert!(!api_text.contains(forbidden));
        assert!(!contains_bytes(&storage, forbidden.as_bytes()));
    }
    assert!(!api_text.contains(SOURCE_ID));
    assert!(!api_text.contains(ROLLOUT_PATH));
    assert!(!api_text.contains(CWD_PATH));

    let diagnostics = capture_binary_output(source.path());
    for forbidden in
        private_canaries()
            .into_iter()
            .chain([SOURCE_ID, TITLE_CANARY, CWD_PATH, ROLLOUT_PATH])
    {
        assert!(!diagnostics.contains(forbidden));
    }

    let snapshot = query.catalog_snapshot().await.unwrap();
    store
        .delete_one(snapshot.sessions[0].record_id)
        .await
        .unwrap();
    let wal = database.with_extension("sqlite3-wal");
    if wal.exists() {
        assert_eq!(fs::metadata(wal).unwrap().len(), 0);
    }
}

#[tokio::test]
async fn mutation_rejects_invalid_authority_origin_token_and_body() {
    let root = TempDir::new().unwrap();
    let database = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database).await.unwrap();
    let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
    store.ingest(generation, observed_event()).await.unwrap();
    let query = CatalogQuery::connect(&database).await.unwrap();
    let baseline = query.catalog_snapshot().await.unwrap();
    let record_id = baseline.sessions[0].record_id.0.to_string();
    let (event_sender, _event_receiver) = mpsc::channel(1);
    let (_owner, scan_handle) =
        spawn_catalog_scanner_owner(Box::new(IdleAdapter), SafeEventSink::new(event_sender));
    let process = ProcessSecurityState::new();
    let authority = "127.0.0.1:4767";
    let origin = "http://127.0.0.1:4767";
    let token = process.mutation_token().to_owned();
    let router = api_router(
        ApiState::new(
            query.clone(),
            store,
            scan_handle,
            "/safe/root",
            process.clone(),
        ),
        ApiSecurityState::new(authority, &process),
    );

    let cases = [
        mutation_request(
            &record_id,
            "evil.example",
            origin,
            &token,
            "application/json",
            b"{}".to_vec(),
        ),
        mutation_request(
            &record_id,
            authority,
            "https://evil.example",
            &token,
            "application/json",
            b"{}".to_vec(),
        ),
        mutation_request(
            &record_id,
            authority,
            origin,
            "wrong-token",
            "application/json",
            b"{}".to_vec(),
        ),
        mutation_request(
            &record_id,
            authority,
            origin,
            &token,
            "application/x-www-form-urlencoded",
            b"{}".to_vec(),
        ),
        mutation_request(
            &record_id,
            authority,
            origin,
            &token,
            "application/json",
            vec![b'x'; 257],
        ),
        mutation_request(
            &record_id,
            authority,
            origin,
            &token,
            "application/json",
            br#"{"unexpected":true}"#.to_vec(),
        ),
    ];

    for request in cases {
        let response = router.clone().oneshot(request).await.unwrap();
        assert!(!response.status().is_success());
        assert!(
            response
                .headers()
                .get("access-control-allow-origin")
                .is_none()
        );
        let snapshot = query.catalog_snapshot().await.unwrap();
        assert_eq!(snapshot.revision, baseline.revision);
        assert_eq!(snapshot.sessions.len(), 1);
    }

    let response = router
        .oneshot(mutation_request(
            &record_id,
            authority,
            origin,
            &token,
            "application/json; charset=utf-8",
            b"{}".to_vec(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
}

fn write_privacy_fixture(root: &Path) {
    let session_dir = root.join("sessions/2026/07/14");
    fs::create_dir_all(&session_dir).unwrap();
    let mut index = File::create(root.join("session_index.jsonl")).unwrap();
    writeln!(
        index,
        "{}",
        json!({ "id": SOURCE_ID, "thread_name": TITLE_CANARY })
    )
    .unwrap();
    let rollout = session_dir.join(format!("rollout-{ROLLOUT_PATH}-{SOURCE_ID}.jsonl"));
    let mut file = File::create(rollout).unwrap();
    let lines = [
        json!({
            "timestamp": "2026-07-14T12:00:00Z",
            "type": "session_meta",
            "payload": { "id": SOURCE_ID, "timestamp": "2026-07-14T12:00:00Z", "cwd": CWD_PATH }
        }),
        json!({ "type": "event_msg", "payload": { "type": "user_message", "message": SHORT_PROMPT } }),
        json!({ "type": "event_msg", "payload": { "type": "user_message", "message": LONG_PROMPT } }),
        json!({ "type": "reasoning", "payload": { "text": REASONING } }),
        json!({ "type": "code", "payload": { "text": CODE } }),
        json!({ "type": "diff", "payload": { "text": DIFF } }),
        json!({ "type": "command", "payload": { "args": [COMMAND_ARG] } }),
        json!({ "type": "tool_output", "payload": { "output": TOOL_OUTPUT } }),
    ];
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn assert_safe_diagnostics(event: &NormalizedEvent) {
    let diagnostics = format!("{event:?} {:?}", SourceAdapterError::IncompatibleFormat);
    for forbidden in
        private_canaries()
            .into_iter()
            .chain([SOURCE_ID, TITLE_CANARY, CWD_PATH, ROLLOUT_PATH])
    {
        assert!(!diagnostics.contains(forbidden));
    }
}

fn private_canaries() -> [&'static str; 7] {
    [
        SHORT_PROMPT,
        LONG_PROMPT,
        REASONING,
        CODE,
        DIFF,
        COMMAND_ARG,
        TOOL_OUTPUT,
    ]
}

fn database_bytes(data_dir: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in fs::read_dir(data_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            bytes.extend(fs::read(path).unwrap());
        }
    }
    bytes
}

fn capture_binary_output(source: &Path) -> String {
    let data = TempDir::new().unwrap();
    let static_root = TempDir::new().unwrap();
    fs::write(static_root.path().join("index.html"), "privacy").unwrap();
    let reservation = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let mut child = Command::new(env!("CARGO_BIN_EXE_backend"))
        .env("CODEX_HOME", source)
        .env("CODEX_PROFILER_DATA_DIR", data.path())
        .env("CODEX_PROFILER_STATIC_ROOT", static_root.path())
        .env("CODEX_PROFILER_PORT", port.to_string())
        .env("CODEX_PROFILER_NO_BROWSER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    loop {
        if request_catalog(port).is_ok() {
            break;
        }
        assert!(child.try_wait().unwrap().is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    output
}

fn request_catalog(port: u16) -> std::io::Result<()> {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let mut stream = TcpStream::connect_timeout(&address.into(), Duration::from_millis(200))?;
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    write!(
        stream,
        "GET /api/v1/catalog HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    if response.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        Err(std::io::Error::other("catalog not ready"))
    }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn mutation_request(
    record_id: &str,
    authority: &str,
    origin: &str,
    token: &str,
    content_type: &str,
    body: Vec<u8>,
) -> Request<Body> {
    Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/v1/sessions/{record_id}"))
        .header(HOST, authority)
        .header(ORIGIN, origin)
        .header("x-codex-profiler-token", token)
        .header(CONTENT_TYPE, content_type)
        .header("content-length", body.len())
        .body(Body::from(body))
        .unwrap()
}

fn observed_event() -> NormalizedEvent {
    use backend::domain::normalized_event::{
        EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEventV1, SourceKind,
    };
    use backend::privacy::SafeTitle;

    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id: SourceSessionId::parse(SOURCE_ID).unwrap(),
        source_revision: "o1:1".to_owned(),
        occurred_at_ms: 1_721_307_600_000,
        observed_at_ms: 1_721_307_600_001,
        archived: false,
        safe_title: SafeTitle::from_session_index_thread_name(TITLE_CANARY),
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
