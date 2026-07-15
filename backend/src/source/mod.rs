pub mod codex_catalog;
pub mod file_cursor;
pub mod rollout_contract;
pub mod rollout_tail;
pub mod watcher;

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::{OwnedRwLockWriteGuard, RwLock, mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::domain::normalized_event::NormalizedEvent;
use crate::domain::session::{ScanGeneration, ScanProgress, ScanState};
use crate::store::StoreHandle;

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
        _reason: ScanReason,
        _sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        Err(SourceAdapterError::IncompatibleFormat)
    }

    async fn scan_rollout(
        &mut self,
        _reason: ScanReason,
        _generation: ScanGeneration,
        _store: StoreHandle,
    ) -> Option<Result<ScanProgress, SourceAdapterError>> {
        None
    }
}

struct ScanRequest {
    reason: ScanReason,
    accepted: Option<oneshot::Sender<()>>,
    reply: oneshot::Sender<Result<ScanProgress, SourceAdapterError>>,
}

#[derive(Clone)]
pub struct CatalogScanHandle {
    sender: mpsc::Sender<ScanRequest>,
    quiescence: std::sync::Arc<RwLock<()>>,
}

impl CatalogScanHandle {
    pub async fn request(&self, reason: ScanReason) -> Result<ScanProgress, SourceAdapterError> {
        self.enqueue(reason).await?.wait().await
    }

    #[doc(hidden)]
    pub async fn enqueue(
        &self,
        reason: ScanReason,
    ) -> Result<CatalogScanWaiter, SourceAdapterError> {
        let (accepted, acceptance) = oneshot::channel();
        let (reply, response) = oneshot::channel();
        self.sender
            .send(ScanRequest {
                reason,
                accepted: Some(accepted),
                reply,
            })
            .await
            .map_err(|_| SourceAdapterError::OwnerStopped)?;
        acceptance
            .await
            .map_err(|_| SourceAdapterError::OwnerStopped)?;
        Ok(CatalogScanWaiter { response })
    }

    pub async fn rescan_and_wait(
        &self,
        reason: ScanReason,
    ) -> Result<ScanProgress, SourceAdapterError> {
        self.request(reason).await
    }

    pub async fn quiesce(&self) -> ScanQuiescenceLease {
        ScanQuiescenceLease {
            _guard: self.quiescence.clone().write_owned().await,
        }
    }
}

pub struct ScanQuiescenceLease {
    _guard: OwnedRwLockWriteGuard<()>,
}

#[doc(hidden)]
pub struct CatalogScanWaiter {
    response: oneshot::Receiver<Result<ScanProgress, SourceAdapterError>>,
}

