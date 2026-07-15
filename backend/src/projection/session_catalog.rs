use std::collections::HashMap;

use sqlx::{Connection, Row, SqliteConnection};
use uuid::Uuid;

use crate::domain::normalized_event::{NormalizedEvent, SourceSessionId};
use crate::domain::session::{RecordId, SessionRecord, format_fallback_title};
use crate::domain::source_health::SourceHealth;
use crate::store::queries::{SOURCE_HEALTH_SELECT, decode_source_health_row};

pub async fn apply_normalized_event(
    connection: &mut SqliteConnection,
    event: &NormalizedEvent,
    record_id: RecordId,
    revision: u64,
) -> Result<(), sqlx::Error> {
    let NormalizedEvent::V1(event) = event;
    apply_projection_values(
        connection,
        ProjectionInput {
            record_id,
            source_session_id: event.source_session_id,
            source_revision: event.source_revision.clone(),
            occurred_at_ms: event.occurred_at_ms,
            archived: event.archived,
            explicit_title: event.safe_title.as_ref().map(|title| title.as_str()),
        },
        revision,
        true,
    )
    .await
}

struct ProjectionInput<'a> {
    record_id: RecordId,
    source_session_id: SourceSessionId,
    source_revision: String,
    occurred_at_ms: i64,
    archived: bool,
    explicit_title: Option<&'a str>,
}

pub async fn replay_session_catalog(
    connection: &mut SqliteConnection,
    revision: u64,
) -> Result<Vec<SessionRecord>, sqlx::Error> {
    let mut transaction = connection.begin().await?;
    let facts = sqlx::query(
        "SELECT record_id, source_session_id, source_revision, occurred_at_ms, archived, explicit_title FROM normalized_events ORDER BY source_session_id, CAST(substr(source_revision, 4) AS INTEGER), observed_at_ms, idempotency_key",
    )
    .fetch_all(&mut *transaction)
    .await?;
    sqlx::query("DELETE FROM session_catalog")
        .execute(&mut *transaction)
        .await?;

    for fact in facts {
        let record_id = parse_record_id(fact.try_get::<String, _>("record_id")?)?;
        let source_session_id =
            parse_source_session_id(fact.try_get::<String, _>("source_session_id")?)?;
        let source_revision = fact.try_get::<String, _>("source_revision")?;
        let occurred_at_ms = fact.try_get("occurred_at_ms")?;
        let archived = fact.try_get("archived")?;
        let explicit_title = fact.try_get::<Option<String>, _>("explicit_title")?;
        apply_projection_values(
            &mut transaction,
            ProjectionInput {
                record_id,
                source_session_id,
                source_revision,
                occurred_at_ms,
                archived,
                explicit_title: explicit_title.as_deref(),
            },
            revision,
            false,
        )
        .await?;
    }

    refresh_catalog_identity(&mut transaction).await?;
    let sessions = load_ordered_sessions(&mut transaction).await?;
    transaction.commit().await?;
    Ok(sessions)
}

async fn apply_projection_values(
    connection: &mut SqliteConnection,
    input: ProjectionInput<'_>,
    revision: u64,
    refresh_identity: bool,
) -> Result<(), sqlx::Error> {
    let had_session: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM session_catalog WHERE source_session_id = ?)",
    )
    .bind(input.source_session_id)
    .fetch_one(&mut *connection)
    .await?;
    let revision = to_storage_u64(revision)?;
    let short_id = input.source_session_id.short_id();
    let display_title = input
        .explicit_title
        .map(str::to_owned)
        .unwrap_or_else(|| format_fallback_title(input.occurred_at_ms, &input.source_session_id));

    sqlx::query(
        "INSERT INTO session_catalog (record_id, source_session_id, source_revision, short_id, explicit_title, display_title, created_at_ms, updated_at_ms, archived, revision) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(source_session_id) DO UPDATE SET source_revision = excluded.source_revision, explicit_title = excluded.explicit_title, display_title = excluded.display_title, created_at_ms = MIN(session_catalog.created_at_ms, excluded.created_at_ms), updated_at_ms = MAX(session_catalog.updated_at_ms, excluded.updated_at_ms), archived = MAX(session_catalog.archived, excluded.archived), revision = excluded.revision WHERE CAST(substr(excluded.source_revision, 4) AS INTEGER) >= CAST(substr(session_catalog.source_revision, 4) AS INTEGER)",
    )
    .bind(input.record_id.0.to_string())
    .bind(input.source_session_id)
    .bind(input.source_revision)
    .bind(short_id)
    .bind(input.explicit_title)
    .bind(display_title)
    .bind(input.occurred_at_ms)
    .bind(input.occurred_at_ms)
    .bind(input.archived)
    .bind(revision)
    .execute(&mut *connection)
    .await?;

    if refresh_identity && !had_session {
        refresh_catalog_identity(connection).await?;
    }
    Ok(())
}

pub(crate) async fn refresh_catalog_identity(
    connection: &mut SqliteConnection,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE session_catalog AS catalog SET short_id = CASE WHEN (SELECT COUNT(*) FROM session_catalog AS collision WHERE substr(replace(collision.source_session_id, '-', ''), 1, 8) = substr(replace(catalog.source_session_id, '-', ''), 1, 8)) > 1 THEN substr(replace(catalog.source_session_id, '-', ''), 1, 12) ELSE substr(replace(catalog.source_session_id, '-', ''), 1, 8) END",
    )
    .execute(&mut *connection)
    .await?;
    refresh_fallback_titles(connection).await?;
    Ok(())
}

