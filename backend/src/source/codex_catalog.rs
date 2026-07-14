use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::domain::session::ScanProgress;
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

    pub fn codex_home(&self) -> &Path {
        &self.codex_home
    }
}

#[async_trait]
impl SourceAdapter for CodexCatalogAdapter {
    async fn scan(
        &mut self,
        _reason: ScanReason,
        _sink: &SafeEventSink,
    ) -> Result<ScanProgress, SourceAdapterError> {
        unimplemented!()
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
