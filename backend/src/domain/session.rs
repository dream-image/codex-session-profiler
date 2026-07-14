use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::normalized_event::SourceSessionId;
use crate::domain::source_health::SourceHealth;
use crate::privacy::SafeTitle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecordId(pub Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IgnoredId(pub Uuid);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCandidate {
    pub source_session_id: SourceSessionId,
    pub source_revision: u64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub archived: bool,
    pub explicit_title: Option<SafeTitle>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub record_id: RecordId,
    pub short_id: String,
    pub display_title: String,
    pub has_explicit_title: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub archived: bool,
    pub health: SourceHealth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredSessionRecord {
    pub ignored_id: IgnoredId,
    pub short_id: String,
    pub ignored_at_ms: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScanGeneration(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanReason {
    Startup,
    Rescan,
    Restore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub examined: u64,
    pub discovered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanState {
    Resolving {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    Enumerating {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    Scanning {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    Complete {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    MissingDirectory {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    NoSessions {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    PermissionDenied {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
    IncompatibleFormat {
        generation: ScanGeneration,
        progress: ScanProgress,
    },
}

pub fn format_fallback_title(created_at_ms: i64, source_session_id: &SourceSessionId) -> String {
    let timestamp = DateTime::<Utc>::from_timestamp_millis(created_at_ms)
        .map(|value| value.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "Unknown time".to_owned());
    format!("{timestamp} · {}", source_session_id.short_id())
}
