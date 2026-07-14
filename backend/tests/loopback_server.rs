use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use backend::app::{
    BrowserOpener, bind_loopback, start_app_with_adapter, start_app_with_components,
};
use backend::config::{AppConfig, resolve_static_root_from};
use backend::domain::session::{ScanProgress, ScanReason};
use backend::source::{SafeEventSink, SourceAdapter, SourceAdapterError};
use tempfile::TempDir;

#[tokio::test]
async fn port_binds_next_available_ipv4_loopback() {
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 4767)).ok();
    let listener = bind_loopback(4767).await.unwrap();
    let address = listener.local_addr().unwrap();

    assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
    assert!(address.port() > 4767);
    assert!(TcpListener::bind(address).is_err());
    drop(occupied);
}

#[tokio::test]
async fn port_browser_uses_retained_listener_url() {
    let fixture = AppFixture::new();
    let opener = Arc::new(RecordingOpener::new(true));
    let runtime =
        start_app_with_components(fixture.config(true), Box::new(IdleAdapter), opener.clone())
            .await
            .unwrap();
    let expected = format!("http://{}/", runtime.local_addr());

    assert_eq!(opener.urls.lock().unwrap().as_slice(), [expected]);
    let address = runtime.local_addr();
    let response = tokio::task::spawn_blocking(move || request(address, "/api/v1/catalog"))
        .await
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
}

#[tokio::test]
async fn port_static_root_stays_external_to_binary() {
    let fixture = AppFixture::new();
    std::fs::write(
        fixture.static_root.path().join("index.html"),
        "EXTERNAL_STATIC_ROOT_CANARY",
    )
    .unwrap();
    let release_root = resolve_static_root_from(
        None,
        PathBuf::from("/opt/codex-profiler/codex-session-profiler"),
    )
    .unwrap();
    let override_root = resolve_static_root_from(
        Some(fixture.static_root.path().to_path_buf()),
        PathBuf::from("/ignored/binary"),
    )
    .unwrap();

    assert_eq!(release_root, PathBuf::from("/opt/codex-profiler/frontend"));
    assert_eq!(override_root, fixture.static_root.path());
    let runtime = start_app_with_adapter(fixture.config(false), Box::new(IdleAdapter))
        .await
        .unwrap();
    let address = runtime.local_addr();
    let response = tokio::task::spawn_blocking(move || request(address, "/"))
        .await
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains("EXTERNAL_STATIC_ROOT_CANARY"));
    let address = runtime.local_addr();
    let rejected = tokio::task::spawn_blocking(move || request_with_host(address, "/", "evil"))
        .await
        .unwrap();
    assert!(rejected.starts_with("HTTP/1.1 403"));
}

struct AppFixture {
    codex_home: TempDir,
    data_dir: TempDir,
    static_root: TempDir,
}

impl AppFixture {
    fn new() -> Self {
        Self {
            codex_home: TempDir::new().unwrap(),
            data_dir: TempDir::new().unwrap(),
            static_root: TempDir::new().unwrap(),
        }
    }

    fn config(&self, open_browser: bool) -> AppConfig {
        AppConfig {
            codex_home: self.codex_home.path().to_path_buf(),
            data_dir: self.data_dir.path().to_path_buf(),
            static_root: self.static_root.path().to_path_buf(),
            port: 0,
            open_browser,
            otlp_enabled: false,
        }
    }
}

struct RecordingOpener {
    urls: Mutex<Vec<String>>,
    fail: bool,
}

impl RecordingOpener {
    fn new(fail: bool) -> Self {
        Self {
            urls: Mutex::new(Vec::new()),
            fail,
        }
    }
}

impl BrowserOpener for RecordingOpener {
    fn open(&self, url: &str) -> Result<()> {
        self.urls.lock().unwrap().push(url.to_owned());
        if self.fail {
            Err(anyhow!("synthetic opener failure"))
        } else {
            Ok(())
        }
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

fn request(address: SocketAddr, path: &str) -> String {
    request_with_host(address, path, &address.to_string())
}

fn request_with_host(address: SocketAddr, path: &str, host: &str) -> String {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}
