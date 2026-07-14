use serde::{Deserialize, Serialize};

use crate::domain::session::{IgnoredSessionRecord, ScanProgress, ScanState, SessionRecord};
use crate::domain::source_health::{Lag, LagUnknownReason, SourceHealth, WarningKind};
use crate::store::queries::CatalogDbSnapshot;
use crate::store::{ClearAllAck, ClearAllConflict};

use super::security::ProcessSecurityState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSnapshotDto {
    revision: u64,
    server_instance_id: String,
    resolved_codex_home: String,
    scan: ScanStateDto,
    rollout: SourceHealthDto,
    sessions: Vec<SessionDto>,
    ignored: Vec<IgnoredSessionDto>,
    mutation_token: String,
}

impl CatalogSnapshotDto {
    pub fn from_db_snapshot(
        snapshot: CatalogDbSnapshot,
        resolved_codex_home: &str,
        security: &ProcessSecurityState,
    ) -> Self {
        Self {
            revision: snapshot.revision,
            server_instance_id: security.server_instance_id().to_owned(),
            resolved_codex_home: resolved_codex_home.to_owned(),
            scan: snapshot.scan.into(),
            rollout: snapshot.rollout.into(),
            sessions: snapshot
                .sessions
                .into_iter()
                .map(SessionDto::from)
                .collect(),
            ignored: snapshot
                .ignored
                .into_iter()
                .map(IgnoredSessionDto::from)
                .collect(),
            mutation_token: security.mutation_token().to_owned(),
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ScanStateDto {
    Resolving {
        generation: u64,
        progress: ScanProgressDto,
    },
    Enumerating {
        generation: u64,
        progress: ScanProgressDto,
    },
    Scanning {
        generation: u64,
        progress: ScanProgressDto,
    },
    Complete {
        generation: u64,
        progress: ScanProgressDto,
    },
    MissingDirectory {
        generation: u64,
        progress: ScanProgressDto,
    },
    NoSessions {
        generation: u64,
        progress: ScanProgressDto,
    },
    PermissionDenied {
        generation: u64,
        progress: ScanProgressDto,
    },
    IncompatibleFormat {
        generation: u64,
        progress: ScanProgressDto,
    },
}

impl From<ScanState> for ScanStateDto {
    fn from(state: ScanState) -> Self {
        match state {
            ScanState::Resolving {
                generation,
                progress,
            } => Self::Resolving {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::Enumerating {
                generation,
                progress,
            } => Self::Enumerating {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::Scanning {
                generation,
                progress,
            } => Self::Scanning {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::Complete {
                generation,
                progress,
            } => Self::Complete {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::MissingDirectory {
                generation,
                progress,
            } => Self::MissingDirectory {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::NoSessions {
                generation,
                progress,
            } => Self::NoSessions {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::PermissionDenied {
                generation,
                progress,
            } => Self::PermissionDenied {
                generation: generation.0,
                progress: progress.into(),
            },
            ScanState::IncompatibleFormat {
                generation,
                progress,
            } => Self::IncompatibleFormat {
                generation: generation.0,
                progress: progress.into(),
            },
        }
    }
}

#[derive(Serialize)]
pub struct ScanProgressDto {
    examined: u64,
    discovered: u64,
}

impl From<ScanProgress> for ScanProgressDto {
    fn from(progress: ScanProgress) -> Self {
        Self {
            examined: progress.examined,
            discovered: progress.discovered,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    record_id: String,
    short_id: String,
    display_title: String,
    has_explicit_title: bool,
    created_at: i64,
    updated_at: i64,
    archived: bool,
    health: SourceHealthDto,
}

impl From<SessionRecord> for SessionDto {
    fn from(record: SessionRecord) -> Self {
        Self {
            record_id: record.record_id.0.to_string(),
            short_id: record.short_id,
            display_title: record.display_title,
            has_explicit_title: record.has_explicit_title,
            created_at: record.created_at_ms,
            updated_at: record.updated_at_ms,
            archived: record.archived,
            health: record.health.into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceHealthDto {
    status: &'static str,
    enabled: bool,
    readable: bool,
    lag: LagDto,
    warning_count: u64,
    warnings: Vec<WarningDto>,
    partial_reason: Option<ReasonDto>,
    last_event_at: Option<i64>,
    last_observed_at: Option<i64>,
    last_committed_at: Option<i64>,
    observation_state: &'static str,
    observation_sequence: u64,
}

impl From<SourceHealth> for SourceHealthDto {
    fn from(health: SourceHealth) -> Self {
        Self {
            status: health.status.as_str(),
            enabled: health.enabled,
            readable: health.readable,
            lag: health.lag.into(),
            warning_count: health.warning_count,
            warnings: health.warnings.into_iter().map(WarningDto::from).collect(),
            partial_reason: health.partial_reason.map(ReasonDto::from),
            last_event_at: health.last_event_at_ms,
            last_observed_at: health.last_observed_at_ms,
            last_committed_at: health.last_committed_at_ms,
            observation_state: health.observation_state.as_str(),
            observation_sequence: health.observation_sequence,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LagDto {
    Reliable {
        #[serde(rename = "lagMs")]
        lag_ms: u64,
    },
    Unknown {
        reason: Option<&'static str>,
        label: Option<&'static str>,
        display: String,
    },
}

impl From<Lag> for LagDto {
    fn from(lag: Lag) -> Self {
        match lag {
            Lag::Reliable { lag_ms } => Self::Reliable { lag_ms },
            Lag::Unknown { reason } => Self::Unknown {
                reason: reason.map(LagUnknownReason::as_str),
                label: reason.map(LagUnknownReason::label),
                display: lag_display(reason),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WarningDto {
    kind: &'static str,
    label: &'static str,
    count: u64,
}

impl From<crate::domain::source_health::WarningSummary> for WarningDto {
    fn from(warning: crate::domain::source_health::WarningSummary) -> Self {
        Self {
            kind: warning.kind.as_str(),
            label: warning.kind.label(),
            count: warning.count,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasonDto {
    kind: &'static str,
    label: &'static str,
}

impl From<WarningKind> for ReasonDto {
    fn from(reason: WarningKind) -> Self {
        Self {
            kind: reason.as_str(),
            label: reason.label(),
        }
    }
}

fn lag_display(reason: Option<LagUnknownReason>) -> String {
    match reason {
        Some(reason) => format!("采集延迟：unknown（{}）", reason.label()),
        None => "采集延迟：unknown".to_owned(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoredSessionDto {
    ignored_id: String,
    short_id: String,
    ignored_at: i64,
}

impl From<IgnoredSessionRecord> for IgnoredSessionDto {
    fn from(record: IgnoredSessionRecord) -> Self {
        Self {
            ignored_id: record.ignored_id.0.to_string(),
            short_id: record.short_id,
            ignored_at: record.ignored_at_ms,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmptyMutationRequest {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClearSessionsRequest {
    pub confirmation: String,
    pub expected_revision: u64,
    pub expected_count: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearSessionsResponse {
    revision: u64,
    cleared_count: u64,
}

impl From<ClearAllAck> for ClearSessionsResponse {
    fn from(ack: ClearAllAck) -> Self {
        Self {
            revision: ack.revision,
            cleared_count: ack.cleared_count,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearSessionsConflictResponse {
    current_revision: u64,
    current_count: u64,
}

impl From<ClearAllConflict> for ClearSessionsConflictResponse {
    fn from(conflict: ClearAllConflict) -> Self {
        Self {
            current_revision: conflict.current_revision,
            current_count: conflict.current_count,
        }
    }
}
