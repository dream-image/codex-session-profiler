use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use crate::domain::session::ScanProgress;
use crate::privacy::SafeTitle;
use crate::source::{SafeEventSink, ScanReason, SourceAdapter, SourceAdapterError};

pub struct CodexCatalogAdapter {
    codex_home: PathBuf,
}

impl CodexCatalogAdapter {
    pub fn new(codex_home: impl Into<PathBuf>) -> Self {
        Self {
            codex_home: codex_home.into(),
        }
    }

    fn collect_normalized_events(&self) -> Result<SafeScanBatch, SourceAdapterError> {
        if !self.codex_home.is_dir() {
            return Err(SourceAdapterError::MissingDirectory);
        }

        let titles = load_explicit_titles(&self.codex_home)?;
        let rollout_paths = collect_rollout_paths(&self.codex_home)?;
        let examined = u64::try_from(rollout_paths.len()).unwrap_or(u64::MAX);
        let events = rollout_paths
            .into_iter()
            .filter_map(|path| read_rollout(&path, &titles).transpose())
            .collect::<Result<Vec<_>, _>>()?;

        Ok(SafeScanBatch { examined, events })
    }
}

#[async_trait]
impl SourceAdapter for CodexCatalogAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        let batch = self.collect_normalized_events()?;
        let progress = ScanProgress {
            examined: batch.examined,
            discovered: u64::try_from(batch.events.len()).unwrap_or(u64::MAX),
        };

        for event in batch.events {
            sink.send(event).await?;
        }

        Ok(progress)
    }
}

struct SafeScanBatch {
    examined: u64,
    events: Vec<NormalizedEvent>,
}

#[derive(Deserialize)]
struct RawSessionIndexEntry {
    id: String,
    thread_name: Option<String>,
}

#[derive(Deserialize)]
struct RawEnvelopeKind {
    #[serde(rename = "type")]
    kind: RawEventKind,
    #[serde(default, rename = "payload")]
    _payload: Option<IgnoredAny>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RawEventKind {
    SessionMeta,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct RawSessionMetaEnvelope {
    timestamp: Option<String>,
    payload: RawSessionMeta,
}

#[derive(Deserialize)]
struct RawSessionMeta {
    id: String,
    timestamp: Option<String>,
}

fn load_explicit_titles(
    codex_home: &Path,
) -> Result<HashMap<SourceSessionId, SafeTitle>, SourceAdapterError> {
    let file = match OpenOptions::new()
        .read(true)
        .open(codex_home.join("session_index.jsonl"))
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(map_io_error(&error)),
    };
    let mut titles = HashMap::new();
    let mut reader = BufReader::new(file);
    let mut line = String::new();

    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|error| map_io_error(&error))?
            == 0
        {
            break;
        }
        let Ok(entry) = serde_json::from_str::<RawSessionIndexEntry>(&line) else {
            continue;
        };
        let Some(source_session_id) = SourceSessionId::parse(&entry.id) else {
            continue;
        };
        let Some(title) = entry
            .thread_name
            .as_deref()
            .and_then(SafeTitle::from_session_index_thread_name)
        else {
            continue;
        };
        titles.insert(source_session_id, title);
    }

    Ok(titles)
}

fn collect_rollout_paths(codex_home: &Path) -> Result<Vec<PathBuf>, SourceAdapterError> {
    let sessions = codex_home.join("sessions");
    if !sessions.exists() {
        return Ok(Vec::new());
    }

    let mut paths = Vec::new();
    for year in read_directories(&sessions)? {
        for month in read_directories(&year)? {
            for day in read_directories(&month)? {
                for entry in fs::read_dir(day).map_err(|error| map_io_error(&error))? {
                    let entry = entry.map_err(|error| map_io_error(&error))?;
                    let file_type = entry.file_type().map_err(|error| map_io_error(&error))?;
                    if !file_type.is_file() || file_type.is_symlink() {
                        continue;
                    }
                    let file_name = entry.file_name();
                    let Some(file_name) = file_name.to_str() else {
                        continue;
                    };
                    if file_name.starts_with("rollout-") && file_name.ends_with(".jsonl") {
                        paths.push(entry.path());
                    }
                }
            }
        }
    }
    paths.sort();
    Ok(paths)
}

fn read_directories(parent: &Path) -> Result<Vec<PathBuf>, SourceAdapterError> {
    let mut directories = Vec::new();
    for entry in fs::read_dir(parent).map_err(|error| map_io_error(&error))? {
        let entry = entry.map_err(|error| map_io_error(&error))?;
        let file_type = entry.file_type().map_err(|error| map_io_error(&error))?;
        if file_type.is_dir() && !file_type.is_symlink() {
            directories.push(entry.path());
        }
    }
    directories.sort();
    Ok(directories)
}

