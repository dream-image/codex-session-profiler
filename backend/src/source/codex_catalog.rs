use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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
use crate::source::file_cursor::{FileIdentity, inspect_file};
use crate::source::rollout_contract::{
    RolloutBatch, RolloutContractError, RolloutCursor, RolloutEventSource,
    StoreHandleRolloutWriter, run_rollout_cycle,
};
use crate::source::rollout_tail::JsonlRolloutTailer;
use crate::source::{SafeEventSink, ScanReason, SourceAdapter, SourceAdapterError};
use crate::store::StoreHandle;

const MAX_JSONL_LINE_BYTES: usize = 1024 * 1024;

pub struct CodexCatalogAdapter {
    codex_home: PathBuf,
    database_path: Option<PathBuf>,
}

impl CodexCatalogAdapter {
    pub fn new(codex_home: impl Into<PathBuf>) -> Self {
        Self {
            codex_home: codex_home.into(),
            database_path: None,
        }
    }

    pub fn with_database_path(mut self, database_path: impl Into<PathBuf>) -> Self {
        self.database_path = Some(database_path.into());
        self
    }
}

#[async_trait]
impl SourceAdapter for CodexCatalogAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        let codex_home = self.codex_home.clone();
        let plan = tokio::task::spawn_blocking(move || build_discovery_plan(&codex_home))
            .await
            .map_err(|_| SourceAdapterError::Io)??;
        let examined = u64::try_from(plan.candidates.len()).unwrap_or(u64::MAX);
        let mut discovered = 0_u64;
        let mut permission_errors = 0_u64;
        let mut incompatible_errors = 0_u64;

        for candidate in plan.candidates {
            let titles = plan.titles.clone();
            match tokio::task::spawn_blocking(move || read_rollout(&candidate, &titles))
                .await
                .map_err(|_| SourceAdapterError::Io)?
            {
                Ok(Some(event)) => {
                    sink.send(event).await?;
                    discovered = discovered.saturating_add(1);
                }
                Ok(None) => {
                    incompatible_errors = incompatible_errors.saturating_add(1);
                }
                Err(SourceAdapterError::PermissionDenied) => {
                    permission_errors = permission_errors.saturating_add(1);
                }
                Err(_) => {
                    incompatible_errors = incompatible_errors.saturating_add(1);
                }
            }
        }

        if discovered == 0 && permission_errors > 0 {
            return Err(SourceAdapterError::PermissionDenied);
        }
        if discovered == 0 && incompatible_errors > 0 {
            return Err(SourceAdapterError::IncompatibleFormat);
        }

        Ok(ScanProgress {
            examined,
            discovered,
        })
    }

    async fn scan_rollout(
        &mut self,
        _reason: ScanReason,
        generation: crate::domain::session::ScanGeneration,
        store: StoreHandle,
    ) -> Option<Result<ScanProgress, SourceAdapterError>> {
        let database_path = self.database_path.clone()?;
        let codex_home = self.codex_home.clone();
        Some(
            async move {
                let plan = tokio::task::spawn_blocking(move || build_discovery_plan(&codex_home))
                    .await
                    .map_err(|_| SourceAdapterError::Io)??;
                let examined = u64::try_from(plan.candidates.len()).unwrap_or(u64::MAX);
                let mut discovered = 0_u64;
                for candidate in plan.candidates {
                    let mut writer = StoreHandleRolloutWriter::new(store.clone(), generation);
                    if candidate.archived && candidate.compressed {
                        let mut replayer =
                            ZstdRolloutReplayer::new(candidate.path, plan.titles.clone())
                                .map_err(|_| SourceAdapterError::Io)?;
                        discovered = discovered.saturating_add(
                            ingest_rollout_source(&mut replayer, &mut writer).await?,
                        );
                    } else {
                        let mut tailer = JsonlRolloutTailer::new(
                            candidate.path,
                            candidate.archived,
                            plan.titles.clone(),
                            database_path.clone(),
                        );
                        discovered = discovered
                            .saturating_add(ingest_rollout_source(&mut tailer, &mut writer).await?);
                    }
                }
                Ok(ScanProgress {
                    examined,
                    discovered,
                })
            }
            .await,
        )
    }
}

async fn ingest_rollout_source<S: RolloutEventSource>(
    source: &mut S,
    writer: &mut StoreHandleRolloutWriter,
) -> Result<u64, SourceAdapterError> {
    let mut discovered = 0_u64;
    while let Some(receipt) = run_rollout_cycle(source, writer)
        .await
        .map_err(|_| SourceAdapterError::Io)?
    {
        discovered = discovered.saturating_add(receipt.fact_count);
    }
    Ok(discovered)
}

