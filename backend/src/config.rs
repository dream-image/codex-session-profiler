use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};

const APP_DATA_DIRECTORY: &str = "Codex Session Profiler";

#[derive(Clone)]
pub struct AppConfig {
    pub codex_home: PathBuf,
    pub data_dir: PathBuf,
    pub static_root: PathBuf,
    pub port: u16,
    pub open_browser: bool,
    pub otlp_enabled: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let port = env::var("CODEX_PROFILER_PORT")
            .ok()
            .map(|value| value.parse::<u16>())
            .transpose()
            .context("CODEX_PROFILER_PORT must be a valid port")?
            .unwrap_or(4767);

        Ok(Self {
            codex_home: resolve_codex_home()?,
            data_dir: resolve_data_dir()?,
            static_root: resolve_static_root()?,
            port,
            open_browser: env::var_os("CODEX_PROFILER_NO_BROWSER").is_none(),
            otlp_enabled: env::var("CODEX_PROFILER_OTLP_ENABLED")
                .ok()
                .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
        })
    }
}

pub fn resolve_codex_home() -> Result<PathBuf> {
    resolve_codex_home_from(
        env::var_os("CODEX_HOME").map(PathBuf::from),
        dirs::home_dir(),
    )
}

#[doc(hidden)]
pub fn resolve_codex_home_from(
    override_path: Option<PathBuf>,
    home_dir: Option<PathBuf>,
) -> Result<PathBuf> {
    let candidate = override_path
        .or_else(|| home_dir.map(|home| home.join(".codex")))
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
    resolve_static_root_from(
        env::var_os("CODEX_PROFILER_STATIC_ROOT").map(PathBuf::from),
        env::current_exe().context("unable to resolve executable path")?,
    )
}

#[doc(hidden)]
pub fn resolve_static_root_from(
    override_path: Option<PathBuf>,
    executable_path: PathBuf,
) -> Result<PathBuf> {
    let candidate = override_path.unwrap_or_else(|| {
        executable_path
            .parent()
            .unwrap_or(Path::new("/"))
            .join("frontend")
    });
    absolute_path(candidate)
}

pub fn ensure_private_data_permissions(data_dir: &Path) -> Result<()> {
    fs::create_dir_all(data_dir).context("unable to create application data directory")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(data_dir, fs::Permissions::from_mode(0o700))
            .context("unable to secure application data directory")?;
    }
    Ok(())
}

fn resolve_existing_or_absolute(path: PathBuf) -> Result<PathBuf> {
    if path.is_dir() {
        path.canonicalize()
            .context("unable to canonicalize CODEX_HOME")
    } else {
        absolute_path(path)
    }
}

fn absolute_path(path: PathBuf) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path
    } else {
        env::current_dir()
            .context("unable to resolve current directory")?
            .join(path)
    };
    Ok(normalize_absolute_path(&absolute))
}

fn normalize_absolute_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(value) => normalized.push(value),
        }
    }
    normalized
}

pub fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join("codex-session-profiler.sqlite3")
}