impl CatalogScanWaiter {
    pub async fn wait(self) -> Result<ScanProgress, SourceAdapterError> {
        self.response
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
    let quiescence = std::sync::Arc::new(RwLock::new(()));
    let owner_quiescence = quiescence.clone();
    let task = tokio::spawn(async move {
        while let Some(request) = receiver.recv().await {
            let mut request = request;
            accept_request(&mut request);
            let _scan_lease = owner_quiescence.read().await;
            let result = adapter.scan(request.reason, &sink).await;
            let _ = request.reply.send(result);
        }
    });

    (
        CatalogScannerOwner { task },
        CatalogScanHandle { sender, quiescence },
    )
}

pub fn spawn_managed_catalog_scanner_owner(
    mut adapter: Box<dyn SourceAdapter>,
    store: StoreHandle,
    initial_generation: Option<ScanGeneration>,
) -> (CatalogScannerOwner, CatalogScanHandle) {
    let (sender, mut receiver) = mpsc::channel::<ScanRequest>(8);
    let quiescence = std::sync::Arc::new(RwLock::new(()));
    let owner_quiescence = quiescence.clone();
    let task = tokio::spawn(async move {
        let mut initial_generation = initial_generation;
        let mut batch = receiver.recv().await.into_iter().collect::<Vec<_>>();
        accept_requests(&mut batch);

        while !batch.is_empty() {
            let reason = batch[0].reason;
            let current_waiters = batch
                .drain(..)
                .map(|request| request.reply)
                .collect::<Vec<_>>();
            let mut next_batch = Vec::new();
            let generation = initial_generation.take();
            let scan_lease = owner_quiescence.read().await;
            let mut scan = Box::pin(run_managed_generation(
                adapter.as_mut(),
                store.clone(),
                reason,
                generation,
            ));
            let mut receiver_closed = false;

            let result = loop {
                if receiver_closed {
                    break scan.await;
                }
                tokio::select! {
                    result = &mut scan => break result,
                    pending = receiver.recv() => {
                        match pending {
                            Some(mut pending) => {
                                accept_request(&mut pending);
                                next_batch.push(pending);
                            }
                            None => receiver_closed = true,
                        }
                    }
                }
            };
            drop(scan_lease);

            for reply in current_waiters {
                let _ = reply.send(result);
            }

            if !next_batch.is_empty() {
                batch = next_batch;
            } else if receiver_closed {
                break;
            } else if let Some(mut next) = receiver.recv().await {
                accept_request(&mut next);
                batch.push(next);
            }
        }
    });

    (
        CatalogScannerOwner { task },
        CatalogScanHandle { sender, quiescence },
    )
}

fn accept_requests(requests: &mut [ScanRequest]) {
    for request in requests {
        accept_request(request);
    }
}

fn accept_request(request: &mut ScanRequest) {
    if let Some(accepted) = request.accepted.take() {
        let _ = accepted.send(());
    }
}

async fn run_managed_generation(
    adapter: &mut dyn SourceAdapter,
    store: StoreHandle,
    reason: ScanReason,
    generation: Option<ScanGeneration>,
) -> Result<ScanProgress, SourceAdapterError> {
    let generation = match generation {
        Some(generation) => generation,
        None => store
            .begin_scan(reason)
            .await
            .map_err(|_| SourceAdapterError::Io)?,
    };
    let empty = ScanProgress::default();
    store
        .update_scan_progress(
            generation,
            ScanState::Enumerating {
                generation,
                progress: empty,
            },
        )
        .await
        .map_err(|_| SourceAdapterError::Io)?;

    if let Some(result) = adapter
        .scan_rollout(reason, generation, store.clone())
        .await
    {
        match result {
            Ok(progress) => {
                let terminal = if progress.examined == 0 {
                    ScanState::NoSessions {
                        generation,
                        progress,
                    }
                } else {
                    ScanState::Complete {
                        generation,
                        progress,
                    }
                };
                store
                    .complete_scan(generation, terminal)
                    .await
                    .map_err(|_| SourceAdapterError::Io)?;
                return Ok(progress);
            }
            Err(error) => {
                if matches!(error, SourceAdapterError::MissingDirectory) {
                    let _ = store
                        .reconcile_rollout_sources(
                            generation,
                            Vec::new(),
                            chrono::Utc::now().timestamp_millis(),
                        )
                        .await;
                }
                let terminal = match error {
                    SourceAdapterError::MissingDirectory => ScanState::MissingDirectory {
                        generation,
                        progress: empty,
                    },
                    SourceAdapterError::PermissionDenied => ScanState::PermissionDenied {
                        generation,
                        progress: empty,
                    },
                    SourceAdapterError::IncompatibleFormat => ScanState::IncompatibleFormat {
                        generation,
                        progress: empty,
                    },
                    _ => ScanState::IncompatibleFormat {
                        generation,
                        progress: empty,
                    },
                };
                store
                    .complete_scan(generation, terminal)
                    .await
                    .map_err(|_| SourceAdapterError::Io)?;
                return Err(error);
            }
        }
    }

    let (sender, mut receiver) = mpsc::channel(32);
    let sink = SafeEventSink::new(sender);
    let mut scan = Box::pin(adapter.scan(reason, &sink));
    let mut discovered = 0_u64;
    let scan_result = loop {
        tokio::select! {
            result = &mut scan => break result,
            event = receiver.recv() => {
                let Some(event) = event else {
                    break Err(SourceAdapterError::SinkClosed);
                };
                commit_candidate(&store, generation, event, &mut discovered).await?;
            }
        }
    };
    drop(scan);
    drop(sink);
    while let Ok(event) = receiver.try_recv() {
        commit_candidate(&store, generation, event, &mut discovered).await?;
    }

    let progress = match scan_result {
        Ok(progress) => ScanProgress {
            examined: progress.examined.max(discovered),
            discovered,
        },
        Err(_) => ScanProgress {
            examined: discovered,
            discovered,
        },
    };
    let terminal = match scan_result {
        Ok(_) if discovered == 0 => ScanState::NoSessions {
            generation,
            progress,
        },
        Ok(_) => ScanState::Complete {
            generation,
            progress,
        },
        Err(SourceAdapterError::MissingDirectory) => ScanState::MissingDirectory {
            generation,
            progress,
        },
        Err(SourceAdapterError::PermissionDenied) => ScanState::PermissionDenied {
            generation,
            progress,
        },
        Err(_) => ScanState::IncompatibleFormat {
            generation,
            progress,
        },
    };
    store
        .complete_scan(generation, terminal)
        .await
        .map_err(|_| SourceAdapterError::Io)?;

    match scan_result {
        Ok(_) => Ok(progress),
        Err(error) => Err(error),
    }
}

async fn commit_candidate(
    store: &StoreHandle,
    generation: ScanGeneration,
    event: NormalizedEvent,
    discovered: &mut u64,
) -> Result<(), SourceAdapterError> {
    store
        .ingest(generation, event)
        .await
        .map_err(|_| SourceAdapterError::Io)?;
    *discovered = discovered.saturating_add(1);
    store
        .update_scan_progress(
            generation,
            ScanState::Scanning {
                generation,
                progress: ScanProgress {
                    examined: *discovered,
                    discovered: *discovered,
                },
            },
        )
        .await
        .map_err(|_| SourceAdapterError::Io)?;
    Ok(())
}
