pub mod codex_catalog;

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::domain::normalized_event::NormalizedEvent;
use crate::domain::session::ScanProgress;

pub use crate::domain::session::ScanReason;

#[derive(Clone)]
pub struct SafeEventSink {
    sender: mpsc::Sender<NormalizedEvent>,
}

impl SafeEventSink {
    pub fn new(sender: mpsc::Sender<NormalizedEvent>) -> Self {
        Self { sender }
    }

    pub async fn send(&self, event: NormalizedEvent) -> Result<(), SourceAdapterError> {
        self.sender
            .send(event)
            .await
            .map_err(|_| SourceAdapterError::SinkClosed)
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SourceAdapterError {
    #[error("source directory is missing")]
    MissingDirectory,
    #[error("source directory cannot be read")]
    PermissionDenied,
    #[error("source format is incompatible")]
    IncompatibleFormat,
    #[error("source scan failed")]
    Io,
    #[error("safe event sink is closed")]
    SinkClosed,
    #[error("catalog scanner owner stopped")]
    OwnerStopped,
}

#[async_trait]
pub trait SourceAdapter: Send {
    async fn scan(
        &mut self,
        reason: ScanReason,
        sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError>;
}

struct ScanRequest {
    reason: ScanReason,
    reply: oneshot::Sender<Result<ScanProgress, SourceAdapterError>>,
}

#[derive(Clone)]
pub struct CatalogScanHandle {
    sender: mpsc::Sender<ScanRequest>,
}

impl CatalogScanHandle {
    pub async fn request(&self, reason: ScanReason) -> Result<ScanProgress, SourceAdapterError> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send(ScanRequest { reason, reply })
            .await
            .map_err(|_| SourceAdapterError::OwnerStopped)?;
        response
            .await
            .map_err(|_| SourceAdapterError::OwnerStopped)?
    }
}

pub struct CatalogScannerOwner {
    task: JoinHandle<()>,
}

impl Drop for CatalogScannerOwner {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn spawn_catalog_scanner_owner(
    mut adapter: Box<dyn SourceAdapter>,
    sink: SafeEventSink,
) -> (CatalogScannerOwner, CatalogScanHandle) {
    let (sender, mut receiver) = mpsc::channel::<ScanRequest>(8);
    let task = tokio::spawn(async move {
        while let Some(request) = receiver.recv().await {
            let result = adapter.scan(request.reason, &sink).await;
            let _ = request.reply.send(result);
        }
    });

    (CatalogScannerOwner { task }, CatalogScanHandle { sender })
}
