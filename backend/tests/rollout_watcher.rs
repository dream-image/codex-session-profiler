use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use backend::domain::session::{ScanReason, ScanState};
use backend::source::SourceAdapter;
use backend::source::codex_catalog::CodexCatalogAdapter;
use backend::source::watcher::start;
use backend::store::StoreHandle;
use backend::store::writer::spawn_single_writer;
use serde_json::json;
use sqlx::Connection;
use tempfile::TempDir;
use tokio::sync::mpsc;

const SOURCE_ID: &str = "11111111-2222-4333-8444-555555555555";

#[tokio::test]
async fn rollout_watcher_callback_wake_only() {
    let root = TempDir::new().unwrap();
    let sessions = root.path().join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    let (_watcher, mut wakes) = start(&sessions).unwrap().unwrap();

    fs::write(sessions.join("append.jsonl"), b"safe metadata\n").unwrap();
    tokio::time::timeout(Duration::from_secs(3), wakes.recv())
        .await
        .unwrap()
        .unwrap();
    fs::write(sessions.join("duplicate.jsonl"), b"safe metadata\n").unwrap();
    fs::write(sessions.join("duplicate-2.jsonl"), b"safe metadata\n").unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(wakes.try_recv().is_ok());
    assert!(wakes.try_recv().is_err());
}

#[tokio::test]
async fn rollout_watcher_reconcile_lifecycle() {
    let root = TempDir::new().unwrap();
    let sessions = root.path().join("sessions");
    let day = sessions.join("2026/07/14");
    fs::create_dir_all(&day).unwrap();
    let database_path = root.path().join("catalog.sqlite3");
    let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
    let original = day.join(format!("rollout-2026-07-14T00-00-00-{SOURCE_ID}.jsonl"));
    fs::write(&original, rollout_line("2026-07-14T00:00:00.000Z")).unwrap();
    let mut adapter = CodexCatalogAdapter::new(root.path()).with_database_path(&database_path);
    let mut watcher = start(&sessions).unwrap().unwrap();

    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 1);

    append_line(&original, "2026-07-14T00:00:01.000Z");
    wait_wake(&mut watcher.1).await;
    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 2);

    let truncated = rollout_line("2026-07-14T00:00:00.000Z");
    fs::write(&original, truncated).unwrap();
    wait_wake(&mut watcher.1).await;
    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 2);

    let renamed = day.join(format!("rollout-2026-07-14T00-00-02-{SOURCE_ID}.jsonl"));
    fs::rename(&original, &renamed).unwrap();
    wait_wake(&mut watcher.1).await;
    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 2);

    fs::remove_file(&renamed).unwrap();
    wait_wake(&mut watcher.1).await;
    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 2);

    drop(watcher.0);
    let restarted = start(&sessions).unwrap().unwrap();
    fs::write(&original, rollout_line("2026-07-14T00:00:00.000Z")).unwrap();
    let (watcher_handle, mut wakes) = restarted;
    wait_wake(&mut wakes).await;
    reconcile(&mut adapter, &store).await;
    assert_eq!(fact_count(&database_path).await, 2);
    drop(watcher_handle);
}

async fn reconcile(adapter: &mut CodexCatalogAdapter, store: &StoreHandle) {
    let generation = store.begin_scan(ScanReason::Rescan).await.unwrap();
    let progress = adapter
        .scan_rollout(ScanReason::Rescan, generation, store.clone())
        .await
        .unwrap()
        .unwrap();
    store
        .complete_scan(
            generation,
            ScanState::Complete {
                generation,
                progress,
            },
        )
        .await
        .unwrap();
}

async fn fact_count(database_path: &Path) -> i64 {
    let mut connection = sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new()
            .filename(database_path)
            .create_if_missing(false),
    )
    .await
    .unwrap();
    sqlx::query_scalar("SELECT COUNT(*) FROM normalized_events")
        .fetch_one(&mut connection)
        .await
        .unwrap()
}

async fn wait_wake(receiver: &mut mpsc::Receiver<()>) {
    tokio::time::timeout(Duration::from_secs(3), receiver.recv())
        .await
        .unwrap()
        .unwrap();
}

fn append_line(path: &Path, timestamp: &str) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(&rollout_line(timestamp)).unwrap();
    file.flush().unwrap();
}

fn rollout_line(timestamp: &str) -> Vec<u8> {
    let mut line = serde_json::to_vec(&json!({
        "timestamp": timestamp,
        "type": "session_meta",
        "payload": {"id": SOURCE_ID, "timestamp": timestamp}
    }))
    .unwrap();
    line.push(b'\n');
    line
}
