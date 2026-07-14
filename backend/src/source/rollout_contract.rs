use async_trait::async_trait;
use thiserror::Error;

use crate::domain::normalized_event::NormalizedEvent;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RolloutCursor {
    pub byte_offset: u64,
    pub logical_line_ordinal: u64,
}

impl RolloutCursor {
    pub const fn new(byte_offset: u64, logical_line_ordinal: u64) -> Self {
        Self {
            byte_offset,
            logical_line_ordinal,
        }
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
}

#[async_trait]
pub trait RolloutCommitSink: Send {
    async fn commit_batch(
        &mut self,
        batch: RolloutBatch,
    ) -> Result<CommitReceipt, RolloutContractError>;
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
