#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use async_trait::async_trait;
use backend::domain::normalized_event::{
    EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
    SourceSessionId,
};
use backend::source::rollout_contract::{
    CommitReceipt, RolloutBatch, RolloutCommitSink, RolloutContractError, RolloutCursor,
    RolloutEventSource,
};
use serde_json::json;
use tempfile::{Builder, TempDir};

pub const EXPECTED_MISSING_PHASE1_ROUTE: &str = "EXPECTED_MISSING_PHASE1_ROUTE";

pub fn rollout_event(source_revision: u64) -> NormalizedEvent {
    NormalizedEvent::V1(NormalizedEventV1 {
        schema_version: NORMALIZED_EVENT_SCHEMA_V1,
        source_kind: SourceKind::CodexDesktop,
        event_kind: EventKind::SessionObserved,
        source_session_id: SourceSessionId::parse(SOURCE_SESSION_ID).unwrap(),
        source_revision: format!("o1:{source_revision}"),
        occurred_at_ms: 1_720_958_400_000 + source_revision as i64,
        observed_at_ms: 1_720_958_400_100 + source_revision as i64,
        archived: false,
        safe_title: None,
        lifecycle_id: None,
        turn_id: None,
        item_id: None,
        item_kind: None,
        status: None,
        tool_kind: None,
        duration_ms: None,
        time_to_first_token_ms: None,
    })
}

pub struct RolloutTestFixture {
    batches: VecDeque<RolloutBatch>,
}

impl RolloutTestFixture {
    pub fn complete_line(revision: u64) -> Self {
        let mut batches = VecDeque::new();
        batches.push_back(RolloutBatch::new(
            vec![rollout_event(revision)],
            RolloutCursor::new(128, revision),
        ));
        Self { batches }
    }

    pub fn restart_duplicate(revision: u64) -> Self {
        let event = rollout_event(revision);
        let batch = RolloutBatch::new(vec![event.clone()], RolloutCursor::new(128, revision));
        let duplicate = RolloutBatch::new(vec![event], RolloutCursor::new(128, revision));
        Self {
            batches: VecDeque::from([batch, duplicate]),
        }
    }

    pub fn into_tailer(self) -> FakeRolloutTailer {
        FakeRolloutTailer {
            batches: self.batches,
        }
    }
}

pub struct RolloutArchiveOverlapFixture {
    codex_home: TempDir,
    database_path: PathBuf,
}

pub struct RolloutRecoveryFixture {
    root: TempDir,
    database_path: PathBuf,
    active_path: PathBuf,
}

impl RolloutRecoveryFixture {
    pub fn new() -> io::Result<Self> {
        let root = Builder::new()
            .prefix("codex-profiler-recovery-")
            .tempdir()?;
        let session_dir = root.path().join("sessions/2026/07/14");
        fs::create_dir_all(&session_dir)?;
        let active_path = session_dir.join(format!(
            "rollout-2026-07-14T00-00-00-{SOURCE_SESSION_ID}.jsonl"
        ));
        Ok(Self {
            database_path: root.path().join("catalog.sqlite3"),
            active_path,
            root,
        })
    }

    pub fn database_path(&self) -> &Path {
        &self.database_path
    }

    pub fn active_path(&self) -> &Path {
        &self.active_path
    }

    pub fn write_active(&self, bytes: &[u8]) -> io::Result<()> {
        fs::write(&self.active_path, bytes)
    }

    pub fn append_active(&self, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new().append(true).open(&self.active_path)?;
        file.write_all(bytes)?;
        file.flush()
    }

    pub fn replace_active(&self, bytes: &[u8]) -> io::Result<()> {
        fs::remove_file(&self.active_path)?;
        self.write_active(bytes)
    }

    pub fn rename_active(&self) -> io::Result<PathBuf> {
        let renamed_dir = self.root.path().join("renamed");
        fs::create_dir_all(&renamed_dir)?;
        let renamed_path = renamed_dir.join(self.active_path.file_name().unwrap());
        fs::rename(&self.active_path, &renamed_path)?;
        Ok(renamed_path)
    }
}

pub fn session_meta_line(source_session_id: &str, timestamp: &str) -> Vec<u8> {
    format!(
        "{{\"timestamp\":\"{timestamp}\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{source_session_id}\",\"timestamp\":\"{timestamp}\"}}}}\n"
    )
    .into_bytes()
}

