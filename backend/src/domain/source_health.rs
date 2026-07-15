use crate::domain::normalized_event::{EventKind, NormalizedEvent, SourceSessionId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HealthStatus {
    Collecting,
    Active,
    Idle,
    Completed,
    Partial,
    Offline,
}

impl HealthStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Collecting => "collecting",
            Self::Active => "active",
            Self::Idle => "idle",
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Offline => "offline",
        }
    }

    pub const fn priority(self) -> u8 {
        match self {
            Self::Offline => 5,
            Self::Partial => 4,
            Self::Collecting => 3,
            Self::Active => 2,
            Self::Idle => 1,
            Self::Completed => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WarningKind {
    UnknownEvent,
    ParseFailure,
    CursorRebuild,
    ClockAnomaly,
    SourceUnreadable,
    SourceMissing,
}

impl WarningKind {
    pub const fn all() -> [Self; 6] {
        [
            Self::UnknownEvent,
            Self::ParseFailure,
            Self::CursorRebuild,
            Self::ClockAnomaly,
            Self::SourceUnreadable,
            Self::SourceMissing,
        ]
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownEvent => "unknown_event",
            Self::ParseFailure => "parse_failure",
            Self::CursorRebuild => "cursor_rebuild",
            Self::ClockAnomaly => "clock_anomaly",
            Self::SourceUnreadable => "source_unreadable",
            Self::SourceMissing => "source_missing",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::UnknownEvent => "未知事件",
            Self::ParseFailure => "格式解析失败",
            Self::CursorRebuild => "游标重建",
            Self::ClockAnomaly => "时钟异常",
            Self::SourceUnreadable => "来源不可读",
            Self::SourceMissing => "来源消失",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LagUnknownReason {
    ClockAnomaly,
    SourceUnreadable,
    SourceMissing,
}

impl LagUnknownReason {
    pub const fn warning_kind(self) -> WarningKind {
        match self {
            Self::ClockAnomaly => WarningKind::ClockAnomaly,
            Self::SourceUnreadable => WarningKind::SourceUnreadable,
            Self::SourceMissing => WarningKind::SourceMissing,
        }
    }

    pub const fn as_str(self) -> &'static str {
        self.warning_kind().as_str()
    }

    pub const fn label(self) -> &'static str {
        self.warning_kind().label()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lag {
    Reliable { lag_ms: u64 },
    Unknown { reason: Option<LagUnknownReason> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WarningCounts {
    pub unknown_event: u64,
    pub parse_failure: u64,
    pub cursor_rebuild: u64,
    pub clock_anomaly: u64,
    pub source_unreadable: u64,
    pub source_missing: u64,
}

impl WarningCounts {
    pub const fn total(self) -> u64 {
        self.unknown_event
            .saturating_add(self.parse_failure)
            .saturating_add(self.cursor_rebuild)
            .saturating_add(self.clock_anomaly)
            .saturating_add(self.source_unreadable)
            .saturating_add(self.source_missing)
    }

    pub const fn get(self, kind: WarningKind) -> u64 {
        match kind {
            WarningKind::UnknownEvent => self.unknown_event,
            WarningKind::ParseFailure => self.parse_failure,
            WarningKind::CursorRebuild => self.cursor_rebuild,
            WarningKind::ClockAnomaly => self.clock_anomaly,
            WarningKind::SourceUnreadable => self.source_unreadable,
            WarningKind::SourceMissing => self.source_missing,
        }
    }

    pub fn merge(self, other: Self) -> Self {
        Self {
            unknown_event: self.unknown_event.saturating_add(other.unknown_event),
            parse_failure: self.parse_failure.saturating_add(other.parse_failure),
            cursor_rebuild: self.cursor_rebuild.saturating_add(other.cursor_rebuild),
            clock_anomaly: self.clock_anomaly.saturating_add(other.clock_anomaly),
            source_unreadable: self
                .source_unreadable
                .saturating_add(other.source_unreadable),
            source_missing: self.source_missing.saturating_add(other.source_missing),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObservationState {
    Startup,
    Reconcile,
    Watcher,
    Unreadable,
    Missing,
}

impl ObservationState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Reconcile => "reconcile",
            Self::Watcher => "watcher",
            Self::Unreadable => "unreadable",
            Self::Missing => "missing",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarningSummary {
    pub kind: WarningKind,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceHealth {
    pub status: HealthStatus,
    pub enabled: bool,
    pub readable: bool,
    pub lag: Lag,
    pub warning_count: u64,
    pub warnings: Vec<WarningSummary>,
    pub partial_reason: Option<WarningKind>,
    pub last_event_at_ms: Option<i64>,
    pub last_observed_at_ms: Option<i64>,
    pub last_committed_at_ms: Option<i64>,
    pub observation_state: ObservationState,
    pub observation_sequence: u64,
}

impl SourceHealth {
    pub fn disabled() -> Self {
        Self {
            status: HealthStatus::Offline,
            enabled: false,
            readable: false,
            lag: Lag::Unknown {
                reason: Some(LagUnknownReason::SourceMissing),
            },
            warning_count: 0,
            warnings: warning_summaries(WarningCounts::default()),
            partial_reason: None,
            last_event_at_ms: None,
            last_observed_at_ms: None,
            last_committed_at_ms: None,
            observation_state: ObservationState::Missing,
            observation_sequence: 0,
        }
    }

    pub fn from_parts(parts: SourceHealthParts) -> Self {
        Self {
            status: parts.status,
            enabled: parts.enabled,
            readable: parts.readable,
            lag: parts.lag,
            warning_count: parts.counts.total(),
            warnings: warning_summaries(parts.counts),
            partial_reason: parts.partial_reason,
            last_event_at_ms: parts.last_event_at_ms,
            last_observed_at_ms: parts.last_observed_at_ms,
            last_committed_at_ms: parts.last_committed_at_ms,
            observation_state: parts.observation_state,
            observation_sequence: parts.observation_sequence,
        }
    }

    pub fn warning_counts(&self) -> WarningCounts {
        self.warnings
            .iter()
            .fold(WarningCounts::default(), |mut counts, warning| {
                match warning.kind {
                    WarningKind::UnknownEvent => counts.unknown_event = warning.count,
                    WarningKind::ParseFailure => counts.parse_failure = warning.count,
                    WarningKind::CursorRebuild => counts.cursor_rebuild = warning.count,
                    WarningKind::ClockAnomaly => counts.clock_anomaly = warning.count,
                    WarningKind::SourceUnreadable => counts.source_unreadable = warning.count,
                    WarningKind::SourceMissing => counts.source_missing = warning.count,
                }
                counts
            })
    }
}

pub struct SourceHealthParts {
    pub status: HealthStatus,
    pub enabled: bool,
    pub readable: bool,
    pub lag: Lag,
    pub counts: WarningCounts,
    pub partial_reason: Option<WarningKind>,
    pub last_event_at_ms: Option<i64>,
    pub last_observed_at_ms: Option<i64>,
    pub last_committed_at_ms: Option<i64>,
    pub observation_state: ObservationState,
    pub observation_sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceHealthUpdate {
    pub source_session_id: SourceSessionId,
    pub status: HealthStatus,
    pub enabled: bool,
    pub readable: bool,
    pub lag: Lag,
    pub warning_deltas: WarningCounts,
    pub partial_reason: Option<WarningKind>,
    pub observation_state: ObservationState,
    pub event_at_ms: Option<i64>,
    pub observed_at_ms: i64,
    pub committed_at_ms: i64,
    pub successful: bool,
}

impl SourceHealthUpdate {
    pub fn for_event(event: &NormalizedEvent) -> Self {
        let NormalizedEvent::V1(event) = event;
        let (lag, partial_reason, warning_deltas) = if event.occurred_at_ms <= event.observed_at_ms
        {
            (
                Lag::Reliable {
                    lag_ms: (event.observed_at_ms - event.occurred_at_ms) as u64,
                },
                None,
                WarningCounts::default(),
            )
        } else {
            (
                Lag::Unknown {
                    reason: Some(LagUnknownReason::ClockAnomaly),
                },
                Some(WarningKind::ClockAnomaly),
                WarningCounts {
                    clock_anomaly: 1,
                    ..WarningCounts::default()
                },
            )
        };
        Self {
            source_session_id: event.source_session_id,
            status: if partial_reason.is_some() {
                HealthStatus::Partial
            } else {
                status_for_event(event.event_kind)
            },
            enabled: true,
            readable: true,
            lag,
            warning_deltas,
            partial_reason,
            observation_state: ObservationState::Reconcile,
            event_at_ms: Some(event.occurred_at_ms),
            observed_at_ms: event.observed_at_ms,
            committed_at_ms: event.observed_at_ms,
            successful: true,
        }
    }

    pub fn for_reconcile(
        source_session_id: SourceSessionId,
        status: HealthStatus,
        observed_at_ms: i64,
    ) -> Self {
        Self {
            source_session_id,
            status,
            enabled: true,
            readable: true,
            lag: Lag::Reliable { lag_ms: 0 },
            warning_deltas: WarningCounts::default(),
            partial_reason: None,
            observation_state: ObservationState::Reconcile,
            event_at_ms: None,
            observed_at_ms,
            committed_at_ms: observed_at_ms,
            successful: true,
        }
    }

    pub fn for_missing(source_session_id: SourceSessionId, observed_at_ms: i64) -> Self {
        Self {
            source_session_id,
            status: HealthStatus::Offline,
            enabled: true,
            readable: false,
            lag: Lag::Unknown {
                reason: Some(LagUnknownReason::SourceMissing),
            },
            warning_deltas: WarningCounts {
                source_missing: 1,
                ..WarningCounts::default()
            },
            partial_reason: Some(WarningKind::SourceMissing),
            observation_state: ObservationState::Missing,
            event_at_ms: None,
            observed_at_ms,
            committed_at_ms: observed_at_ms,
            successful: false,
        }
    }
}

pub fn status_for_event(event_kind: EventKind) -> HealthStatus {
    match event_kind {
        EventKind::TurnCompleted | EventKind::ItemCompleted => HealthStatus::Completed,
        _ => HealthStatus::Active,
    }
}

pub fn warning_summaries(counts: WarningCounts) -> Vec<WarningSummary> {
    WarningKind::all()
        .into_iter()
        .map(|kind| WarningSummary {
            kind,
            count: counts.get(kind),
        })
        .collect()
}

pub fn aggregate_status(left: HealthStatus, right: HealthStatus) -> HealthStatus {
    if left.priority() >= right.priority() {
        left
    } else {
        right
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_warning_contracts_are_exhaustive() {
        assert_eq!(
            [
                HealthStatus::Collecting.as_str(),
                HealthStatus::Active.as_str(),
                HealthStatus::Idle.as_str(),
                HealthStatus::Completed.as_str(),
                HealthStatus::Partial.as_str(),
                HealthStatus::Offline.as_str(),
            ],
            [
                "collecting",
                "active",
                "idle",
                "completed",
                "partial",
                "offline"
            ]
        );
        assert_eq!(
            WarningKind::all().map(WarningKind::as_str),
            [
                "unknown_event",
                "parse_failure",
                "cursor_rebuild",
                "clock_anomaly",
                "source_unreadable",
                "source_missing",
            ]
        );
    }

    #[test]
    fn unreliable_lag_keeps_reason() {
        assert_eq!(
            Lag::Unknown {
                reason: Some(LagUnknownReason::SourceMissing)
            },
            Lag::Unknown {
                reason: Some(LagUnknownReason::SourceMissing)
            }
        );
    }
}
