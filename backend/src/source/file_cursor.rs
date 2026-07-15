use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    pub(crate) key: String,
    pub(crate) size: u64,
    pub(crate) modified_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredCursor {
    pub(crate) physical_identity: String,
    pub(crate) byte_offset: u64,
    pub(crate) logical_line_ordinal: u64,
    pub(crate) file_size: u64,
    pub(crate) file_mtime_ms: u64,
    pub(crate) archived: bool,
    pub(crate) complete: bool,
}

pub(crate) fn inspect_file(path: &Path) -> io::Result<FileIdentity> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "rollout source is not a regular file",
        ));
    }
    let modified_at_ms = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
        .map(|value| value.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or_default();
    Ok(FileIdentity {
        key: physical_key(&metadata),
        size: metadata.len(),
        modified_at_ms,
    })
}

pub(crate) fn resume_position(
    stored: Option<&StoredCursor>,
    current: &FileIdentity,
    archived: bool,
) -> (u64, u64) {
    let Some(stored) = stored else {
        return (0, 0);
    };
    if stored.physical_identity == current.key
        && stored.archived == archived
        && stored.byte_offset <= current.size
        && (!archived
            || (stored.file_size == current.size && stored.file_mtime_ms == current.modified_at_ms))
    {
        return (stored.byte_offset, stored.logical_line_ordinal);
    }
    (0, 0)
}

#[cfg(unix)]
fn physical_key(metadata: &fs::Metadata) -> String {
    format!("{}:{}", metadata.dev(), metadata.ino())
}

#[cfg(not(unix))]
fn physical_key(metadata: &fs::Metadata) -> String {
    format!("{}:{}", metadata.len(), metadata.modified().is_ok())
}
