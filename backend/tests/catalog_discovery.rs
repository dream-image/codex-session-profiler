mod support;

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use backend::app::start_app_with_adapter;
use backend::config::{AppConfig, resolve_codex_home_from};
use backend::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use backend::domain::session::{ScanProgress, ScanReason, ScanState};
use backend::privacy::SafeTitle;
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::{
    SafeEventSink, SourceAdapter, SourceAdapterError, spawn_managed_catalog_scanner_owner,
};
use backend::store::queries::{CatalogDbSnapshot, CatalogQuery};
use backend::store::writer::spawn_single_writer;
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::{mpsc, oneshot};

use support::CatalogSourceFixture;

const ACTIVE_ID: &str = "11111111-2222-4333-8444-555555555555";
const SECOND_ID: &str = "22222222-3333-4444-8555-666666666666";
const ARCHIVED_ID: &str = "33333333-4444-4555-8666-777777777777";
const COLLISION_A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const COLLISION_B: &str = "aaaaaaaa-2222-4222-8222-222222222222";
const PROMPT_CANARY: &str = "SHORT_PROMPT_MUST_NOT_BECOME_TITLE";

#[tokio::test]
async fn adapter_discovers_plain_and_zstd_sessions_active_first() {
    let fixture = CatalogSourceFixture::new().unwrap();
    fixture.append_title(ACTIVE_ID, "Older active").unwrap();
    fixture.append_title(SECOND_ID, "Newer active").unwrap();
    fixture.append_title(ARCHIVED_ID, "Archived").unwrap();
    let older = fixture
        .write_active(ACTIVE_ID, "2026-07-14T12:00:00Z", None)
        .unwrap();
    let newer = fixture
        .write_active(SECOND_ID, "2026-07-14T13:00:00Z", None)
        .unwrap();
    fixture
        .write_archived_zstd(ARCHIVED_ID, "2026-07-13T12:00:00Z")
        .unwrap();
    fs::File::options()
        .write(true)
        .open(&older)
        .unwrap()
        .set_times(
            fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1)),
        )
        .unwrap();
    fs::File::options()
        .write(true)
        .open(&newer)
        .unwrap()
        .set_times(
            fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(2)),
        )
        .unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = fixture.root().join("outside.jsonl");
        fs::write(&outside, b"not scanned").unwrap();
        symlink(
            &outside,
            fixture
                .root()
                .join("sessions/2026/07/14/rollout-symlink.jsonl"),
        )
        .unwrap();
    }

    let resolved = resolve_codex_home_from(Some(fixture.root().to_path_buf()), None).unwrap();
    assert_eq!(resolved, fixture.root().canonicalize().unwrap());
    let (progress, events) = collect_events(CodexCatalogAdapter::new(resolved)).await;

    assert_eq!(progress.examined, 3);
    assert_eq!(progress.discovered, 3);
    assert_eq!(events.len(), 3);
    let archived = events
        .iter()
        .map(|event| match event {
            NormalizedEvent::V1(event) => event.archived,
        })
        .collect::<Vec<_>>();
    assert_eq!(archived, vec![false, false, true]);
    let titles = events
        .iter()
        .map(|event| match event {
            NormalizedEvent::V1(event) => event.safe_title.as_ref().unwrap().as_str(),
        })
        .collect::<Vec<_>>();
    assert_eq!(titles, vec!["Newer active", "Older active", "Archived"]);
}

