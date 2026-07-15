use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId, is_valid_safe_label,
};
use crate::domain::session::ScanProgress;
use crate::domain::source_health::{HealthStatus, SourceHealthUpdate};
use crate::privacy::SafeTitle;
use crate::source::file_cursor::{FileIdentity, inspect_file};
use crate::source::rollout_contract::{
    RolloutBatch, RolloutContractError, RolloutCursor, RolloutEventSource,
    StoreHandleRolloutWriter, run_rollout_cycle,
};
use crate::source::rollout_tail::JsonlRolloutTailer;
use crate::source::rollout_tail::load_cursor;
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
                let present = plan
                    .candidates
                    .iter()
                    .filter_map(|candidate| source_session_id_from_path(&candidate.path))
                    .collect::<Vec<_>>();
                let mut discovered = 0_u64;
                store
                    .update_scan_progress(
                        generation,
                        crate::domain::session::ScanState::Scanning {
                            generation,
                            progress: ScanProgress {
                                examined,
                                discovered,
                            },
                        },
                    )
                    .await
                    .map_err(|_| SourceAdapterError::Io)?;
                for candidate in plan.candidates {
                    let mut writer = StoreHandleRolloutWriter::new(store.clone(), generation);
                    if candidate.archived && candidate.compressed {
                        let source_session_id = source_session_id_from_path(&candidate.path);
                        let identity =
                            inspect_file(&candidate.path).map_err(|_| SourceAdapterError::Io)?;
                        let stored = load_cursor(&database_path, source_session_id)
                            .await
                            .map_err(|_| SourceAdapterError::Io)?;
                        if stored.as_ref().is_some_and(|cursor| {
                            cursor.archived
                                && cursor.complete
                                && cursor.physical_identity == identity.key
                                && cursor.file_size == identity.size
                                && cursor.file_mtime_ms == identity.modified_at_ms
                        }) {
                            continue;
                        }
                        let resume_ordinal = stored
                            .as_ref()
                            .filter(|cursor| {
                                cursor.archived
                                    && cursor.physical_identity == identity.key
                                    && cursor.file_size == identity.size
                                    && cursor.file_mtime_ms == identity.modified_at_ms
                            })
                            .map_or(0, |cursor| cursor.logical_line_ordinal);
                        let mut replayer = ZstdRolloutReplayer::new(
                            candidate.path,
                            plan.titles.clone(),
                            resume_ordinal,
                        )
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
                    store
                        .update_scan_progress(
                            generation,
                            crate::domain::session::ScanState::Scanning {
                                generation,
                                progress: ScanProgress {
                                    examined,
                                    discovered,
                                },
                            },
                        )
                        .await
                        .map_err(|_| SourceAdapterError::Io)?;
                }
                store
                    .reconcile_rollout_sources(generation, present, Utc::now().timestamp_millis())
                    .await
                    .map_err(|_| SourceAdapterError::Io)?;
                store
                    .refresh_rollout_titles(generation, plan.titles)
                    .await
                    .map_err(|_| SourceAdapterError::Io)?;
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
    if let Some((source_session_id, cursor)) = source.completion_cursor() {
        let health = Some(SourceHealthUpdate::for_reconcile(
            source_session_id,
            if cursor.archived {
                HealthStatus::Completed
            } else {
                HealthStatus::Idle
            },
            Utc::now().timestamp_millis(),
        ));
        writer
            .commit_cursor(source_session_id, cursor, health)
            .await
            .map_err(|_| SourceAdapterError::Io)?;
    }
    Ok(discovered)
}

type ArchiveReader = BufReader<zstd::stream::read::Decoder<'static, BufReader<File>>>;

pub(crate) struct ZstdRolloutReplayer {
    path: PathBuf,
    archived: bool,
    titles: HashMap<SourceSessionId, SafeTitle>,
    source_session_id: Option<SourceSessionId>,
    identity: FileIdentity,
    reader: Option<ArchiveReader>,
    logical_line_ordinal: u64,
    skip_until: u64,
    last_cursor: Option<RolloutCursor>,
    complete: bool,
}

impl ZstdRolloutReplayer {
    pub(crate) fn new(
        path: impl Into<PathBuf>,
        titles: HashMap<SourceSessionId, SafeTitle>,
        resume_ordinal: u64,
    ) -> io::Result<Self> {
        let path = path.into();
        let identity = inspect_file(&path)?;
        Ok(Self {
            source_session_id: source_session_id_from_path(&path),
            path,
            archived: true,
            titles,
            identity,
            reader: None,
            logical_line_ordinal: 0,
            skip_until: resume_ordinal,
            last_cursor: None,
            complete: false,
        })
    }
}

