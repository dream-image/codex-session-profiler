use sqlx::{Connection, Row, SqliteConnection};
use uuid::Uuid;

use crate::domain::normalized_event::{NormalizedEvent, SourceSessionId};
use crate::domain::session::{RecordId, SessionRecord, format_fallback_title};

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
            source_revision: event.source_revision,
            occurred_at_ms: event.occurred_at_ms,
            archived: event.archived,
            explicit_title: event.safe_title.as_ref().map(|title| title.as_str()),
        },
        revision,
    )
    .await
}

struct ProjectionInput<'a> {
    record_id: RecordId,
    source_session_id: SourceSessionId,
    source_revision: u64,
    occurred_at_ms: i64,
    archived: bool,
    explicit_title: Option<&'a str>,
}

pub async fn replay_session_catalog(
    connection: &mut SqliteConnection,
    revision: u64,
) -> Result<Vec<SessionRecord>, sqlx::Error> {
    let facts = sqlx::query(
        "SELECT record_id, source_session_id, source_revision, occurred_at_ms, archived, explicit_title FROM normalized_events ORDER BY source_session_id, source_revision, observed_at_ms, idempotency_key",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut transaction = connection.begin().await?;
    sqlx::query("DELETE FROM session_catalog")
        .execute(&mut *transaction)
        .await?;

    for fact in facts {
        let record_id = parse_record_id(fact.try_get::<String, _>("record_id")?)?;
        let source_session_id =
            parse_source_session_id(fact.try_get::<String, _>("source_session_id")?)?;
        let source_revision = from_storage_u64(fact.try_get("source_revision")?)?;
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
        )
        .await?;
    }

    let sessions = load_ordered_sessions(&mut transaction).await?;
    transaction.commit().await?;
    Ok(sessions)
}

async fn apply_projection_values(
    connection: &mut SqliteConnection,
    input: ProjectionInput<'_>,
    revision: u64,
) -> Result<(), sqlx::Error> {
    let source_revision = to_storage_u64(input.source_revision)?;
    let revision = to_storage_u64(revision)?;
    let short_id = input.source_session_id.short_id();
    let display_title = input
        .explicit_title
        .map(str::to_owned)
        .unwrap_or_else(|| format_fallback_title(input.occurred_at_ms, &input.source_session_id));

    sqlx::query(
        "INSERT INTO session_catalog (record_id, source_session_id, source_revision, short_id, explicit_title, display_title, created_at_ms, updated_at_ms, archived, revision) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(source_session_id) DO UPDATE SET source_revision = excluded.source_revision, explicit_title = excluded.explicit_title, display_title = excluded.display_title, created_at_ms = MIN(session_catalog.created_at_ms, excluded.created_at_ms), updated_at_ms = MAX(session_catalog.updated_at_ms, excluded.updated_at_ms), archived = excluded.archived, revision = excluded.revision WHERE excluded.source_revision >= session_catalog.source_revision",
    )
    .bind(input.record_id.0.to_string())
    .bind(input.source_session_id)
    .bind(source_revision)
    .bind(short_id)
    .bind(input.explicit_title)
    .bind(display_title)
    .bind(input.occurred_at_ms)
    .bind(input.occurred_at_ms)
    .bind(input.archived)
    .bind(revision)
    .execute(&mut *connection)
    .await?;

    sqlx::query(
        "UPDATE session_catalog AS catalog SET short_id = CASE WHEN (SELECT COUNT(*) FROM session_catalog AS collision WHERE substr(replace(collision.source_session_id, '-', ''), 1, 8) = substr(replace(catalog.source_session_id, '-', ''), 1, 8)) > 1 THEN substr(replace(catalog.source_session_id, '-', ''), 1, 12) ELSE substr(replace(catalog.source_session_id, '-', ''), 1, 8) END",
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn load_ordered_sessions(
    connection: &mut SqliteConnection,
) -> Result<Vec<SessionRecord>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT record_id, short_id, display_title, explicit_title IS NOT NULL AS has_explicit_title, created_at_ms, updated_at_ms, archived FROM session_catalog ORDER BY archived ASC, updated_at_ms DESC, record_id ASC",
    )
    .fetch_all(connection)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SessionRecord {
                record_id: parse_record_id(row.try_get("record_id")?)?,
                short_id: row.try_get("short_id")?,
                display_title: row.try_get("display_title")?,
                has_explicit_title: row.try_get("has_explicit_title")?,
                created_at_ms: row.try_get("created_at_ms")?,
                updated_at_ms: row.try_get("updated_at_ms")?,
                archived: row.try_get("archived")?,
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

fn from_storage_u64(value: i64) -> Result<u64, sqlx::Error> {
    u64::try_from(value)
        .map_err(|_| sqlx::Error::Protocol("invalid stored numeric value".to_owned()))
}