#[tokio::test]
async fn adapter_reports_four_terminal_states_and_partial_results() {
    let home = TempDir::new().unwrap();
    let missing = resolve_codex_home_from(None, Some(home.path().to_path_buf())).unwrap();
    assert!(missing.is_absolute());
    assert_eq!(missing, home.path().join(".codex"));
    let (_, snapshot) = terminal_snapshot(Box::new(CodexCatalogAdapter::new(&missing))).await;
    assert!(matches!(snapshot.scan, ScanState::MissingDirectory { .. }));

    let empty = CatalogSourceFixture::new().unwrap();
    let (result, snapshot) =
        terminal_snapshot(Box::new(CodexCatalogAdapter::new(empty.root()))).await;
    assert_eq!(result.unwrap(), ScanProgress::default());
    assert!(matches!(snapshot.scan, ScanState::NoSessions { .. }));

    let incompatible = CatalogSourceFixture::new().unwrap();
    incompatible.write_invalid_active("invalid").unwrap();
    let (result, snapshot) =
        terminal_snapshot(Box::new(CodexCatalogAdapter::new(incompatible.root()))).await;
    assert_eq!(result.unwrap_err(), SourceAdapterError::IncompatibleFormat);
    assert!(matches!(
        snapshot.scan,
        ScanState::IncompatibleFormat { .. }
    ));

    let permission = CatalogSourceFixture::new().unwrap();
    fs::create_dir_all(permission.root().join("sessions")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            permission.root().join("sessions"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let (result, snapshot) =
            terminal_snapshot(Box::new(CodexCatalogAdapter::new(permission.root()))).await;
        fs::set_permissions(
            permission.root().join("sessions"),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        assert_eq!(result.unwrap_err(), SourceAdapterError::PermissionDenied);
        assert!(matches!(snapshot.scan, ScanState::PermissionDenied { .. }));
    }

    let partial = CatalogSourceFixture::new().unwrap();
    partial
        .write_active(ACTIVE_ID, "2026-07-14T12:00:00Z", None)
        .unwrap();
    partial.write_invalid_active("malformed").unwrap();
    partial.write_oversized_active("oversized").unwrap();
    let (result, snapshot) =
        terminal_snapshot(Box::new(CodexCatalogAdapter::new(partial.root()))).await;
    assert_eq!(result.unwrap().discovered, 1);
    assert_eq!(snapshot.sessions.len(), 1);
    assert!(matches!(
        snapshot.scan,
        ScanState::Complete {
            progress: ScanProgress {
                examined: 3,
                discovered: 1
            },
            ..
        }
    ));
}

#[tokio::test]
async fn title_privacy_uses_explicit_index_or_non_content_fallback() {
    let fixture = CatalogSourceFixture::new().unwrap();
    fixture.append_title(COLLISION_A, "Old title").unwrap();
    fixture.append_title(COLLISION_A, "Latest title").unwrap();
    fixture
        .write_active(COLLISION_A, "2026-07-14T12:00:00Z", Some(PROMPT_CANARY))
        .unwrap();
    fixture
        .write_active(COLLISION_B, "2026-07-14T13:00:00Z", Some(PROMPT_CANARY))
        .unwrap();

    let (result, snapshot) =
        terminal_snapshot(Box::new(CodexCatalogAdapter::new(fixture.root()))).await;
    assert_eq!(result.unwrap().discovered, 2);
    assert_eq!(snapshot.sessions.len(), 2);
    let explicit = snapshot
        .sessions
        .iter()
        .find(|session| session.has_explicit_title)
        .unwrap();
    let fallback = snapshot
        .sessions
        .iter()
        .find(|session| !session.has_explicit_title)
        .unwrap();

    assert_eq!(explicit.display_title, "Latest title");
    assert_eq!(explicit.short_id, "aaaaaaaa1111");
    assert_eq!(fallback.short_id, "aaaaaaaa2222");
    assert!(fallback.display_title.ends_with("aaaaaaaa2222"));
    assert!(!fallback.display_title.contains(PROMPT_CANARY));
}

#[tokio::test]
async fn generation_rescan_waits_for_next_full_generation() {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let (entered_sender, mut entered_receiver) = mpsc::unbounded_channel();
    let (release_sender, release_receiver) = mpsc::unbounded_channel();
    let adapter = Box::new(GenerationBarrierAdapter {
        calls: 0,
        entered: entered_sender,
        release: release_receiver,
    });
    let (_owner, handle) = spawn_managed_catalog_scanner_owner(adapter, store, None);

    let first = handle.enqueue(ScanReason::Startup).await.unwrap();
    assert_eq!(entered_receiver.recv().await.unwrap(), 1);
    let second = handle.enqueue(ScanReason::Rescan).await.unwrap();
    release_sender.send(()).unwrap();
    first.wait().await.unwrap();
    assert_eq!(entered_receiver.recv().await.unwrap(), 2);
    let snapshot = query.catalog_snapshot().await.unwrap();
    assert!(matches!(
        snapshot.scan,
        ScanState::Enumerating { generation, .. } if generation.0 == 2
    ));

    let second_task = tokio::spawn(second.wait());
    assert!(!second_task.is_finished());
    release_sender.send(()).unwrap();
    second_task.await.unwrap().unwrap();
    let snapshot = query.catalog_snapshot().await.unwrap();
    assert!(matches!(
        snapshot.scan,
        ScanState::NoSessions { generation, .. } if generation.0 == 2
    ));
}

#[tokio::test]
async fn startup_api_returns_progress_and_partial_sessions_before_scan_finishes() {
    let codex_home = TempDir::new().unwrap();
    let data_dir = TempDir::new().unwrap();
    let static_root = TempDir::new().unwrap();
    fs::write(static_root.path().join("index.html"), "catalog").unwrap();
    let (entered_sender, entered_receiver) = oneshot::channel();
    let (release_sender, release_receiver) = oneshot::channel();
    let adapter = Box::new(PartialBarrierAdapter {
        entered: Some(entered_sender),
        release: Some(release_receiver),
    });
    let config = AppConfig {
        codex_home: codex_home.path().to_path_buf(),
        data_dir: data_dir.path().to_path_buf(),
        static_root: static_root.path().to_path_buf(),
        port: 0,
        open_browser: false,
        otlp_enabled: false,
    };
    let runtime = start_app_with_adapter(config, adapter).await.unwrap();
    entered_receiver.await.unwrap();

    let address = runtime.local_addr();
    let snapshot = tokio::time::timeout(Duration::from_secs(2), async move {
        loop {
            let response = tokio::task::spawn_blocking(move || get_json(address))
                .await
                .unwrap();
            if response["scan"]["state"] == "scanning"
                && response["scan"]["progress"]["discovered"] == 1
                && response["sessions"]
                    .as_array()
                    .is_some_and(|items| items.len() == 1)
            {
                break response;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();

    assert_eq!(snapshot["scan"]["progress"]["examined"], 1);
    assert_eq!(snapshot["sessions"][0]["displayTitle"], "Barrier title");
    release_sender.send(()).unwrap();
}

async fn collect_events(mut adapter: CodexCatalogAdapter) -> (ScanProgress, Vec<NormalizedEvent>) {
    let (sender, mut receiver) = mpsc::channel(16);
    let sink = SafeEventSink::new(sender);
    let progress = adapter.scan(ScanReason::Startup, &sink).await.unwrap();
    drop(sink);
    let mut events = Vec::new();
    while let Some(event) = receiver.recv().await {
        events.push(event);
    }
    (progress, events)
}

async fn terminal_snapshot(
    adapter: Box<dyn SourceAdapter>,
) -> (Result<ScanProgress, SourceAdapterError>, CatalogDbSnapshot) {
    let root = TempDir::new().unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let query = CatalogQuery::connect(&database_path).await.unwrap();
    let (_owner, handle) = spawn_managed_catalog_scanner_owner(adapter, store, None);
    let result = handle.request(ScanReason::Startup).await;
    let snapshot = query.catalog_snapshot().await.unwrap();
    (result, snapshot)
}

struct GenerationBarrierAdapter {
    calls: u64,
    entered: mpsc::UnboundedSender<u64>,
    release: mpsc::UnboundedReceiver<()>,
}

#[async_trait]
impl SourceAdapter for GenerationBarrierAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        _sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        self.calls += 1;
        self.entered.send(self.calls).unwrap();
        self.release.recv().await.unwrap();
        Ok(ScanProgress::default())
    }
}

struct PartialBarrierAdapter {
    entered: Option<oneshot::Sender<()>>,
    release: Option<oneshot::Receiver<()>>,
}

#[async_trait]
impl SourceAdapter for PartialBarrierAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        sink.send(observed_event(
            ACTIVE_ID,
            1_721_307_600_000,
            Some("Barrier title"),
        ))
        .await?;
        self.entered.take().unwrap().send(()).unwrap();
        self.release.take().unwrap().await.unwrap();
        Ok(ScanProgress {
            examined: 1,
            discovered: 1,
        })
    }
}

fn observed_event(id: &str, occurred_at_ms: i64, title: Option<&str>) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id: SourceSessionId::parse(id).unwrap(),
        source_revision: format!("o1:{}", u64::try_from(occurred_at_ms).unwrap()),
        occurred_at_ms,
        observed_at_ms: occurred_at_ms,
        archived: false,
        safe_title: title.and_then(SafeTitle::from_session_index_thread_name),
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

fn get_json(address: SocketAddr) -> Value {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    write!(
        stream,
        "GET /api/v1/catalog HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let boundary = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    serde_json::from_slice(&response[boundary + 4..]).unwrap()
}