#[async_trait]
impl RolloutEventSource for ZstdRolloutReplayer {
    async fn next_batch(&mut self) -> Result<Option<RolloutBatch>, RolloutContractError> {
        let path = self.path.clone();
        let archived = self.archived;
        let titles = self.titles.clone();
        let source_session_id = self.source_session_id;
        let identity = self.identity.clone();
        let reader = self.reader.take();
        let logical_line_ordinal = self.logical_line_ordinal;
        let skip_until = self.skip_until;
        let result = tokio::task::spawn_blocking(move || {
            read_archive_batch(ArchiveReadRequest {
                path: &path,
                archived,
                titles: &titles,
                source_session_id,
                identity,
                reader,
                logical_line_ordinal,
                skip_until,
            })
        })
        .await
        .map_err(|_| RolloutContractError::Source)?
        .map_err(|_| RolloutContractError::Source)?;
        self.reader = result.reader;
        self.logical_line_ordinal = result.logical_line_ordinal;
        self.complete = result.complete;
        if let Some(batch) = &result.batch {
            self.last_cursor = Some(batch.cursor.clone());
        } else {
            self.last_cursor = Some(
                RolloutCursor::with_file_state(
                    0,
                    result.logical_line_ordinal,
                    self.identity.key.clone(),
                    self.identity.key.clone(),
                    self.identity.size,
                    self.identity.modified_at_ms,
                    true,
                )
                .completed(),
            );
        }
        Ok(result.batch)
    }

    fn completion_cursor(&self) -> Option<(SourceSessionId, RolloutCursor)> {
        if !self.complete {
            return None;
        }
        self.source_session_id.zip(self.last_cursor.clone())
    }
}

struct ArchiveBatchRead {
    batch: Option<RolloutBatch>,
    reader: Option<ArchiveReader>,
    logical_line_ordinal: u64,
    complete: bool,
}

fn source_session_id_from_path(path: &Path) -> Option<SourceSessionId> {
    let file_name = path.file_name()?.to_str()?;
    let stem = file_name
        .strip_prefix("rollout-")?
        .strip_suffix(".jsonl.zst")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    SourceSessionId::parse(id)
}

struct ArchiveReadRequest<'a> {
    path: &'a Path,
    archived: bool,
    titles: &'a HashMap<SourceSessionId, SafeTitle>,
    source_session_id: Option<SourceSessionId>,
    identity: FileIdentity,
    reader: Option<ArchiveReader>,
    logical_line_ordinal: u64,
    skip_until: u64,
}

fn read_archive_batch(request: ArchiveReadRequest<'_>) -> io::Result<ArchiveBatchRead> {
    let ArchiveReadRequest {
        path,
        archived,
        titles,
        source_session_id,
        identity,
        reader,
        mut logical_line_ordinal,
        skip_until,
    } = request;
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
                    complete: true,
                });
            }
            BoundedLine::Oversized => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
            }
            BoundedLine::Line => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
                if logical_line_ordinal <= skip_until {
                    continue;
                }
                if let Some(event) = parse_rollout_line(
                    &line,
                    source_session_id,
                    titles,
                    archived,
                    logical_line_ordinal,
                ) {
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
                        complete: false,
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
struct RawEnvelopeHeader {
    #[serde(rename = "type")]
    kind: RawEventKind,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RawEventKind {
    SessionMeta,
    EventMsg,
    ResponseItem,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct RawLifecycleEnvelope {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: RawEventKind,
    payload: Option<RawLifecyclePayload>,
}

#[derive(Deserialize)]
struct RawLifecyclePayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    call_id: Option<String>,
    turn_id: Option<String>,
    status: Option<String>,
    name: Option<String>,
    role: Option<String>,
    duration_ms: Option<u64>,
    time_to_first_token_ms: Option<u64>,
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
    let mut logical_line_ordinal = 0_u64;
    loop {
        match read_bounded_line(&mut reader, &mut line).map_err(|error| map_io_error(&error))? {
            BoundedLine::Eof => return Ok(None),
            BoundedLine::Oversized => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
            }
            BoundedLine::Line => {
                logical_line_ordinal = logical_line_ordinal.saturating_add(1);
                if let Some(event) =
                    parse_session_meta_line(&line, titles, archived, logical_line_ordinal)
                {
                    return Ok(Some(event));
                }
            }
        }
    }
}

pub(crate) fn parse_session_meta_line(
    line: &[u8],
    titles: &HashMap<SourceSessionId, SafeTitle>,
    archived: bool,
    logical_line_ordinal: u64,
) -> Option<NormalizedEvent> {
    let envelope_kind = serde_json::from_slice::<RawEnvelopeHeader>(line).ok()?;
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
        duration_ms: None,
        time_to_first_token_ms: None,
    }))
}

