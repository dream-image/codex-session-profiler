mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};

use support::{
    EXPECTED_MISSING_PHASE1_ROUTE, HttpResponse, SyntheticCodexHome, TestApp, TestAppError,
    assert_source_tree_unchanged, spawn_test_app,
};

const CONTRACT_DEADLINE: Duration = Duration::from_secs(10);

#[test]
fn catalog_api_source_to_sqlite_snapshot_is_safe() {
    let fixture = SyntheticCodexHome::with_explicit_title_and_prompt_canary()
        .expect("synthetic fixture creation failed");
    assert!(
        fixture.prompt_canary().chars().count() < 120,
        "prompt provenance canary must remain shorter than the title limit"
    );
    let mut app = spawn_test_app(&fixture).expect("test app process creation failed");
    let catalog = wait_for_projected_catalog(&mut app, &fixture);

    assert_catalog_contract(&catalog, &fixture);
    assert_sqlite_catalog_contract(&fixture, catalog_revision(&catalog));
    app.assert_output_redacted(&fixture);
    assert_source_tree_unchanged(&fixture, fixture.source_snapshot());
}

#[test]
fn delete_keeps_codex_source_unchanged() {
    let fixture = SyntheticCodexHome::with_explicit_title_and_prompt_canary()
        .expect("synthetic fixture creation failed");
    let before = fixture.source_snapshot().clone();
    let mut app = spawn_test_app(&fixture).expect("test app process creation failed");
    let catalog = wait_for_projected_catalog(&mut app, &fixture);
    let record_id = catalog["sessions"][0]["recordId"]
        .as_str()
        .expect("catalog recordId must be a string")
        .to_owned();
    let token = catalog["mutationToken"]
        .as_str()
        .expect("catalog mutationToken must be a string")
        .to_owned();
    let previous_revision = catalog_revision(&catalog);
    let authority = app.authority();
    let origin = app.base_url();
    let path = format!(
        "/api/v1/sessions/{}",
        percent_encode_path_segment(&record_id)
    );
    let response = app
        .request(
            "DELETE",
            &path,
            &[
                ("Host", authority.as_str()),
                ("Origin", origin.as_str()),
                ("X-Codex-Profiler-Token", token.as_str()),
                ("Content-Type", "application/json"),
            ],
            b"{}",
        )
        .expect("delete request failed");
    assert!(
        (200..300).contains(&response.status),
        "delete request did not return success"
    );
    assert_response_redacted(&response, &fixture);

    let deleted_catalog = wait_for_deleted_catalog(&app, previous_revision);
    assert!(
        deleted_catalog["sessions"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "deleted session remains in the catalog"
    );
    assert!(
        deleted_catalog["ignored"]
            .as_array()
            .is_some_and(|ignored| ignored.len() == 1),
        "delete did not create exactly one ignore record"
    );
    assert_sqlite_delete_contract(&fixture);
    assert_source_tree_unchanged(&fixture, &before);
    app.assert_output_redacted(&fixture);
}

fn wait_for_projected_catalog(app: &mut TestApp, fixture: &SyntheticCodexHome) -> Value {
    let started = Instant::now();
    loop {
        let remaining = CONTRACT_DEADLINE.saturating_sub(started.elapsed());
        let response = match app.wait_for_catalog(remaining) {
            Ok(response) => response,
            Err(TestAppError::ExpectedMissingPhase1Route) => {
                panic!("{EXPECTED_MISSING_PHASE1_ROUTE}")
            }
            Err(error) => panic!("walking skeleton harness failed: {error}"),
        };
        let catalog = parse_catalog(response, fixture);
        if catalog["sessions"]
            .as_array()
            .is_some_and(|sessions| sessions.len() == 1)
        {
            return catalog;
        }
        assert!(
            started.elapsed() < CONTRACT_DEADLINE,
            "synthetic session was not projected before the deadline"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

fn wait_for_deleted_catalog(app: &TestApp, previous_revision: u64) -> Value {
    let started = Instant::now();
    loop {
        let response = app
            .request("GET", "/api/v1/catalog", &[], b"")
            .expect("catalog refresh after delete failed");
        assert!(
            response.status == 200,
            "catalog refresh returned a non-200 status"
        );
        let catalog: Value =
            serde_json::from_slice(&response.body).expect("catalog refresh returned invalid JSON");
        let revision = catalog_revision(&catalog);
        let sessions_empty = catalog["sessions"].as_array().is_some_and(Vec::is_empty);
        let ignored_present = catalog["ignored"]
            .as_array()
            .is_some_and(|ignored| ignored.len() == 1);
        if revision > previous_revision && sessions_empty && ignored_present {
            return catalog;
        }
        assert!(
            started.elapsed() < CONTRACT_DEADLINE,
            "committed delete was not reflected before the deadline"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

fn parse_catalog(response: HttpResponse, fixture: &SyntheticCodexHome) -> Value {
    assert!(
        response.status == 200,
        "catalog endpoint returned a non-200 status"
    );
    assert!(
        response
            .headers
            .get("content-type")
            .is_some_and(|value| value.starts_with("application/json")),
        "catalog endpoint did not return JSON"
    );
    assert_response_redacted(&response, fixture);
    serde_json::from_slice(&response.body).expect("catalog endpoint returned invalid JSON")
}

fn assert_catalog_contract(catalog: &Value, fixture: &SyntheticCodexHome) {
    let resolved_codex_home = fs::canonicalize(fixture.codex_home())
        .expect("synthetic CODEX_HOME canonicalization failed");
    let object = catalog
        .as_object()
        .expect("catalog response must be a JSON object");
    let actual_keys = object.keys().map(String::as_str).collect::<BTreeSet<_>>();
    let expected_keys = [
        "ignored",
        "mutationToken",
        "resolvedCodexHome",
        "revision",
        "rollout",
        "scan",
        "serverInstanceId",
        "sessions",
    ]
    .into_iter()
    .collect::<BTreeSet<_>>();
    assert!(
        actual_keys == expected_keys,
        "catalog response field allowlist changed"
    );
    assert!(
        catalog_revision(catalog) > 0,
        "catalog revision must advance after ingest"
    );
    assert!(
        catalog["serverInstanceId"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        "catalog serverInstanceId must be non-empty"
    );
    assert!(
        catalog["mutationToken"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        "catalog mutationToken must be non-empty"
    );
    assert!(
        catalog["resolvedCodexHome"].as_str() == resolved_codex_home.to_str(),
        "catalog resolvedCodexHome must match the isolated fixture"
    );
    assert!(
        catalog["scan"].is_object(),
        "catalog scan must be a typed object"
    );
    assert!(
        catalog["ignored"].as_array().is_some_and(Vec::is_empty),
        "new synthetic session must not be ignored"
    );

    let sessions = catalog["sessions"]
        .as_array()
        .expect("catalog sessions must be an array");
    assert!(
        sessions.len() == 1,
        "catalog must contain one synthetic session"
    );
    let session = sessions[0]
        .as_object()
        .expect("catalog session must be a JSON object");
    let actual_session_keys = session.keys().map(String::as_str).collect::<BTreeSet<_>>();
    let expected_session_keys = [
        "archived",
        "createdAt",
        "displayTitle",
        "hasExplicitTitle",
        "recordId",
        "shortId",
        "updatedAt",
        "health",
    ]
    .into_iter()
    .collect::<BTreeSet<_>>();
    assert!(
        actual_session_keys == expected_session_keys,
        "session response field allowlist changed"
    );
    assert!(
        session["displayTitle"].as_str() == Some(fixture.explicit_title()),
        "explicit session_index title was not projected"
    );
    assert!(
        session["hasExplicitTitle"].as_bool() == Some(true),
        "explicit-title provenance was not retained"
    );
    assert!(
        session["recordId"]
            .as_str()
            .is_some_and(|value| !value.is_empty() && value != fixture.source_session_id()),
        "mutation identity must be an opaque local recordId"
    );
    assert!(
        session["shortId"]
            .as_str()
            .is_some_and(|value| !value.is_empty() && value != fixture.source_session_id()),
        "display identity must not expose the full source UUID"
    );
    assert!(
        session["createdAt"].is_number(),
        "createdAt must be epoch milliseconds"
    );
    assert!(
        session["updatedAt"].is_number(),
        "updatedAt must be epoch milliseconds"
    );
    assert!(
        session["archived"].as_bool() == Some(false),
        "sessions-root fixture must be unarchived"
    );
}

fn assert_response_redacted(response: &HttpResponse, fixture: &SyntheticCodexHome) {
    for forbidden in [fixture.source_session_id(), fixture.prompt_canary()] {
        assert!(
            !contains_bytes(&response.body, forbidden.as_bytes()),
            "public response exposed private fixture data"
        );
        assert!(
            response
                .headers
                .values()
                .all(|value| !value.contains(forbidden)),
            "public response headers exposed private fixture data"
        );
    }
}

fn catalog_revision(catalog: &Value) -> u64 {
    catalog["revision"]
        .as_u64()
        .expect("catalog revision must be an unsigned integer")
}

fn assert_sqlite_catalog_contract(fixture: &SyntheticCodexHome, api_revision: u64) {
    let database = find_sqlite_database(fixture.data_dir());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("SQLite assertion runtime creation failed");
    runtime.block_on(async {
        let options = SqliteConnectOptions::new()
            .filename(&database)
            .read_only(true);
        let mut connection = SqliteConnection::connect_with(&options)
            .await
            .expect("walking skeleton SQLite database could not be opened");
        let event_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM normalized_events WHERE source_session_id = ?",
        )
        .bind(fixture.source_session_id())
        .fetch_one(&mut connection)
        .await
        .expect("normalized event lookup failed");
        let catalog_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM session_catalog WHERE source_session_id = ?")
                .bind(fixture.source_session_id())
                .fetch_one(&mut connection)
                .await
                .expect("session catalog lookup failed");
        let revision: i64 = sqlx::query_scalar("SELECT revision FROM app_state LIMIT 1")
            .fetch_one(&mut connection)
            .await
            .expect("app revision lookup failed");
        let safe_payloads: Vec<String> =
            sqlx::query_scalar("SELECT safe_payload FROM normalized_events")
                .fetch_all(&mut connection)
                .await
                .expect("safe payload lookup failed");

        assert!(
            event_count > 0,
            "full source identity is absent from typed fact storage"
        );
        assert!(
            catalog_count == 1,
            "full source identity is absent from catalog storage"
        );
        assert!(
            u64::try_from(revision).ok() == Some(api_revision),
            "API and SQLite revisions differ"
        );
        assert!(
            safe_payloads
                .iter()
                .all(|payload| !payload.contains(fixture.prompt_canary())),
            "prompt canary entered safe event storage"
        );
    });
}

fn assert_sqlite_delete_contract(fixture: &SyntheticCodexHome) {
    let database = find_sqlite_database(fixture.data_dir());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("SQLite assertion runtime creation failed");
    runtime.block_on(async {
        let options = SqliteConnectOptions::new()
            .filename(&database)
            .read_only(true);
        let mut connection = SqliteConnection::connect_with(&options)
            .await
            .expect("walking skeleton SQLite database could not be opened");
        let event_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM normalized_events WHERE source_session_id = ?",
        )
        .bind(fixture.source_session_id())
        .fetch_one(&mut connection)
        .await
        .expect("normalized event delete lookup failed");
        let catalog_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM session_catalog WHERE source_session_id = ?")
                .bind(fixture.source_session_id())
                .fetch_one(&mut connection)
                .await
                .expect("session catalog delete lookup failed");
        let ignored_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM ignored_sessions WHERE source_session_id = ?")
                .bind(fixture.source_session_id())
                .fetch_one(&mut connection)
                .await
                .expect("ignore marker lookup failed");

        assert!(event_count == 0, "delete retained normalized facts");
        assert!(catalog_count == 0, "delete retained the catalog projection");
        assert!(
            ignored_count == 1,
            "delete did not persist one ignore marker"
        );
    });
}

fn find_sqlite_database(root: &Path) -> PathBuf {
    let mut databases = Vec::new();
    collect_sqlite_databases(root, &mut databases).expect("data directory scan failed");
    assert!(
        databases.len() == 1,
        "walking skeleton must create exactly one SQLite database"
    );
    databases.remove(0)
}

fn collect_sqlite_databases(directory: &Path, databases: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            collect_sqlite_databases(&path, databases)?;
        } else if metadata.is_file() {
            let bytes = fs::read(&path)?;
            if bytes.starts_with(b"SQLite format 3\0") {
                databases.push(path);
            }
        }
    }
    Ok(())
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn percent_encode_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write;
            write!(encoded, "%{byte:02X}").expect("writing to a String cannot fail");
        }
    }
    encoded
}
