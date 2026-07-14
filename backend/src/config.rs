use std::env;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const APP_DATA_DIRECTORY: &str = "Codex Session Profiler";

#[derive(Clone)]
pub struct AppConfig {
    pub codex_home: PathBuf,
    pub data_dir: PathBuf,
    pub static_root: PathBuf,
    pub port: u16,
    pub open_browser: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let port = env::var("CODEX_PROFILER_PORT")
            .ok()
            .map(|value| value.parse::<u16>())
            .transpose()
            .context("CODEX_PROFILER_PORT must be a valid port")?
            .unwrap_or(0);

        Ok(Self {
            codex_home: resolve_codex_home()?,
            data_dir: resolve_data_dir()?,
            static_root: resolve_static_root()?,
            port,
            open_browser: env::var_os("CODEX_PROFILER_NO_BROWSER").is_none(),
        })
    }
}

pub fn resolve_codex_home() -> Result<PathBuf> {
    let candidate = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
        .context("unable to resolve CODEX_HOME")?;
    resolve_existing_or_absolute(candidate)
}

pub fn resolve_data_dir() -> Result<PathBuf> {
    let candidate = env::var_os("CODEX_PROFILER_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|root| root.join(APP_DATA_DIRECTORY)))
        .context("unable to resolve application data directory")?;
    absolute_path(candidate)
}

pub fn resolve_static_root() -> Result<PathBuf> {
    let candidate = env::var_os("CODEX_PROFILER_STATIC_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("frontend/dist"));
    absolute_path(candidate)
}

fn resolve_existing_or_absolute(path: PathBuf) -> Result<PathBuf> {
    if path.exists() {
        path.canonicalize()
            .context("unable to canonicalize CODEX_HOME")
    } else {
        absolute_path(path)
    }
}

fn absolute_path(path: PathBuf) -> Result<PathBuf> {
    if path.is_absolute() {
        return Ok(path);
    }
    Ok(env::current_dir()
        .context("unable to resolve current directory")?
        .join(path))
}

pub fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join("codex-session-profiler.sqlite3")
}
