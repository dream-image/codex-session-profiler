use std::fmt;

use sqlx::Type;
use uuid::{Uuid, fmt::Hyphenated};

use crate::privacy::SafeTitle;

pub const NORMALIZED_EVENT_SCHEMA_V1: u16 = 1;
pub const MAX_SOURCE_REVISION_LEN: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Type)]
#[sqlx(transparent)]
pub struct SourceSessionId(Hyphenated);

impl SourceSessionId {
    pub fn parse(value: &str) -> Option<Self> {
        Uuid::parse_str(value).ok().map(Uuid::hyphenated).map(Self)
    }

    pub fn short_id(&self) -> String {
        self.0
            .as_uuid()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect()
    }

    pub fn as_string(&self) -> String {
        self.0.to_string()
    }
}

impl fmt::Debug for SourceSessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SourceSessionId([REDACTED])")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    CodexDesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    SessionObserved,
    TurnStarted,
    TurnCompleted,
    ItemStarted,
    ItemCompleted,
}

impl EventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionObserved => "session_observed",
            Self::TurnStarted => "turn_started",
            Self::TurnCompleted => "turn_completed",
            Self::ItemStarted => "item_started",
            Self::ItemCompleted => "item_completed",
        }
    }

    pub const fn lifecycle_kind(self) -> LifecycleKind {
        match self {
            Self::SessionObserved => LifecycleKind::Session,
            Self::TurnStarted | Self::TurnCompleted => LifecycleKind::Turn,
            Self::ItemStarted | Self::ItemCompleted => LifecycleKind::Item,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LifecycleKind {
    Session,
    Turn,
    Item,
}

impl LifecycleKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Turn => "turn",
            Self::Item => "item",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedEventV1 {
    pub schema_version: u16,
    pub source_kind: SourceKind,
    pub event_kind: EventKind,
    pub source_session_id: SourceSessionId,
    pub source_revision: String,
    pub occurred_at_ms: i64,
    pub observed_at_ms: i64,
    pub archived: bool,
    pub safe_title: Option<SafeTitle>,
    pub lifecycle_id: Option<String>,
    pub turn_id: Option<String>,
    pub item_id: Option<String>,
    pub item_kind: Option<String>,
    pub status: Option<String>,
    pub tool_kind: Option<String>,
    pub duration_ms: Option<u64>,
    pub time_to_first_token_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NormalizedEvent {
    V1(NormalizedEventV1),
}

pub fn is_valid_source_revision(value: &str) -> bool {
    if !(4..=MAX_SOURCE_REVISION_LEN).contains(&value.len()) {
        return false;
    }
    let suffix = if value.starts_with("o1:") || value.starts_with("l1:") {
        &value[3..]
    } else {
        return false;
    };
    !suffix.is_empty()
        && suffix.as_bytes()[0].is_ascii_digit()
        && suffix.as_bytes()[0] != b'0'
        && suffix.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn is_valid_safe_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}