async fn refresh_fallback_titles(connection: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    let rows = sqlx::query(
        "SELECT record_id, display_title, short_id FROM session_catalog WHERE explicit_title IS NULL",
    )
    .fetch_all(&mut *connection)
    .await?;
    for row in rows {
        let record_id: String = row.try_get("record_id")?;
        let display_title: String = row.try_get("display_title")?;
        let short_id: String = row.try_get("short_id")?;
        let prefix = display_title
            .rsplit_once(" · ")
            .map(|(prefix, _)| prefix)
            .ok_or_else(|| sqlx::Error::Protocol("invalid fallback title".to_owned()))?;
        let display_title = format!("{prefix} · {short_id}");
        sqlx::query("UPDATE session_catalog SET display_title = ? WHERE record_id = ?")
            .bind(display_title)
            .bind(record_id)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

async fn load_ordered_sessions(
    connection: &mut SqliteConnection,
) -> Result<Vec<SessionRecord>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT record_id, source_session_id, short_id, display_title, explicit_title IS NOT NULL AS has_explicit_title, created_at_ms, updated_at_ms, archived FROM session_catalog ORDER BY archived ASC, updated_at_ms DESC, record_id ASC",
    )
    .fetch_all(&mut *connection)
    .await?;
    let health_rows = sqlx::query(SOURCE_HEALTH_SELECT)
        .fetch_all(&mut *connection)
        .await?;
    let health_by_session = health_rows
        .into_iter()
        .map(|row| {
            let source_session_id: String = row.try_get("source_session_id")?;
            let health = decode_source_health_row(&row)
                .map_err(|_| sqlx::Error::Protocol("invalid source health".to_owned()))?;
            Ok::<_, sqlx::Error>((source_session_id, health))
        })
        .collect::<Result<HashMap<_, _>, _>>()?;
    rows.into_iter()
        .map(|row| {
            let source_session_id: String = row.try_get("source_session_id")?;
            Ok(SessionRecord {
                record_id: parse_record_id(row.try_get("record_id")?)?,
                short_id: row.try_get("short_id")?,
                display_title: row.try_get("display_title")?,
                has_explicit_title: row.try_get("has_explicit_title")?,
                created_at_ms: row.try_get("created_at_ms")?,
                updated_at_ms: row.try_get("updated_at_ms")?,
                archived: row.try_get("archived")?,
                health: health_by_session
                    .get(&source_session_id)
                    .cloned()
                    .unwrap_or_else(SourceHealth::disabled),
            })
        })
        .collect()
}

fn parse_record_id(value: String) -> Result<RecordId, sqlx::Error> {
    Uuid::parse_str(&value)
        .map(RecordId)
        .map_err(|_| sqlx::Error::Protocol("invalid local record identity".to_owned()))
}

fn parse_source_session_id(value: String) -> Result<SourceSessionId, sqlx::Error> {
    SourceSessionId::parse(&value)
        .ok_or_else(|| sqlx::Error::Protocol("invalid internal source identity".to_owned()))
}

fn to_storage_u64(value: u64) -> Result<i64, sqlx::Error> {
    i64::try_from(value)
        .map_err(|_| sqlx::Error::Protocol("numeric value exceeds storage range".to_owned()))
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
    use sqlx::{Connection, SqliteConnection};
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::replay_session_catalog;

    #[tokio::test]
    async fn orders_unarchived_then_updated_desc() {
        let root = TempDir::new().unwrap();
        let database_path = root.path().join("catalog.sqlite3");
        let mut connection = SqliteConnection::connect_with(
            &SqliteConnectOptions::new()
                .filename(&database_path)
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await
        .unwrap();
        sqlx::migrate!().run(&mut connection).await.unwrap();
        insert_fact(
            &mut connection,
            "aaaaaaaa-1111-4111-8111-111111111111",
            300,
            false,
            None,
        )
        .await;
        insert_fact(
            &mut connection,
            "aaaaaaaa-2222-4222-8222-222222222222",
            200,
            false,
            None,
        )
        .await;
        insert_fact(
            &mut connection,
            "bbbbbbbb-3333-4333-8333-333333333333",
            400,
            true,
            Some("Archived"),
        )
        .await;

        let sessions = replay_session_catalog(&mut connection, 7).await.unwrap();

        assert_eq!(sessions.len(), 3);
        assert_eq!(sessions[0].updated_at_ms, 300);
        assert!(!sessions[0].archived);
        assert_eq!(sessions[1].updated_at_ms, 200);
        assert!(!sessions[1].archived);
        assert_eq!(sessions[2].updated_at_ms, 400);
        assert!(sessions[2].archived);
        assert_eq!(sessions[0].short_id, "aaaaaaaa1111");
        assert_eq!(sessions[1].short_id, "aaaaaaaa2222");
        assert_eq!(sessions[2].short_id, "bbbbbbbb");
        assert!(sessions[0].display_title.ends_with(&sessions[0].short_id));
        assert!(sessions[1].display_title.ends_with(&sessions[1].short_id));
    }

    async fn insert_fact(
        connection: &mut SqliteConnection,
        source_session_id: &str,
        occurred_at_ms: i64,
        archived: bool,
        explicit_title: Option<&str>,
    ) {
        sqlx::query(
            "INSERT INTO normalized_events (idempotency_key, record_id, schema_version, source_kind, event_kind, source_session_id, source_revision, occurred_at_ms, observed_at_ms, archived, explicit_title, safe_payload) VALUES (?, ?, 1, 'codex_desktop', 'session_observed', ?, ?, ?, ?, ?, ?, '{}')",
        )
        .bind(format!("fact:{source_session_id}"))
        .bind(Uuid::new_v4().to_string())
        .bind(source_session_id)
        .bind(format!("o1:{occurred_at_ms}"))
        .bind(occurred_at_ms)
        .bind(occurred_at_ms)
        .bind(archived)
        .bind(explicit_title)
        .execute(connection)
        .await
        .unwrap();
    }
}
