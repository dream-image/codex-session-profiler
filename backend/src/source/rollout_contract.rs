use async_trait::async_trait;
use thiserror::Error;

use crate::domain::normalized_event::{NormalizedEvent, SourceSessionId};
use crate::domain::session::ScanGeneration;
use crate::domain::source_health::SourceHealthUpdate;
use crate::store::{CommitAck, StoreError, StoreHandle};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RolloutCursor {
    pub byte_offset: u64,
    pub logical_line_ordinal: u64,
    pub source_file_key: String,
    pub physical_identity: String,
    pub file_size: u64,
    pub file_mtime_ms: u64,
    pub archived: bool,
    pub complete: bool,
}

impl RolloutCursor {
    pub fn new(byte_offset: u64, logical_line_ordinal: u64) -> Self {
        Self {
            byte_offset,
            logical_line_ordinal,
            source_file_key: "rollout".to_owned(),
            physical_identity: "unknown".to_owned(),
            file_size: byte_offset,
            file_mtime_ms: 0,
            archived: false,
            complete: false,
        }
    }

    pub fn with_file_state(
        byte_offset: u64,
        logical_line_ordinal: u64,
        source_file_key: String,
        physical_identity: String,
        file_size: u64,
        file_mtime_ms: u64,
        archived: bool,
    ) -> Self {
        Self {
            byte_offset,
            logical_line_ordinal,
            source_file_key,
            physical_identity,
            file_size,
            file_mtime_ms,
            archived,
            complete: false,
        }
    }

    pub fn completed(mut self) -> Self {
        self.complete = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RolloutBatch {
    pub events: Vec<NormalizedEvent>,
    pub cursor: RolloutCursor,
}

impl RolloutBatch {
    pub fn new(events: Vec<NormalizedEvent>, cursor: RolloutCursor) -> Self {
        Self { events, cursor }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitReceipt {
    pub committed: bool,
    pub fact_count: u64,
    pub committed_revision: Option<u64>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum RolloutContractError {
    #[error("rollout source failed")]
    Source,
    #[error("rollout commit failed")]
    Commit,
}

#[async_trait]
pub trait RolloutEventSource: Send {
    async fn next_batch(&mut self) -> Result<Option<RolloutBatch>, RolloutContractError>;

    fn completion_cursor(&self) -> Option<(SourceSessionId, RolloutCursor)> {
        None
    }
}

#[async_trait]
pub trait RolloutCommitSink: Send {
    async fn commit_batch(
        &mut self,
        batch: RolloutBatch,
    ) -> Result<CommitReceipt, RolloutContractError>;
}

pub struct StoreHandleRolloutWriter {
    store: StoreHandle,
    generation: ScanGeneration,
}

impl StoreHandleRolloutWriter {
    pub fn new(store: StoreHandle, generation: ScanGeneration) -> Self {
        Self { store, generation }
    }
}

#[async_trait]
impl RolloutCommitSink for StoreHandleRolloutWriter {
    async fn commit_batch(
        &mut self,
        batch: RolloutBatch,
    ) -> Result<CommitReceipt, RolloutContractError> {
        let mut committed_revision = None;
        let fact_count = batch.events.len() as u64;
        for event in batch.events {
            let health = SourceHealthUpdate::for_event(&event);
            let ack: CommitAck = self
                .store
                .ingest_rollout_with_health(self.generation, event, batch.cursor.clone(), health)
                .await
                .map_err(|error: StoreError| match error {
                    StoreError::WriterStopped | StoreError::Database => {
                        RolloutContractError::Commit
                    }
                    _ => RolloutContractError::Commit,
                })?;
            committed_revision = Some(ack.revision);
        }
        Ok(CommitReceipt {
            committed: fact_count > 0,
            fact_count,
            committed_revision,
        })
    }
}

impl StoreHandleRolloutWriter {
    pub async fn commit_cursor(
        &self,
        source_session_id: SourceSessionId,
        cursor: RolloutCursor,
        health: Option<SourceHealthUpdate>,
    ) -> Result<CommitReceipt, RolloutContractError> {
        let ack = self
            .store
            .commit_rollout_cursor(self.generation, source_session_id, cursor, health)
            .await
            .map_err(|_| RolloutContractError::Commit)?;
        Ok(CommitReceipt {
            committed: true,
            fact_count: 0,
            committed_revision: Some(ack.revision),
        })
    }
}

pub async fn run_rollout_cycle<S, C>(
    source: &mut S,
    sink: &mut C,
) -> Result<Option<CommitReceipt>, RolloutContractError>
where
    S: RolloutEventSource,
    C: RolloutCommitSink,
{
    match source.next_batch().await? {
        Some(batch) => sink.commit_batch(batch).await.map(Some),
        None => Ok(None),
    }
}
