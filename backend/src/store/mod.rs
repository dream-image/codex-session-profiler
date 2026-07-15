pub mod queries;
pub mod writer;

use std::collections::HashMap;

use thiserror::Error;
use tokio::sync::{mpsc, oneshot};

use crate::domain::normalized_event::NormalizedEvent;
use crate::domain::session::{IgnoredId, RecordId, ScanGeneration, ScanReason, ScanState};
use crate::domain::source_health::SourceHealthUpdate;
use crate::otlp::{OtlpCommitSummary, OtlpEvidence};
use crate::privacy::SafeTitle;
use crate::source::rollout_contract::RolloutCursor;

pub type StoreReply<T> = Result<T, StoreError>;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("store writer stopped")]
    WriterStopped,
    #[error("database operation failed")]
    Database,
    #[error("scan state is invalid")]
    InvalidScanState,
    #[error("record was not found")]
    RecordNotFound,
    #[error("numeric value exceeds the storage range")]
    NumericOverflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearConfirmation(());

impl ClearConfirmation {
    pub fn parse_exact(value: &str) -> Option<Self> {
        (value == "清空").then_some(Self(()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearAllPayload {
    pub confirmation: ClearConfirmation,
    pub expected_revision: u64,
    pub expected_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestorePayload {
    pub ignored_id: IgnoredId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitAck {
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearAllAck {
    pub revision: u64,
    pub cleared_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearAllConflict {
    pub current_revision: u64,
    pub current_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearAllResult {
    Committed(ClearAllAck),
    Conflict(ClearAllConflict),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreAck {
    pub revision: u64,
    pub restored_ignored_id: IgnoredId,
}

pub enum StoreCommand {
    BeginScan {
        reason: ScanReason,
        reply: oneshot::Sender<StoreReply<ScanGeneration>>,
    },
    Ingest {
        generation: ScanGeneration,
        event: NormalizedEvent,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    IngestRollout {
        generation: ScanGeneration,
        event: NormalizedEvent,
        cursor: RolloutCursor,
        health: Option<Box<SourceHealthUpdate>>,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    CommitRolloutCursor {
        generation: ScanGeneration,
        source_session_id: crate::domain::normalized_event::SourceSessionId,
        cursor: RolloutCursor,
        health: Option<Box<SourceHealthUpdate>>,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    ReconcileRolloutSources {
        generation: ScanGeneration,
        present: Vec<crate::domain::normalized_event::SourceSessionId>,
        observed_at_ms: i64,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    RefreshRolloutTitles {
        generation: ScanGeneration,
        titles: HashMap<crate::domain::normalized_event::SourceSessionId, SafeTitle>,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    IngestOtlp {
        evidence: Vec<OtlpEvidence>,
        received_at_ms: i64,
        reply: oneshot::Sender<StoreReply<OtlpCommitSummary>>,
    },
    UpdateScanProgress {
        generation: ScanGeneration,
        state: ScanState,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    CompleteScan {
        generation: ScanGeneration,
        state: ScanState,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    DeleteOne {
        record_id: RecordId,
        reply: oneshot::Sender<StoreReply<CommitAck>>,
    },
    ClearAll {
        payload: ClearAllPayload,
        reply: oneshot::Sender<StoreReply<ClearAllResult>>,
    },
    Restore {
        payload: RestorePayload,
        reply: oneshot::Sender<StoreReply<RestoreAck>>,
    },
}

#[derive(Clone)]
pub struct StoreHandle {
    pub(crate) sender: mpsc::Sender<StoreCommand>,
}

impl StoreHandle {
    pub async fn begin_scan(&self, reason: ScanReason) -> StoreReply<ScanGeneration> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::BeginScan { reason, reply }).await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn ingest(
        &self,
        generation: ScanGeneration,
        event: NormalizedEvent,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::Ingest {
            generation,
            event,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn ingest_rollout(
        &self,
        generation: ScanGeneration,
        event: NormalizedEvent,
        cursor: RolloutCursor,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::IngestRollout {
            generation,
            event,
            cursor,
            health: None,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn ingest_rollout_with_health(
        &self,
        generation: ScanGeneration,
        event: NormalizedEvent,
        cursor: RolloutCursor,
        health: SourceHealthUpdate,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::IngestRollout {
            generation,
            event,
            cursor,
            health: Some(Box::new(health)),
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn commit_rollout_cursor(
        &self,
        generation: ScanGeneration,
        source_session_id: crate::domain::normalized_event::SourceSessionId,
        cursor: RolloutCursor,
        health: Option<SourceHealthUpdate>,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::CommitRolloutCursor {
            generation,
            source_session_id,
            cursor,
            health: health.map(Box::new),
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn reconcile_rollout_sources(
        &self,
        generation: ScanGeneration,
        present: Vec<crate::domain::normalized_event::SourceSessionId>,
        observed_at_ms: i64,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::ReconcileRolloutSources {
            generation,
            present,
            observed_at_ms,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn refresh_rollout_titles(
        &self,
        generation: ScanGeneration,
        titles: HashMap<crate::domain::normalized_event::SourceSessionId, SafeTitle>,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::RefreshRolloutTitles {
            generation,
            titles,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn ingest_otlp(
        &self,
        evidence: Vec<OtlpEvidence>,
        received_at_ms: i64,
    ) -> StoreReply<OtlpCommitSummary> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::IngestOtlp {
            evidence,
            received_at_ms,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn update_scan_progress(
        &self,
        generation: ScanGeneration,
        state: ScanState,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::UpdateScanProgress {
            generation,
            state,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn complete_scan(
        &self,
        generation: ScanGeneration,
        state: ScanState,
    ) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::CompleteScan {
            generation,
            state,
            reply,
        })
        .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn delete_one(&self, record_id: RecordId) -> StoreReply<CommitAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::DeleteOne { record_id, reply })
            .await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn clear_all(&self, payload: ClearAllPayload) -> StoreReply<ClearAllResult> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::ClearAll { payload, reply }).await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    pub async fn restore(&self, payload: RestorePayload) -> StoreReply<RestoreAck> {
        let (reply, response) = oneshot::channel();
        self.send(StoreCommand::Restore { payload, reply }).await?;
        response.await.map_err(|_| StoreError::WriterStopped)?
    }

    async fn send(&self, command: StoreCommand) -> StoreReply<()> {
        self.sender
            .send(command)
            .await
            .map_err(|_| StoreError::WriterStopped)
    }
}
