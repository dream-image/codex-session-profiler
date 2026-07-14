use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::api::security::ProcessSecurityState;
use crate::api::{ApiState, api_router};
use crate::config::{AppConfig, database_path};
use crate::domain::session::{ScanGeneration, ScanProgress, ScanState};
use crate::source::codex_catalog::CodexCatalogAdapter;
use crate::source::{
    CatalogScanHandle, CatalogScannerOwner, SafeEventSink, ScanReason, SourceAdapter,
    SourceAdapterError, spawn_catalog_scanner_owner,
};
use crate::store::StoreHandle;
use crate::store::queries::CatalogQuery;
use crate::store::writer::{SingleWriter, spawn_single_writer};

pub trait BrowserOpener: Send + Sync {
    fn open(&self, url: &str) -> Result<()>;
}

struct NoopBrowserOpener;

impl BrowserOpener for NoopBrowserOpener {
    fn open(&self, _url: &str) -> Result<()> {
        Ok(())
    }
}

pub struct AppRuntime {
    local_addr: SocketAddr,
    _writer: SingleWriter,
    _query: CatalogQuery,
    _scanner_owner: CatalogScannerOwner,
    scan_handle: CatalogScanHandle,
    _browser_opener: Arc<dyn BrowserOpener>,
    ingest_task: JoinHandle<()>,
    scan_task: JoinHandle<()>,
    server_task: JoinHandle<std::io::Result<()>>,
}

impl AppRuntime {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn scan_handle(&self) -> CatalogScanHandle {
        self.scan_handle.clone()
    }

    pub async fn wait(mut self) -> Result<()> {
        (&mut self.server_task)
            .await
            .context("server task stopped")?
            .context("server stopped")
    }
}

impl Drop for AppRuntime {
    fn drop(&mut self) {
        self.ingest_task.abort();
        self.scan_task.abort();
        self.server_task.abort();
    }
}

pub async fn start_app(config: AppConfig) -> Result<AppRuntime> {
    let adapter = Box::new(CodexCatalogAdapter::new(config.codex_home.clone()));
    start_app_with(config, adapter, Arc::new(NoopBrowserOpener)).await
}

async fn start_app_with(
    config: AppConfig,
    adapter: Box<dyn SourceAdapter>,
    browser_opener: Arc<dyn BrowserOpener>,
) -> Result<AppRuntime> {
    tokio::fs::create_dir_all(&config.data_dir)
        .await
        .context("unable to create application data directory")?;
    let database_path = database_path(&config.data_dir);
    let (writer, store) = spawn_single_writer(&database_path)
        .await
        .context("unable to start catalog writer")?;
    let generation = store
        .begin_scan(ScanReason::Startup)
        .await
        .context("unable to begin startup scan")?;
    let query = CatalogQuery::connect(&database_path)
        .await
        .context("unable to open catalog read side")?;

    let (event_sender, event_receiver) = mpsc::channel(64);
    let (ingested_sender, ingested_receiver) = watch::channel(IngestStatus::default());
    let ingest_task = tokio::spawn(run_ingest(
        event_receiver,
        store.clone(),
        generation,
        ingested_sender,
    ));
    let (scanner_owner, scan_handle) =
        spawn_catalog_scanner_owner(adapter, SafeEventSink::new(event_sender));

    let security = ProcessSecurityState::new();
    let state = ApiState::new(
        query.clone(),
        store.clone(),
        scan_handle.clone(),
        config.codex_home.to_string_lossy().into_owned(),
        security,
    );
    let listener =
        tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, config.port))
            .await
            .context("unable to bind loopback listener")?;
    let local_addr = listener
        .local_addr()
        .context("unable to read listener address")?;
    let server_task = tokio::spawn(axum::serve(listener, api_router(state)).into_future());
    let url = format!("http://{local_addr}");

    if config.open_browser
        && let Err(error) = browser_opener.open(&url)
    {
        server_task.abort();
        ingest_task.abort();
        return Err(error).context("unable to open browser");
    }

    let scan_task = tokio::spawn(run_startup_scan(
        scan_handle.clone(),
        store,
        generation,
        ingested_receiver,
    ));

    Ok(AppRuntime {
        local_addr,
        _writer: writer,
        _query: query,
        _scanner_owner: scanner_owner,
        scan_handle,
        _browser_opener: browser_opener,
        ingest_task,
        scan_task,
        server_task,
    })
}