type ArchiveReader = BufReader<zstd::stream::read::Decoder<'static, BufReader<File>>>;

pub(crate) struct ZstdRolloutReplayer {
    path: PathBuf,
    archived: bool,
    titles: HashMap<SourceSessionId, SafeTitle>,
    identity: FileIdentity,
    reader: Option<ArchiveReader>,
    logical_line_ordinal: u64,
}

impl ZstdRolloutReplayer {
    pub(crate) fn new(
        path: impl Into<PathBuf>,
        titles: HashMap<SourceSessionId, SafeTitle>,
    ) -> io::Result<Self> {
        let path = path.into();
        let identity = inspect_file(&path)?;
        Ok(Self {
            path,
            archived: true,
            titles,
            identity,
            reader: None,
            logical_line_ordinal: 0,
        })
    }
}

#[async_trait]
impl RolloutEventSource for ZstdRolloutReplayer {
    async fn next_batch(&mut self) -> Result<Option<RolloutBatch>, RolloutContractError> {
        let path = self.path.clone();
        let archived = self.archived;
        let titles = self.titles.clone();
        let identity = self.identity.clone();
        let reader = self.reader.take();
        let logical_line_ordinal = self.logical_line_ordinal;
        let result = tokio::task::spawn_blocking(move || {
            read_archive_batch(
                &path,
                archived,
                &titles,
                identity,
                reader,
                logical_line_ordinal,
            )
        })
        .await
        .map_err(|_| RolloutContractError::Source)?
        .map_err(|_| RolloutContractError::Source)?;
        self.reader = result.reader;
        self.logical_line_ordinal = result.logical_line_ordinal;
        Ok(result.batch)
    }
}

struct ArchiveBatchRead {
    batch: Option<RolloutBatch>,
    reader: Option<ArchiveReader>,
    logical_line_ordinal: u64,
}

fn read_archive_batch(
    path: &Path,
    archived: bool,
    titles: &HashMap<SourceSessionId, SafeTitle>,
    identity: FileIdentity,
    reader: Option<ArchiveReader>,
    mut logical_line_ordinal: u64,
) -> io::Result<ArchiveBatchRead> {
    let mut reader = match reader {
        Some(reader) => reader,
        None => {
            let file = File::open(path)?;
            let decoder = zstd::stream::read::Decoder::new(file)?;
            BufReader::new(decoder)
        }
    };
    let mut line = Vec::new();
    loop {
        match read_bounded_line(&mut reader, &mut line)? {
            BoundedLine::Eof => {
                return Ok(ArchiveBatchRead {
                    batch: None,
                    reader: None,
                    logical_line_ordinal,
                });
            }
            BoundedLine::Oversized => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
            }
            BoundedLine::Line => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
                if let Some(event) =
                    parse_session_meta_line(&line, titles, archived, logical_line_ordinal)
                {
                    let cursor = RolloutCursor::with_file_state(
                        0,
                        logical_line_ordinal,
                        identity.key.clone(),
                        identity.key.clone(),
                        identity.size,
                        identity.modified_at_ms,
                        true,
                    );
                    return Ok(ArchiveBatchRead {
                        batch: Some(RolloutBatch::new(vec![event], cursor)),
                        reader: Some(reader),
                        logical_line_ordinal,
                    });
                }
            }
        }
    }
}

struct DiscoveryPlan {
    titles: HashMap<SourceSessionId, SafeTitle>,
    candidates: Vec<RolloutCandidate>,
}

