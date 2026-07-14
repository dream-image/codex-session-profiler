use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tokio::task::spawn_blocking;

use crate::domain::normalized_event::SourceSessionId;
use crate::privacy::SafeTitle;
use crate::source::codex_catalog::parse_session_meta_line;
use crate::source::file_cursor::{FileIdentity, StoredCursor, inspect_file, resume_position};
use crate::source::rollout_contract::{
    RolloutBatch, RolloutContractError, RolloutCursor, RolloutEventSource,
};

const MAX_JSONL_LINE_BYTES: usize = 1024 * 1024;

pub struct JsonlRolloutTailer {
    path: PathBuf,
    archived: bool,
    titles: HashMap<SourceSessionId, SafeTitle>,
    database_path: PathBuf,
}

impl JsonlRolloutTailer {
    pub fn new(
        path: impl Into<PathBuf>,
        archived: bool,
        titles: HashMap<SourceSessionId, SafeTitle>,
        database_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            path: path.into(),
            archived,
            titles,
            database_path: database_path.into(),
        }
    }
}

#[async_trait]
impl RolloutEventSource for JsonlRolloutTailer {
    async fn next_batch(&mut self) -> Result<Option<RolloutBatch>, RolloutContractError> {
        let identity = inspect_file(&self.path).map_err(|_| RolloutContractError::Source)?;
        let stored = load_cursor(&self.database_path, source_session_id(&self.path)).await?;
        let (byte_offset, logical_line_ordinal) = resume_position(stored.as_ref(), &identity);
        let path = self.path.clone();
        let archived = self.archived;
        let titles = self.titles.clone();
        let result = spawn_blocking(move || {
            tail_one(
                &path,
                archived,
                &titles,
                identity,
                byte_offset,
                logical_line_ordinal,
            )
        })
        .await
        .map_err(|_| RolloutContractError::Source)?
        .map_err(|_| RolloutContractError::Source)?;
        Ok(result)
    }
}

async fn load_cursor(
    database_path: &Path,
    source_session_id: Option<SourceSessionId>,
) -> Result<Option<StoredCursor>, RolloutContractError> {
    let Some(source_session_id) = source_session_id else {
        return Ok(None);
    };
    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(database_path)
            .create_if_missing(false)
            .read_only(true),
    )
    .await
    .map_err(|_| RolloutContractError::Source)?;
    let row: Option<(String, i64, i64)> = sqlx::query_as(
        "SELECT physical_identity, byte_offset, logical_line_ordinal FROM rollout_cursors WHERE source_session_id = ?",
    )
    .bind(source_session_id)
    .fetch_optional(&mut connection)
    .await
    .map_err(|_| RolloutContractError::Source)?;
    row.map(|(physical_identity, byte_offset, logical_line_ordinal)| {
        Ok(StoredCursor {
            physical_identity,
            byte_offset: u64::try_from(byte_offset).map_err(|_| RolloutContractError::Source)?,
            logical_line_ordinal: u64::try_from(logical_line_ordinal)
                .map_err(|_| RolloutContractError::Source)?,
        })
    })
    .transpose()
}

fn tail_one(
    path: &Path,
    archived: bool,
    titles: &HashMap<SourceSessionId, SafeTitle>,
    identity: FileIdentity,
    byte_offset: u64,
    logical_line_ordinal: u64,
) -> io::Result<Option<RolloutBatch>> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    reader.seek(SeekFrom::Start(byte_offset))?;
    let mut offset = byte_offset;
    let mut ordinal = logical_line_ordinal;
    let mut line = Vec::new();

    loop {
        match read_complete_line(&mut reader, &mut line)? {
            ReadLine::Eof | ReadLine::Partial => return Ok(None),
            ReadLine::Oversized(consumed) => {
                offset = offset.saturating_add(consumed);
                ordinal = ordinal.saturating_add(1);
            }
            ReadLine::Complete(bytes, consumed) => {
                offset = offset.saturating_add(consumed);
                ordinal = ordinal.saturating_add(1);
                if let Some(event) = parse_session_meta_line(&bytes, titles, archived, ordinal) {
                    let cursor = RolloutCursor::with_file_state(
                        offset,
                        ordinal,
                        identity.key.clone(),
                        identity.key.clone(),
                        identity.size,
                        identity.modified_at_ms,
                        archived,
                    );
                    return Ok(Some(RolloutBatch::new(vec![event], cursor)));
                }
            }
        }
    }
}

enum ReadLine {
    Eof,
    Partial,
    Complete(Vec<u8>, u64),
    Oversized(u64),
}

fn read_complete_line<R: BufRead>(reader: &mut R, output: &mut Vec<u8>) -> io::Result<ReadLine> {
    output.clear();
    let mut consumed = 0_u64;
    let mut oversized = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if consumed == 0 {
                ReadLine::Eof
            } else {
                ReadLine::Partial
            });
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.map_or(available.len(), |index| index + 1);
        if !oversized {
            if output.len().saturating_add(take) > MAX_JSONL_LINE_BYTES {
                oversized = true;
            } else {
                output.extend_from_slice(&available[..take]);
            }
        }
        reader.consume(take);
        consumed = consumed.saturating_add(take as u64);
        if newline.is_some() {
            return Ok(if oversized {
                ReadLine::Oversized(consumed)
            } else {
                ReadLine::Complete(output.clone(), consumed)
            });
        }
    }
}

fn source_session_id(path: &Path) -> Option<SourceSessionId> {
    let file_name = path.file_name()?.to_str()?;
    let stem = file_name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    SourceSessionId::parse(id)
}
