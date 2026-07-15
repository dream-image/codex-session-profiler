use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use thiserror::Error;
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value, value};
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum OtlpConfigError {
    #[error("unable to access Codex config")]
    Io(#[from] std::io::Error),
    #[error("Codex config is not valid TOML")]
    InvalidToml(#[from] toml_edit::TomlError),
    #[error("Codex otel config is not a table")]
    InvalidOtelTable,
    #[error("Codex config path is unavailable")]
    MissingPath,
    #[error("Codex config worker stopped")]
    WorkerStopped,
}

pub async fn write_otlp_config(
    config_path: Option<&Path>,
    endpoint: &str,
) -> Result<(), OtlpConfigError> {
    let config_path = config_path
        .ok_or(OtlpConfigError::MissingPath)?
        .to_path_buf();
    let endpoint = endpoint.to_owned();
    tokio::task::spawn_blocking(move || write_otlp_config_sync(&config_path, &endpoint))
        .await
        .map_err(|_| OtlpConfigError::WorkerStopped)?
}

pub async fn matches_otlp_config(
    config_path: Option<&Path>,
    endpoint: &str,
) -> Result<bool, OtlpConfigError> {
    let config_path = config_path
        .ok_or(OtlpConfigError::MissingPath)?
        .to_path_buf();
    let endpoint = endpoint.to_owned();
    tokio::task::spawn_blocking(move || matches_otlp_config_sync(&config_path, &endpoint))
        .await
        .map_err(|_| OtlpConfigError::WorkerStopped)?
}

fn write_otlp_config_sync(config_path: &Path, endpoint: &str) -> Result<(), OtlpConfigError> {
    let target = resolve_target(config_path)?;
    let original = match fs::read_to_string(&target) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let mut document = if original.trim().is_empty() {
        DocumentMut::new()
    } else {
        original.parse::<DocumentMut>()?
    };
    if !document.contains_key("otel") {
        document["otel"] = Item::Table(Table::new());
    }
    let otel = document["otel"]
        .as_table_mut()
        .ok_or(OtlpConfigError::InvalidOtelTable)?;
    otel["log_user_prompt"] = value(false);

    let mut otlp_http = InlineTable::new();
    otlp_http.insert("endpoint", Value::from(endpoint));
    otlp_http.insert("protocol", Value::from("binary"));
    let mut exporter = InlineTable::new();
    exporter.insert("otlp-http", Value::InlineTable(otlp_http));
    otel["exporter"] = Item::Value(Value::InlineTable(exporter));

    let updated = document.to_string();
    if updated == original {
        return Ok(());
    }
    atomic_write(&target, updated.as_bytes())
}

fn matches_otlp_config_sync(
    config_path: &Path,
    expected_endpoint: &str,
) -> Result<bool, OtlpConfigError> {
    let target = resolve_target(config_path)?;
    let content = match fs::read_to_string(&target) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let document = content.parse::<DocumentMut>()?;
    let Some(otel) = document.get("otel").and_then(Item::as_table_like) else {
        return Ok(false);
    };
    if otel
        .get("log_user_prompt")
        .and_then(Item::as_bool)
        .unwrap_or(false)
    {
        return Ok(false);
    }
    let configured_endpoint = otel
        .get("exporter")
        .and_then(Item::as_table_like)
        .and_then(|exporter| exporter.get("otlp-http"))
        .and_then(Item::as_table_like)
        .and_then(|otlp_http| otlp_http.get("endpoint"))
        .and_then(Item::as_str);
    Ok(configured_endpoint == Some(expected_endpoint))
}

fn resolve_target(config_path: &Path) -> Result<PathBuf, OtlpConfigError> {
    match fs::symlink_metadata(config_path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(config_path).map_err(Into::into)
        }
        Ok(_) => Ok(config_path.to_path_buf()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(config_path.to_path_buf()),
        Err(error) => Err(error.into()),
    }
}

fn atomic_write(target: &Path, content: &[u8]) -> Result<(), OtlpConfigError> {
    let parent = target.parent().ok_or(OtlpConfigError::MissingPath)?;
    let parent_existed = parent.exists();
    fs::create_dir_all(parent)?;
    #[cfg(unix)]
    if !parent_existed {
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }

    let file_name = target
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or(OtlpConfigError::MissingPath)?;
    let temporary = parent.join(format!(".{file_name}.{}.tmp", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(
        fs::metadata(target)
            .map(|metadata| metadata.permissions().mode())
            .unwrap_or(0o600),
    );
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, target)?;
        Ok::<_, std::io::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}