pub const WARNING_LABELS: [(&str, &str); 6] = [
    ("unknown_event", "未知事件"),
    ("parse_failure", "格式解析失败"),
    ("cursor_rebuild", "游标重建"),
    ("clock_anomaly", "时钟异常"),
    ("source_unreadable", "来源不可读"),
    ("source_missing", "来源消失"),
];

impl RolloutArchiveOverlapFixture {
    pub fn new() -> io::Result<Self> {
        let codex_home = Builder::new().prefix("codex-profiler-archive-").tempdir()?;
        let database_path = codex_home.path().join("catalog.sqlite3");
        let active_dir = codex_home.path().join("sessions/2026/07/14");
        let archive_dir = codex_home.path().join("archived_sessions");
        fs::create_dir_all(&active_dir)?;
        fs::create_dir_all(&archive_dir)?;
        let line = format!(
            "{{\"timestamp\":\"2026-07-14T00:00:00.000Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SOURCE_SESSION_ID}\",\"timestamp\":\"2026-07-14T00:00:00.000Z\"}}}}\n"
        );
        let active_path = active_dir.join(format!(
            "rollout-2026-07-14T00-00-00-{SOURCE_SESSION_ID}.jsonl"
        ));
        fs::write(active_path, line.as_bytes())?;
        let archive_path = archive_dir.join(format!(
            "rollout-2026-07-14T00-00-00-{SOURCE_SESSION_ID}.jsonl.zst"
        ));
        let archive = File::create(archive_path)?;
        let mut encoder = zstd::stream::write::Encoder::new(archive, 0)?;
        encoder.write_all(line.as_bytes())?;
        encoder.finish()?;
        Ok(Self {
            codex_home,
            database_path,
        })
    }

    pub fn codex_home(&self) -> &Path {
        self.codex_home.path()
    }

    pub fn database_path(&self) -> &Path {
        &self.database_path
    }
}

pub struct FakeRolloutTailer {
    batches: VecDeque<RolloutBatch>,
}

#[async_trait]
impl RolloutEventSource for FakeRolloutTailer {
    async fn next_batch(&mut self) -> Result<Option<RolloutBatch>, RolloutContractError> {
        Ok(self.batches.pop_front())
    }
}

#[derive(Default)]
pub struct FakeRolloutCommitSink {
    committed: BTreeSet<(String, String)>,
    receipts: Vec<CommitReceipt>,
}

impl FakeRolloutCommitSink {
    pub fn receipts(&self) -> &[CommitReceipt] {
        &self.receipts
    }
}

#[async_trait]
impl RolloutCommitSink for FakeRolloutCommitSink {
    async fn commit_batch(
        &mut self,
        batch: RolloutBatch,
    ) -> Result<CommitReceipt, RolloutContractError> {
        let mut fact_count = 0;
        for event in batch.events {
            let NormalizedEvent::V1(event) = event;
            if self
                .committed
                .insert((event.source_session_id.short_id(), event.source_revision))
            {
                fact_count += 1;
            }
        }
        let receipt = CommitReceipt {
            committed: fact_count > 0,
            fact_count,
            committed_revision: (fact_count > 0).then_some(1),
        };
        self.receipts.push(receipt);
        Ok(receipt)
    }
}

const SOURCE_SESSION_ID: &str = "11111111-2222-4333-8444-555555555555";
const EXPLICIT_TITLE: &str = "Synthetic explicit profiler title";
const PROMPT_CANARY: &str = "PROMPT_CANARY_DO_NOT_PERSIST_7f3c";

pub struct SyntheticCodexHome {
    codex_home: TempDir,
    data_dir: TempDir,
    source_snapshot: SourceTreeSnapshot,
}

