use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::task::JoinHandle;
use tower_http::services::ServeDir;

use crate::api::security::{ApiSecurityState, ProcessSecurityState};
use crate::api::{ApiState, api_routes, apply_api_security, otlp_routes};
use crate::config::{AppConfig, database_path, ensure_private_data_permissions};
use crate::source::codex_catalog::CodexCatalogAdapter;
use crate::source::{
    CatalogScanHandle, CatalogScannerOwner, ScanReason, SourceAdapter,
    spawn_managed_catalog_scanner_owner,
};
use crate::store::queries::CatalogQuery;
use crate::store::writer::{SingleWriter, spawn_single_writer};

pub trait BrowserOpener: Send + Sync {
    fn open(&self, url: &str) -> Result<()>;
}

pub struct SystemBrowserOpener;

impl BrowserOpener for SystemBrowserOpener {
    fn open(&self, url: &str) -> Result<()> {
        Command::new("/usr/bin/open")
            .arg(url)
            .spawn()
            .context("unable to launch system browser")?;
        Ok(())
    }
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
    _rollout_watcher: Option<crate::source::watcher::RolloutWatcher>,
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
        self.scan_task.abort();
        self.server_task.abort();
    }
}

pub async fn start_app(config: AppConfig) -> Result<AppRuntime> {
    let adapter = Box::new(
        CodexCatalogAdapter::new(config.codex_home.clone())
            .with_database_path(database_path(&config.data_dir)),
    );
    start_app_with(config, adapter, Arc::new(SystemBrowserOpener)).await
}

#[doc(hidden)]
pub async fn start_app_with_adapter(
    config: AppConfig,
    adapter: Box<dyn SourceAdapter>,
) -> Result<AppRuntime> {
    start_app_with(config, adapter, Arc::new(NoopBrowserOpener)).await
}

#[doc(hidden)]
pub async fn start_app_with_components(
    config: AppConfig,
    adapter: Box<dyn SourceAdapter>,
    browser_opener: Arc<dyn BrowserOpener>,
) -> Result<AppRuntime> {
    start_app_with(config, adapter, browser_opener).await
}

async fn start_app_with(
    config: AppConfig,
    adapter: Box<dyn SourceAdapter>,
    browser_opener: Arc<dyn BrowserOpener>,
) -> Result<AppRuntime> {
    ensure_private_data_permissions(&config.data_dir)?;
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

    let (scanner_owner, scan_handle) =
        spawn_managed_catalog_scanner_owner(adapter, store.clone(), Some(generation));

    let (rollout_watcher, wake_receiver) =
        match crate::source::watcher::start(&config.codex_home.join("sessions"))
            .ok()
            .flatten()
        {
            Some((watcher, receiver)) => (Some(watcher), Some(receiver)),
            None => (None, None),
        };

    let listener = bind_loopback(config.port)
        .await
        .context("unable to bind loopback listener")?;
    let local_addr = listener
        .local_addr()
        .context("unable to read listener address")?;
    let otlp_endpoint = format!("http://{local_addr}/v1/logs");
    let security = ProcessSecurityState::new();
    let api_security = ApiSecurityState::new(local_addr.to_string(), &security);
    let otlp = crate::otlp::OtlpState::new(false)
        .with_endpoint(otlp_endpoint)
        .with_config_path(config.codex_home.join("config.toml"));
    if config.otlp_enabled {
        otlp.configure_codex()
            .await
            .context("unable to configure Codex OTLP exporter")?;
        otlp.set_enabled(true);
    } else if let Err(error) = otlp.enable_if_codex_configured().await {
        eprintln!("Unable to inspect Codex OTLP exporter configuration: {error}");
    }
    let state = ApiState::new(
        query.clone(),
        store.clone(),
        scan_handle.clone(),
        config.codex_home.to_string_lossy().into_owned(),
        security,
    )
    .with_otlp_state(otlp);
    let service = apply_api_security(
        api_routes(state.clone())
            .merge(otlp_routes(state))
            .fallback_service(
                ServeDir::new(config.static_root.clone()).append_index_html_on_directories(true),
            ),
        api_security,
    );
    let server_task = tokio::spawn(axum::serve(listener, service).into_future());
    let url = format!("http://{local_addr}/");
    println!("Codex Session Profiler started at {url}");

    if config.open_browser && browser_opener.open(&url).is_err() {
        eprintln!("Codex Session Profiler is available at {url}");
    }

    let startup_handle = scan_handle.clone();
    let scan_task = tokio::spawn(async move {
        let _ = startup_handle.request(ScanReason::Startup).await;
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        interval.tick().await;
        let mut wake_receiver = wake_receiver;
        loop {
            if let Some(receiver) = wake_receiver.as_mut() {
                tokio::select! {
                    _ = interval.tick() => {}
                    wake = receiver.recv() => {
                        if wake.is_none() {
                            break;
                        }
                    }
                }
            } else {
                interval.tick().await;
            }
            if startup_handle.request(ScanReason::Rescan).await.is_err() {
                break;
            }
        }
    });

    Ok(AppRuntime {
        local_addr,
        _writer: writer,
        _query: query,
        _scanner_owner: scanner_owner,
        scan_handle,
        _browser_opener: browser_opener,
        _rollout_watcher: rollout_watcher,
        scan_task,
        server_task,
    })
}

pub async fn bind_loopback(start_port: u16) -> std::io::Result<tokio::net::TcpListener> {
    if start_port == 0 {
        return tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).await;
    }

    let mut port = start_port;
    loop {
        match tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).await {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && port < u16::MAX => {
                port += 1;
            }
            Err(error) => return Err(error),
        }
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

    use crate::domain::session::ScanProgress;
    use crate::source::{SafeEventSink, SourceAdapterError};

    use super::*;

    #[tokio::test]
    async fn startup_serves_before_scan_completion() {
        let codex_home = TempDir::new().unwrap();
        let data_dir = TempDir::new().unwrap();
        let static_root = TempDir::new().unwrap();
        std::fs::write(static_root.path().join("index.html"), "profiler shell").unwrap();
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
            otlp_enabled: false,
        };

        let runtime = start_app_with(config, adapter, Arc::new(NoopBrowserOpener))
            .await
            .unwrap();
        entered_receiver.await.unwrap();
        let address = runtime.local_addr();
        let response =
            tokio::task::spawn_blocking(move || request_path(address, "/api/v1/catalog"))
                .await
                .unwrap();

        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("\"state\":\"enumerating\""));
        let page = tokio::task::spawn_blocking(move || request_path(address, "/"))
            .await
            .unwrap();
        assert!(page.starts_with("HTTP/1.1 200"));
        assert!(page.contains("profiler shell"));
        release_sender.send(()).unwrap();
    }

    fn request_path(address: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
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