fn read_rollout(
    path: &Path,
    titles: &HashMap<SourceSessionId, SafeTitle>,
) -> Result<Option<NormalizedEvent>, SourceAdapterError> {
    let file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|error| map_io_error(&error))?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();

    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|error| map_io_error(&error))?
            == 0
        {
            return Ok(None);
        }
        let Ok(envelope_kind) = serde_json::from_str::<RawEnvelopeKind>(&line) else {
            continue;
        };
        if envelope_kind.kind != RawEventKind::SessionMeta {
            continue;
        }
        let Ok(envelope) = serde_json::from_str::<RawSessionMetaEnvelope>(&line) else {
            continue;
        };
        let Some(source_session_id) = SourceSessionId::parse(&envelope.payload.id) else {
            continue;
        };
        let Some(occurred_at_ms) = envelope
            .payload
            .timestamp
            .as_deref()
            .or(envelope.timestamp.as_deref())
            .and_then(parse_timestamp)
        else {
            continue;
        };
        let source_revision = u64::try_from(occurred_at_ms).unwrap_or_default();
        let event = NormalizedEvent::V1(NormalizedEventV1 {
            schema_version: NORMALIZED_EVENT_SCHEMA_V1,
            source_kind: SourceKind::CodexDesktop,
            event_kind: EventKind::SessionObserved,
            source_session_id,
            source_revision,
            occurred_at_ms,
            observed_at_ms: Utc::now().timestamp_millis(),
            archived: false,
            safe_title: titles.get(&source_session_id).cloned(),
        });

        return Ok(Some(event));
    }
}

fn parse_timestamp(value: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|timestamp| timestamp.timestamp_millis())
}

fn map_io_error(error: &std::io::Error) -> SourceAdapterError {
    match error.kind() {
        std::io::ErrorKind::NotFound => SourceAdapterError::MissingDirectory,
        std::io::ErrorKind::PermissionDenied => SourceAdapterError::PermissionDenied,
        _ => SourceAdapterError::Io,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::PathBuf;

    use tempfile::TempDir;
    use tokio::sync::mpsc;

    use crate::domain::normalized_event::NormalizedEvent;
    use crate::source::{SafeEventSink, ScanReason, SourceAdapter};

    use super::CodexCatalogAdapter;

    const SOURCE_SESSION_ID: &str = "11111111-2222-4333-8444-555555555555";
    const EXPLICIT_TITLE: &str = "Explicit catalog title";
    const PROMPT_CANARY: &str = "short prompt canary";

    #[tokio::test]
    async fn adapter_emits_only_normalized_events() {
        let fixture = Fixture::new(true);
        let before = fs::read(&fixture.rollout).unwrap();
        let (sender, mut receiver) = mpsc::channel(4);
        let sink = SafeEventSink::new(sender);
        let mut adapter = CodexCatalogAdapter::new(fixture.root.path());

        let progress = adapter.scan(ScanReason::Startup, &sink).await.unwrap();
        drop(sink);
        let event = receiver.recv().await.expect("normalized event missing");

        assert_eq!(progress.examined, 1);
        assert_eq!(progress.discovered, 1);
        let NormalizedEvent::V1(event) = event;
        assert_eq!(
            event.safe_title.as_ref().map(|title| title.as_str()),
            Some(EXPLICIT_TITLE)
        );
        assert_eq!(fs::read(&fixture.rollout).unwrap(), before);
    }

    #[tokio::test]
    async fn adapter_ignores_content_payloads() {
        let fixture = Fixture::new(false);
        let (sender, mut receiver) = mpsc::channel(4);
        let sink = SafeEventSink::new(sender);
        let mut adapter = CodexCatalogAdapter::new(fixture.root.path());

        adapter.scan(ScanReason::Startup, &sink).await.unwrap();
        drop(sink);
        let event = receiver.recv().await.expect("normalized event missing");

        let NormalizedEvent::V1(event) = &event;
        assert!(event.safe_title.is_none());
        assert!(!format!("{event:?}").contains(PROMPT_CANARY));
    }

    struct Fixture {
        root: TempDir,
        rollout: PathBuf,
    }

    impl Fixture {
        fn new(with_explicit_title: bool) -> Self {
            let root = tempfile::tempdir().unwrap();
            let session_dir = root.path().join("sessions/2026/07/14");
            fs::create_dir_all(&session_dir).unwrap();

            if with_explicit_title {
                let mut index = File::create(root.path().join("session_index.jsonl")).unwrap();
                writeln!(
                    index,
                    "{{\"id\":\"{SOURCE_SESSION_ID}\",\"thread_name\":\"{EXPLICIT_TITLE}\",\"updated_at\":\"2026-07-14T12:00:01.000Z\"}}"
                )
                .unwrap();
            }

            let rollout = session_dir.join(format!(
                "rollout-2026-07-14T12-00-00-{SOURCE_SESSION_ID}.jsonl"
            ));
            let mut file = File::create(&rollout).unwrap();
            writeln!(
                file,
                "{{\"timestamp\":\"2026-07-14T12:00:00.000Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SOURCE_SESSION_ID}\",\"timestamp\":\"2026-07-14T12:00:00.000Z\"}}}}"
            )
            .unwrap();
            writeln!(
                file,
                "{{\"timestamp\":\"2026-07-14T12:00:01.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"{PROMPT_CANARY}\"}}}}"
            )
            .unwrap();

            Self { root, rollout }
        }
    }
}