impl SyntheticCodexHome {
    pub fn with_explicit_title_and_prompt_canary() -> io::Result<Self> {
        let codex_home = Builder::new().prefix("codex-profiler-source-").tempdir()?;
        let data_dir = Builder::new().prefix("codex-profiler-data-").tempdir()?;
        let session_dir = codex_home.path().join("sessions/2026/07/14");
        fs::create_dir_all(&session_dir)?;

        let mut session_index = File::create(codex_home.path().join("session_index.jsonl"))?;
        serde_json::to_writer(
            &mut session_index,
            &json!({
                "id": SOURCE_SESSION_ID,
                "thread_name": EXPLICIT_TITLE,
                "updated_at": "2026-07-14T12:00:01.000Z"
            }),
        )?;
        session_index.write_all(b"\n")?;
        session_index.sync_all()?;

        let rollout_path = session_dir.join(format!(
            "rollout-2026-07-14T12-00-00-{SOURCE_SESSION_ID}.jsonl"
        ));
        let mut rollout = File::create(rollout_path)?;
        serde_json::to_writer(
            &mut rollout,
            &json!({
                "timestamp": "2026-07-14T12:00:00.000Z",
                "type": "session_meta",
                "payload": {
                    "id": SOURCE_SESSION_ID,
                    "timestamp": "2026-07-14T12:00:00.000Z",
                    "originator": "codex_cli_rs",
                    "cli_version": "0.144.2"
                }
            }),
        )?;
        rollout.write_all(b"\n")?;
        serde_json::to_writer(
            &mut rollout,
            &json!({
                "timestamp": "2026-07-14T12:00:01.000Z",
                "type": "event_msg",
                "payload": {
                    "type": "user_message",
                    "message": PROMPT_CANARY
                }
            }),
        )?;
        rollout.write_all(b"\n")?;
        rollout.sync_all()?;

        let source_snapshot = SourceTreeSnapshot::capture(codex_home.path())?;

        Ok(Self {
            codex_home,
            data_dir,
            source_snapshot,
        })
    }

    pub fn codex_home(&self) -> &Path {
        self.codex_home.path()
    }

    pub fn data_dir(&self) -> &Path {
        self.data_dir.path()
    }

    pub fn source_session_id(&self) -> &'static str {
        SOURCE_SESSION_ID
    }

    pub fn explicit_title(&self) -> &'static str {
        EXPLICIT_TITLE
    }

    pub fn prompt_canary(&self) -> &'static str {
        PROMPT_CANARY
    }

    pub fn source_snapshot(&self) -> &SourceTreeSnapshot {
        &self.source_snapshot
    }
}

#[derive(Clone)]
pub struct SourceTreeSnapshot {
    files: Vec<SourceFileSnapshot>,
}

#[derive(Clone)]
struct SourceFileSnapshot {
    relative_path: PathBuf,
    modified: SystemTime,
    bytes: Vec<u8>,
}

impl SourceTreeSnapshot {
    fn capture(root: &Path) -> io::Result<Self> {
        let mut files = Vec::new();
        capture_directory(root, root, &mut files)?;
        files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        Ok(Self { files })
    }
}

fn capture_directory(
    root: &Path,
    directory: &Path,
    files: &mut Vec<SourceFileSnapshot>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "synthetic source tree contains a symlink",
            ));
        }
        if metadata.is_dir() {
            capture_directory(root, &path, files)?;
        } else if metadata.is_file() {
            files.push(SourceFileSnapshot {
                relative_path: path
                    .strip_prefix(root)
                    .map_err(io::Error::other)?
                    .to_path_buf(),
                modified: metadata.modified()?,
                bytes: fs::read(path)?,
            });
        }
    }

    Ok(())
}

pub fn assert_source_tree_unchanged(fixture: &SyntheticCodexHome, before: &SourceTreeSnapshot) {
    let after = SourceTreeSnapshot::capture(fixture.codex_home())
        .expect("synthetic source tree must remain readable");
    assert!(
        before.files.len() == after.files.len(),
        "synthetic source file set changed"
    );

    for (expected, actual) in before.files.iter().zip(&after.files) {
        assert!(
            expected.relative_path == actual.relative_path,
            "synthetic source path changed"
        );
        assert!(
            expected.modified == actual.modified,
            "synthetic source modification time changed"
        );
        assert!(
            expected.bytes == actual.bytes,
            "synthetic source bytes changed"
        );
    }
}

