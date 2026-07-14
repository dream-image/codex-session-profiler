use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SafeTitle(String);

impl SafeTitle {
    pub fn from_session_index_thread_name(thread_name: &str) -> Option<Self> {
        let scrubbed = thread_name
            .chars()
            .map(|character| {
                if character.is_control() {
                    ' '
                } else {
                    character
                }
            })
            .collect::<String>();
        let normalized = scrubbed.split_whitespace().collect::<Vec<_>>().join(" ");

        if normalized.is_empty() {
            return None;
        }

        let mut characters = normalized.chars();
        let mut title = characters.by_ref().take(120).collect::<String>();
        if characters.next().is_some() {
            title.pop();
            title.push('…');
        }

        Some(Self(title))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SafeTitle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SafeTitle([REDACTED])")
    }
}

#[cfg(test)]
mod tests {
    use sqlx::{Connection, SqliteConnection};

    use crate::domain::normalized_event::SourceSessionId;
    use crate::domain::session::format_fallback_title;

    use super::SafeTitle;

    #[test]
    fn safe_title_accepts_explicit_thread_name() {
        let title = SafeTitle::from_session_index_thread_name("  Phase\tOne\n\u{0007}Catalog  ")
            .expect("explicit thread name should produce a title");
        assert_eq!(title.as_str(), "Phase One Catalog");

        let long_name = "界".repeat(121);
        let title = SafeTitle::from_session_index_thread_name(&long_name)
            .expect("non-empty explicit thread name should produce a title");
        assert_eq!(title.as_str().chars().count(), 120);
        assert!(title.as_str().ends_with('…'));
    }

    #[test]
    fn safe_title_rejects_untrusted_content() {
        let prompt = "short prompt canary";
        let source_session_id =
            SourceSessionId::parse("01234567-89ab-cdef-0123-456789abcdef").unwrap();
        let fallback = format_fallback_title(1_700_000_000_000, &source_session_id);

        assert!(!fallback.contains(prompt));
        assert!(fallback.contains("01234567"));
        assert!(SafeTitle::from_session_index_thread_name(" \u{0000}\n\t ").is_none());
    }

    #[tokio::test]
    async fn source_session_id_debug_is_redacted() {
        let source_session_id =
            SourceSessionId::parse("01234567-89ab-cdef-0123-456789abcdef").unwrap();
        let debug = format!("{source_session_id:?}");

        assert_eq!(debug, "SourceSessionId([REDACTED])");
        assert!(!debug.contains("01234567-89ab-cdef-0123-456789abcdef"));

        let mut connection = SqliteConnection::connect(":memory:").await.unwrap();
        let bound: String = sqlx::query_scalar("SELECT ?")
            .bind(source_session_id)
            .fetch_one(&mut connection)
            .await
            .unwrap();
        assert_eq!(bound, "01234567-89ab-cdef-0123-456789abcdef");
    }
}