#[derive(Clone, Copy, Default)]
struct IngestStatus {
    committed: u64,
    failed: bool,
}

async fn run_ingest(
    mut receiver: mpsc::Receiver<crate::domain::normalized_event::NormalizedEvent>,
    store: StoreHandle,
    generation: ScanGeneration,
    status: watch::Sender<IngestStatus>,
) {
    let mut committed = 0_u64;
    while let Some(event) = receiver.recv().await {
        if store.ingest(generation, event).await.is_err() {
            status.send_replace(IngestStatus {
                committed,
                failed: true,
            });
            return;
        }
        committed = committed.saturating_add(1);
        status.send_replace(IngestStatus {
            committed,
            failed: false,
        });
    }
}

async fn run_startup_scan(
    scan_handle: CatalogScanHandle,
    store: StoreHandle,
    generation: ScanGeneration,
    mut ingested: watch::Receiver<IngestStatus>,
) {
    let result = scan_handle.request(ScanReason::Startup).await;
    let state = match result {
        Ok(progress) => {
            if wait_for_ingest(&mut ingested, progress.discovered)
                .await
                .is_err()
            {
                return;
            }
            if progress.discovered == 0 {
                ScanState::NoSessions {
                    generation,
                    progress,
                }
            } else {
                ScanState::Complete {
                    generation,
                    progress,
                }
            }
        }
        Err(error) => terminal_error_state(error, generation),
    };
    let _ = store.complete_scan(generation, state).await;
}

async fn wait_for_ingest(
    ingested: &mut watch::Receiver<IngestStatus>,
    expected: u64,
) -> Result<(), ()> {
    loop {
        let status = *ingested.borrow_and_update();
        if status.failed {
            return Err(());
        }
        if status.committed >= expected {
            return Ok(());
        }
        ingested.changed().await.map_err(|_| ())?;
    }
}

fn terminal_error_state(error: SourceAdapterError, generation: ScanGeneration) -> ScanState {
    let progress = ScanProgress::default();
    match error {
        SourceAdapterError::MissingDirectory => ScanState::MissingDirectory {
            generation,
            progress,
        },
        SourceAdapterError::PermissionDenied => ScanState::PermissionDenied {
            generation,
            progress,
        },
        SourceAdapterError::IncompatibleFormat
        | SourceAdapterError::Io
        | SourceAdapterError::SinkClosed
        | SourceAdapterError::OwnerStopped => ScanState::IncompatibleFormat {
            generation,
            progress,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    use async_trait::async_trait;
    use tempfile::TempDir;
    use tokio::sync::oneshot;

    use super::*;

    #[tokio::test]
    async fn startup_serves_before_scan_completion() {
        let codex_home = TempDir::new().unwrap();
        let data_dir = TempDir::new().unwrap();
        let static_root = TempDir::new().unwrap();
        let (entered_sender, entered_receiver) = oneshot::channel();
        let (release_sender, release_receiver) = oneshot::channel();
        let adapter = Box::new(BarrierAdapter {
            entered: Some(entered_sender),
            release: Some(release_receiver),
        });
        let config = AppConfig {
            codex_home: codex_home.path().to_path_buf(),
            data_dir: data_dir.path().to_path_buf(),
            static_root: static_root.path().to_path_buf(),
            port: 0,
            open_browser: false,
        };

        let runtime = start_app_with(config, adapter, Arc::new(NoopBrowserOpener))
            .await
            .unwrap();
        entered_receiver.await.unwrap();
        let address = runtime.local_addr();
        let response = tokio::task::spawn_blocking(move || request_catalog(address))
            .await
            .unwrap();

        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("\"state\":\"resolving\""));
        release_sender.send(()).unwrap();
    }

    fn request_catalog(address: SocketAddr) -> String {
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            stream,
            "GET /api/v1/catalog HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    struct BarrierAdapter {
        entered: Option<oneshot::Sender<()>>,
        release: Option<oneshot::Receiver<()>>,
    }

    #[async_trait]
    impl SourceAdapter for BarrierAdapter {
        async fn scan(
            &mut self,
            _reason: ScanReason,
            _sink: &SafeEventSink,
        ) -> Result<ScanProgress, SourceAdapterError> {
            self.entered.take().unwrap().send(()).unwrap();
            self.release.take().unwrap().await.unwrap();
            Ok(ScanProgress::default())
        }
    }
}