#[derive(Debug)]
pub enum TestAppError {
    ExpectedMissingPhase1Route,
    Io(io::Error),
    InvalidResponse(&'static str),
    ProcessExited(ExitStatus),
    Timeout,
}

impl fmt::Display for TestAppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpectedMissingPhase1Route => formatter.write_str("phase 1 route is missing"),
            Self::Io(error) => write!(formatter, "test app I/O failed: {error}"),
            Self::InvalidResponse(reason) => {
                write!(formatter, "invalid test app response: {reason}")
            }
            Self::ProcessExited(status) => write!(formatter, "test app exited with {status}"),
            Self::Timeout => formatter.write_str("test app readiness deadline elapsed"),
        }
    }
}

impl std::error::Error for TestAppError {}

impl From<io::Error> for TestAppError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct TestApp {
    child: Child,
    port: u16,
    output_dir: TempDir,
    stdout_path: PathBuf,
    stderr_path: PathBuf,
}

pub fn spawn_test_app(fixture: &SyntheticCodexHome) -> Result<TestApp, TestAppError> {
    let reservation = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
    let port = reservation.local_addr()?.port();
    drop(reservation);

    let output_dir = Builder::new().prefix("codex-profiler-output-").tempdir()?;
    let stdout_path = output_dir.path().join("stdout");
    let stderr_path = output_dir.path().join("stderr");
    let stdout = File::create(&stdout_path)?;
    let stderr = File::create(&stderr_path)?;

    let child = Command::new(env!("CARGO_BIN_EXE_backend"))
        .env("CODEX_HOME", fixture.codex_home())
        .env("CODEX_PROFILER_DATA_DIR", fixture.data_dir())
        .env("CODEX_PROFILER_PORT", port.to_string())
        .env("CODEX_PROFILER_NO_BROWSER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()?;

    Ok(TestApp {
        child,
        port,
        output_dir,
        stdout_path,
        stderr_path,
    })
}

impl TestApp {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.authority())
    }

    pub fn authority(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn wait_for_catalog(&mut self, deadline: Duration) -> Result<HttpResponse, TestAppError> {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait()? {
                return if status.success() {
                    Err(TestAppError::ExpectedMissingPhase1Route)
                } else {
                    Err(TestAppError::ProcessExited(status))
                };
            }

            match self.request("GET", "/api/v1/catalog", &[], b"") {
                Ok(response) if response.status == 404 => {
                    return Err(TestAppError::ExpectedMissingPhase1Route);
                }
                Ok(response) if response.status == 200 => return Ok(response),
                Ok(_) => return Err(TestAppError::InvalidResponse("unexpected catalog status")),
                Err(TestAppError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::ConnectionRefused
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => return Err(error),
            }

            if started.elapsed() >= deadline {
                return Err(TestAppError::Timeout);
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<HttpResponse, TestAppError> {
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port);
        let mut stream = TcpStream::connect_timeout(&address.into(), Duration::from_millis(250))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;

        write!(stream, "{method} {path} HTTP/1.1\r\n")?;
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("host"))
        {
            write!(stream, "Host: {}\r\n", self.authority())?;
        }
        for (name, value) in headers {
            write!(stream, "{name}: {value}\r\n")?;
        }
        write!(
            stream,
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(body)?;
        stream.flush()?;

        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes)?;
        HttpResponse::parse(bytes)
    }

    pub fn assert_output_redacted(&self, fixture: &SyntheticCodexHome) {
        let mut output = fs::read(&self.stdout_path).expect("test app stdout must remain readable");
        output.extend(fs::read(&self.stderr_path).expect("test app stderr must remain readable"));
        for forbidden in [
            fixture.source_session_id(),
            fixture.explicit_title(),
            fixture.prompt_canary(),
        ] {
            assert!(
                !contains_bytes(&output, forbidden.as_bytes()),
                "test app diagnostics exposed fixture data"
            );
        }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = self.output_dir.path();
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    fn parse(bytes: Vec<u8>) -> Result<Self, TestAppError> {
        let boundary = find_bytes(&bytes, b"\r\n\r\n")
            .ok_or(TestAppError::InvalidResponse("missing header boundary"))?;
        let head = std::str::from_utf8(&bytes[..boundary])
            .map_err(|_| TestAppError::InvalidResponse("non-UTF-8 response head"))?;
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u16>().ok())
            .ok_or(TestAppError::InvalidResponse("missing status code"))?;
        let mut headers = BTreeMap::new();
        for line in lines {
            let (name, value) = line
                .split_once(':')
                .ok_or(TestAppError::InvalidResponse("malformed response header"))?;
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }

        let encoded_body = &bytes[boundary + 4..];
        let body = if headers
            .get("transfer-encoding")
            .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
        {
            decode_chunked(encoded_body)?
        } else {
            encoded_body.to_vec()
        };

        Ok(Self {
            status,
            headers,
            body,
        })
    }
}

fn decode_chunked(mut encoded: &[u8]) -> Result<Vec<u8>, TestAppError> {
    let mut decoded = Vec::new();
    loop {
        let line_end = find_bytes(encoded, b"\r\n")
            .ok_or(TestAppError::InvalidResponse("malformed chunk size"))?;
        let size_text = std::str::from_utf8(&encoded[..line_end])
            .map_err(|_| TestAppError::InvalidResponse("non-UTF-8 chunk size"))?;
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or_default(), 16)
            .map_err(|_| TestAppError::InvalidResponse("invalid chunk size"))?;
        encoded = &encoded[line_end + 2..];
        if size == 0 {
            return Ok(decoded);
        }
        if encoded.len() < size + 2 || &encoded[size..size + 2] != b"\r\n" {
            return Err(TestAppError::InvalidResponse("truncated chunk"));
        }
        decoded.extend_from_slice(&encoded[..size]);
        encoded = &encoded[size + 2..];
    }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub struct CatalogSourceFixture {
    root: TempDir,
}

impl CatalogSourceFixture {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            root: Builder::new().prefix("codex-profiler-catalog-").tempdir()?,
        })
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    pub fn append_title(&self, id: &str, title: &str) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.path().join("session_index.jsonl"))?;
        serde_json::to_writer(
            &mut file,
            &json!({
                "id": id,
                "thread_name": title,
                "updated_at": "2026-07-14T12:00:01.000Z"
            }),
        )?;
        file.write_all(b"\n")
    }

    pub fn write_active(
        &self,
        id: &str,
        timestamp: &str,
        prompt: Option<&str>,
    ) -> io::Result<PathBuf> {
        let directory = self.root.path().join("sessions/2026/07/14");
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!("rollout-{timestamp}-{id}.jsonl"));
        write_rollout(&path, id, timestamp, prompt, false)?;
        Ok(path)
    }

    pub fn write_archived_zstd(&self, id: &str, timestamp: &str) -> io::Result<PathBuf> {
        let directory = self.root.path().join("archived_sessions");
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!("rollout-{timestamp}-{id}.jsonl.zst"));
        write_rollout(&path, id, timestamp, None, true)?;
        Ok(path)
    }

    pub fn write_invalid_active(&self, name: &str) -> io::Result<PathBuf> {
        let directory = self.root.path().join("sessions/2026/07/14");
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!("rollout-{name}.jsonl"));
        fs::write(&path, b"not-json\n")?;
        Ok(path)
    }

    pub fn write_oversized_active(&self, name: &str) -> io::Result<PathBuf> {
        let directory = self.root.path().join("sessions/2026/07/14");
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!("rollout-{name}.jsonl"));
        let mut file = File::create(&path)?;
        file.write_all(&vec![b'x'; 1024 * 1024 + 1])?;
        file.write_all(b"\n")?;
        Ok(path)
    }
}

fn write_rollout(
    path: &Path,
    id: &str,
    timestamp: &str,
    prompt: Option<&str>,
    compressed: bool,
) -> io::Result<()> {
    let mut bytes = Vec::new();
    serde_json::to_writer(
        &mut bytes,
        &json!({
            "timestamp": timestamp,
            "type": "session_meta",
            "payload": { "id": id, "timestamp": timestamp }
        }),
    )?;
    bytes.push(b'\n');
    if let Some(prompt) = prompt {
        serde_json::to_writer(
            &mut bytes,
            &json!({
                "timestamp": timestamp,
                "type": "event_msg",
                "payload": { "type": "user_message", "message": prompt }
            }),
        )?;
        bytes.push(b'\n');
    }

    if compressed {
        let file = File::create(path)?;
        let mut encoder = zstd::stream::write::Encoder::new(file, 1)?;
        encoder.write_all(&bytes)?;
        encoder.finish()?;
    } else {
        fs::write(path, bytes)?;
    }
    Ok(())
}
