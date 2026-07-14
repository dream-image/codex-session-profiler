use std::fmt;

use sqlx::Type;
use uuid::{Uuid, fmt::Hyphenated};

use crate::privacy::SafeTitle;

pub const NORMALIZED_EVENT_SCHEMA_V1: u16 = 1;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedEventV1 {
    pub schema_version: u16,
    pub source_kind: SourceKind,
    pub event_kind: EventKind,
    pub source_session_id: SourceSessionId,
    pub source_revision: u64,
    pub occurred_at_ms: i64,
    pub observed_at_ms: i64,
    pub archived: bool,
    pub safe_title: Option<SafeTitle>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NormalizedEvent {
    V1(NormalizedEventV1),
}