#[derive(Clone)]
struct RolloutCandidate {
    path: PathBuf,
    archived: bool,
    compressed: bool,
    modified: SystemTime,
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

fn build_discovery_plan(codex_home: &Path) -> Result<DiscoveryPlan, SourceAdapterError> {
    let metadata = fs::metadata(codex_home).map_err(|error| map_root_error(&error))?;
    if !metadata.is_dir() {
        return Err(SourceAdapterError::MissingDirectory);
    }

    let titles = load_explicit_titles(codex_home)?;
    let mut candidates = collect_active_candidates(codex_home)?;
    candidates.extend(collect_archived_candidates(codex_home)?);
    candidates.sort_by(|left, right| {
        left.archived
            .cmp(&right.archived)
            .then_with(|| right.modified.cmp(&left.modified))
            .then_with(|| left.path.cmp(&right.path))
    });
    Ok(DiscoveryPlan { titles, candidates })
}

fn load_explicit_titles(
    codex_home: &Path,
) -> Result<HashMap<SourceSessionId, SafeTitle>, SourceAdapterError> {
    let index_path = codex_home.join("session_index.jsonl");
    let metadata = match fs::symlink_metadata(&index_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(map_io_error(&error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Ok(HashMap::new());
    }
    let file = match OpenOptions::new().read(true).open(index_path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(map_io_error(&error)),
    };
    let mut titles = HashMap::new();
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();

    loop {
        match read_bounded_line(&mut reader, &mut line).map_err(|error| map_io_error(&error))? {
            BoundedLine::Eof => break,
            BoundedLine::Oversized => continue,
            BoundedLine::Line => {}
        }
        let Ok(entry) = serde_json::from_slice::<RawSessionIndexEntry>(&line) else {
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

fn collect_active_candidates(
    codex_home: &Path,
) -> Result<Vec<RolloutCandidate>, SourceAdapterError> {
    let sessions = codex_home.join("sessions");
    if !is_real_directory(&sessions)? {
        return Ok(Vec::new());
    }

    let mut candidates = Vec::new();
    for year in read_directories(&sessions, |name| numeric_component(name, 4))? {
        for month in read_directories(&year, |name| numeric_component(name, 2))? {
            for day in read_directories(&month, |name| numeric_component(name, 2))? {
                collect_rollout_files(&day, false, &mut candidates)?;
            }
        }
    }
    Ok(candidates)
}

fn collect_archived_candidates(
    codex_home: &Path,
) -> Result<Vec<RolloutCandidate>, SourceAdapterError> {
    let archived = codex_home.join("archived_sessions");
    if !is_real_directory(&archived)? {
        return Ok(Vec::new());
    }
    let mut candidates = Vec::new();
    collect_rollout_files(&archived, true, &mut candidates)?;
    Ok(candidates)
}

fn is_real_directory(path: &Path) -> Result<bool, SourceAdapterError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir() && !metadata.file_type().is_symlink()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(map_io_error(&error)),
    }
}

fn read_directories(
    parent: &Path,
    accepts_name: impl Fn(&str) -> bool,
) -> Result<Vec<PathBuf>, SourceAdapterError> {
    let mut directories = Vec::new();
    for entry in fs::read_dir(parent).map_err(|error| map_io_error(&error))? {
        let entry = entry.map_err(|error| map_io_error(&error))?;
        let file_type = entry.file_type().map_err(|error| map_io_error(&error))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if file_type.is_dir() && !file_type.is_symlink() && accepts_name(&name) {
            directories.push(entry.path());
        }
    }
    directories.sort();
    Ok(directories)
}

fn numeric_component(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn collect_rollout_files(
    directory: &Path,
    archived: bool,
    candidates: &mut Vec<RolloutCandidate>,
) -> Result<(), SourceAdapterError> {
    for entry in fs::read_dir(directory).map_err(|error| map_io_error(&error))? {
        let entry = entry.map_err(|error| map_io_error(&error))?;
        let file_type = entry.file_type().map_err(|error| map_io_error(&error))?;
        if !file_type.is_file() || file_type.is_symlink() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let compressed = file_name.ends_with(".jsonl.zst");
        if !file_name.starts_with("rollout-") || !(compressed || file_name.ends_with(".jsonl")) {
            continue;
        }
        let metadata = entry.metadata().map_err(|error| map_io_error(&error))?;
        candidates.push(RolloutCandidate {
            path: entry.path(),
            archived,
            compressed,
            modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }
    Ok(())
}

fn read_rollout(
    candidate: &RolloutCandidate,
    titles: &HashMap<SourceSessionId, SafeTitle>,
) -> Result<Option<NormalizedEvent>, SourceAdapterError> {
    let metadata = fs::symlink_metadata(&candidate.path).map_err(|error| map_io_error(&error))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Ok(None);
    }
    let file = File::open(&candidate.path).map_err(|error| map_io_error(&error))?;
    if candidate.compressed {
        let decoder = zstd::stream::read::Decoder::new(file)
            .map_err(|_| SourceAdapterError::IncompatibleFormat)?;
        read_rollout_lines(BufReader::new(decoder), titles, candidate.archived)
    } else {
        read_rollout_lines(BufReader::new(file), titles, candidate.archived)
    }
}

fn read_rollout_lines<R: BufRead>(
    mut reader: R,
    titles: &HashMap<SourceSessionId, SafeTitle>,
    archived: bool,
) -> Result<Option<NormalizedEvent>, SourceAdapterError> {
    let mut line = Vec::new();
    loop {
        match read_bounded_line(&mut reader, &mut line).map_err(|error| map_io_error(&error))? {
            BoundedLine::Eof => return Ok(None),
            BoundedLine::Oversized => continue,
            BoundedLine::Line => {}
        }
        let Ok(envelope_kind) = serde_json::from_slice::<RawEnvelopeKind>(&line) else {
            continue;
        };
        if envelope_kind.kind != RawEventKind::SessionMeta {
            continue;
        }
        let Ok(envelope) = serde_json::from_slice::<RawSessionMetaEnvelope>(&line) else {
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
        let source_revision = format!("l1:{}", occurred_at_ms.max(1));
        return Ok(Some(NormalizedEvent::V1(NormalizedEventV1 {
            schema_version: NORMALIZED_EVENT_SCHEMA_V1,
            source_kind: SourceKind::CodexDesktop,
            event_kind: EventKind::SessionObserved,
            source_session_id,
            source_revision,
            occurred_at_ms,
            observed_at_ms: Utc::now().timestamp_millis(),
            archived,
            safe_title: titles.get(&source_session_id).cloned(),
            lifecycle_id: None,
            turn_id: None,
            item_id: None,
            item_kind: None,
            status: None,
            tool_kind: None,
        })));
    }
}

pub(crate) fn parse_session_meta_line(
    line: &[u8],
    titles: &HashMap<SourceSessionId, SafeTitle>,
    archived: bool,
    logical_line_ordinal: u64,
) -> Option<NormalizedEvent> {
    let envelope_kind = serde_json::from_slice::<RawEnvelopeKind>(line).ok()?;
    if envelope_kind.kind != RawEventKind::SessionMeta {
        return None;
    }
    let envelope = serde_json::from_slice::<RawSessionMetaEnvelope>(line).ok()?;
    let source_session_id = SourceSessionId::parse(&envelope.payload.id)?;
    let occurred_at_ms = envelope
        .payload
        .timestamp
        .as_deref()
        .or(envelope.timestamp.as_deref())
        .and_then(parse_timestamp)?;
    Some(NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id,
        source_revision: format!("l1:{}", logical_line_ordinal.max(1)),
        occurred_at_ms,
        observed_at_ms: Utc::now().timestamp_millis(),
        archived,
        safe_title: titles.get(&source_session_id).cloned(),
        lifecycle_id: None,
        turn_id: None,
        item_id: None,
        item_kind: None,
        status: None,
        tool_kind: None,
    }))
}

enum BoundedLine {
    Eof,
    Line,
    Oversized,
}

fn read_bounded_line<R: BufRead>(reader: &mut R, output: &mut Vec<u8>) -> io::Result<BoundedLine> {
    output.clear();
    let mut oversized = false;
    let mut consumed_any = false;

    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if !consumed_any {
                BoundedLine::Eof
            } else if oversized {
                BoundedLine::Oversized
            } else {
                BoundedLine::Line
            });
        }
        let chunk_len = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |position| position + 1);
        let ends_line = available.get(chunk_len.saturating_sub(1)) == Some(&b'\n');
        if !oversized {
            if output.len().saturating_add(chunk_len) > MAX_JSONL_LINE_BYTES {
                oversized = true;
                output.clear();
            } else {
                output.extend_from_slice(&available[..chunk_len]);
            }
        }
        reader.consume(chunk_len);
        consumed_any = true;
        if ends_line {
            return Ok(if oversized {
                BoundedLine::Oversized
            } else {
                BoundedLine::Line
            });
        }
    }
}

fn parse_timestamp(value: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|timestamp| timestamp.timestamp_millis())
}

fn map_root_error(error: &io::Error) -> SourceAdapterError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
            SourceAdapterError::MissingDirectory
        }
        io::ErrorKind::PermissionDenied => SourceAdapterError::PermissionDenied,
        _ => SourceAdapterError::Io,
    }
}

fn map_io_error(error: &io::Error) -> SourceAdapterError {
    match error.kind() {
        io::ErrorKind::NotFound => SourceAdapterError::IncompatibleFormat,
        io::ErrorKind::PermissionDenied => SourceAdapterError::PermissionDenied,
        _ => SourceAdapterError::Io,
    }
}

impl PartialEq for RolloutCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for RolloutCandidate {}

impl PartialOrd for RolloutCandidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RolloutCandidate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.path.cmp(&other.path)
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