pub(crate) fn parse_rollout_line(
    line: &[u8],
    source_session_id: Option<SourceSessionId>,
    titles: &HashMap<SourceSessionId, SafeTitle>,
    archived: bool,
    logical_line_ordinal: u64,
) -> Option<NormalizedEvent> {
    if let Some(event) = parse_session_meta_line(line, titles, archived, logical_line_ordinal) {
        return Some(event);
    }
    let source_session_id = source_session_id?;
    let envelope = serde_json::from_slice::<RawLifecycleEnvelope>(line).ok()?;
    let occurred_at_ms = envelope.timestamp.as_deref().and_then(parse_timestamp)?;
    let payload = envelope.payload?;
    let payload_kind = payload.kind.as_deref()?;
    let source_revision = format!("l1:{}", logical_line_ordinal.max(1));
    match (envelope.kind, payload_kind) {
        (RawEventKind::EventMsg, "task_started") => {
            let turn_id = safe_label(payload.turn_id.as_deref())?;
            Some(lifecycle_event(
                EventKind::TurnStarted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(turn_id.clone()),
                    turn_id: Some(turn_id),
                    item_id: None,
                    item_kind: None,
                    status: Some("started"),
                    tool_kind: None,
                    duration_ms: None,
                    time_to_first_token_ms: None,
                },
            ))
        }
        (RawEventKind::EventMsg, "task_complete") => {
            let turn_id = safe_label(payload.turn_id.as_deref())?;
            Some(lifecycle_event(
                EventKind::TurnCompleted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(turn_id.clone()),
                    turn_id: Some(turn_id),
                    item_id: None,
                    item_kind: None,
                    status: Some(payload.status.as_deref().unwrap_or("completed")),
                    tool_kind: None,
                    duration_ms: payload.duration_ms,
                    time_to_first_token_ms: payload.time_to_first_token_ms,
                },
            ))
        }
        (RawEventKind::ResponseItem, "reasoning") => {
            let item_id = payload
                .id
                .as_deref()
                .and_then(|value| safe_label(Some(value)))
                .unwrap_or_else(|| format!("line_{}", logical_line_ordinal.max(1)));
            Some(lifecycle_event(
                EventKind::ItemCompleted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(item_id.clone()),
                    turn_id: None,
                    item_id: Some(item_id),
                    item_kind: Some("reasoning"),
                    status: Some("completed"),
                    tool_kind: None,
                    duration_ms: None,
                    time_to_first_token_ms: None,
                },
            ))
        }
        (RawEventKind::ResponseItem, "message") if payload.role.as_deref() == Some("assistant") => {
            let item_id = format!("line_{}", logical_line_ordinal.max(1));
            Some(lifecycle_event(
                EventKind::ItemCompleted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(item_id.clone()),
                    turn_id: None,
                    item_id: Some(item_id),
                    item_kind: Some("assistant_message"),
                    status: Some("completed"),
                    tool_kind: None,
                    duration_ms: None,
                    time_to_first_token_ms: None,
                },
            ))
        }
        (RawEventKind::ResponseItem, "function_call" | "custom_tool_call") => {
            let item_id = safe_label(payload.call_id.as_deref().or(payload.id.as_deref()))?;
            Some(lifecycle_event(
                EventKind::ItemStarted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(item_id.clone()),
                    turn_id: None,
                    item_id: Some(item_id),
                    item_kind: Some("tool_call"),
                    status: Some("started"),
                    tool_kind: payload.name.as_deref(),
                    duration_ms: None,
                    time_to_first_token_ms: None,
                },
            ))
        }
        (RawEventKind::ResponseItem, "function_call_output" | "custom_tool_call_output") => {
            let item_id = safe_label(payload.call_id.as_deref())?;
            Some(lifecycle_event(
                EventKind::ItemCompleted,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                titles,
                LifecycleMetadata {
                    lifecycle_id: Some(item_id.clone()),
                    turn_id: None,
                    item_id: Some(item_id),
                    item_kind: Some("tool_call"),
                    status: Some(payload.status.as_deref().unwrap_or("completed")),
                    tool_kind: None,
                    duration_ms: None,
                    time_to_first_token_ms: None,
                },
            ))
        }
        _ => None,
    }
}

struct LifecycleMetadata<'a> {
    lifecycle_id: Option<String>,
    turn_id: Option<String>,
    item_id: Option<String>,
    item_kind: Option<&'a str>,
    status: Option<&'a str>,
    tool_kind: Option<&'a str>,
    duration_ms: Option<u64>,
    time_to_first_token_ms: Option<u64>,
}

fn lifecycle_event(
    event_kind: EventKind,
    source_session_id: SourceSessionId,
    source_revision: String,
    occurred_at_ms: i64,
    archived: bool,
    titles: &HashMap<SourceSessionId, SafeTitle>,
    metadata: LifecycleMetadata<'_>,
) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind,
        source_session_id,
        source_revision,
        occurred_at_ms,
        observed_at_ms: Utc::now().timestamp_millis(),
        archived,
        safe_title: titles.get(&source_session_id).cloned(),
        lifecycle_id: metadata.lifecycle_id,
        turn_id: metadata.turn_id,
        item_id: metadata.item_id,
        item_kind: metadata.item_kind.map(str::to_owned),
        status: metadata.status.and_then(|value| safe_label(Some(value))),
        tool_kind: metadata.tool_kind.and_then(|value| safe_label(Some(value))),
        duration_ms: metadata.duration_ms,
        time_to_first_token_ms: metadata.time_to_first_token_ms,
    })
}

fn safe_label(value: Option<&str>) -> Option<String> {
    value
        .filter(|value| is_valid_safe_label(value))
        .map(str::to_owned)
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
