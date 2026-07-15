pub mod dto;
pub mod handlers;
pub mod security;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{delete, get, post};

use crate::otlp::OtlpState;
use crate::source::CatalogScanHandle;
use crate::store::StoreHandle;
use crate::store::queries::CatalogQuery;

use self::handlers::{
    clear_sessions, delete_session, get_catalog, get_otlp, get_session_analysis,
    get_session_evidence, ingest_otlp, restore_ignored, set_otlp,
};
use self::security::{
    ApiSecurityState, MAX_MUTATION_BODY_BYTES, ProcessSecurityState, enforce_request_security,
};

#[derive(Clone)]
pub struct ApiState {
    pub(crate) query: CatalogQuery,
    pub(crate) store: StoreHandle,
    pub(crate) scan_handle: CatalogScanHandle,
    pub(crate) resolved_codex_home: Arc<str>,
    pub(crate) security: ProcessSecurityState,
    pub(crate) otlp: OtlpState,
}

impl ApiState {
    pub fn new(
        query: CatalogQuery,
        store: StoreHandle,
        scan_handle: CatalogScanHandle,
        resolved_codex_home: impl Into<Arc<str>>,
        security: ProcessSecurityState,
    ) -> Self {
        Self {
            query,
            store,
            scan_handle,
            resolved_codex_home: resolved_codex_home.into(),
            security,
            otlp: OtlpState::default(),
        }
    }

    pub fn with_otlp_state(mut self, otlp: OtlpState) -> Self {
        self.otlp = otlp;
        self
    }

    pub fn scan_handle(&self) -> CatalogScanHandle {
        self.scan_handle.clone()
    }
}

pub fn api_router(state: ApiState, security: ApiSecurityState) -> Router {
    let otlp_state = state.clone();
    apply_api_security(api_routes(state).merge(otlp_routes(otlp_state)), security)
}

pub(crate) fn api_routes(state: ApiState) -> Router {
    Router::new()
        .route("/api/v1/catalog", get(get_catalog))
        .route("/api/v1/otlp", get(get_otlp).post(set_otlp))
        .route(
            "/api/v1/sessions/{record_id}/evidence",
            get(get_session_evidence),
        )
        .route(
            "/api/v1/sessions/{record_id}/analysis",
            get(get_session_analysis),
        )
        .route("/api/v1/sessions/{record_id}", delete(delete_session))
        .route("/api/v1/sessions/clear", post(clear_sessions))
        .route(
            "/api/v1/ignored/{ignored_id}/restore",
            post(restore_ignored),
        )
        .layer(DefaultBodyLimit::max(MAX_MUTATION_BODY_BYTES))
        .with_state(state)
}

pub(crate) fn otlp_routes(state: ApiState) -> Router {
    Router::new()
        .route("/v1/logs", post(ingest_otlp))
        .layer(DefaultBodyLimit::max(crate::otlp::MAX_BODY_BYTES))
        .with_state(state)
}

pub(crate) fn apply_api_security(router: Router, security: ApiSecurityState) -> Router {
    router.layer(middleware::from_fn(move |request, next| {
        enforce_request_security(security.clone(), request, next)
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use async_trait::async_trait;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use serde_json::Value;
    use tempfile::TempDir;
    use tokio::sync::mpsc;
    use tower::ServiceExt;

    use crate::domain::normalized_event::{
        EventKind, NORMALIZED_EVENT_SCHEMA_V1, NormalizedEvent, NormalizedEventV1, SourceKind,
        SourceSessionId,
    };
    use crate::domain::session::{ScanProgress, ScanReason, ScanState};
    use crate::privacy::SafeTitle;
    use crate::source::{
        SafeEventSink, SourceAdapter, SourceAdapterError, spawn_catalog_scanner_owner,
    };
    use crate::store::queries::CatalogQuery;
    use crate::store::writer::spawn_single_writer;

    use super::security::{ApiSecurityState, ProcessSecurityState};
    use super::{ApiState, api_router};

    const SOURCE_ID: &str = "11111111-2222-4333-8444-555555555555";

    #[tokio::test]
    async fn catalog_dto_is_atomic_and_safe() {
        let root = TempDir::new().unwrap();
        let database_path = root.path().join("catalog.sqlite3");
        let (_writer, store) = spawn_single_writer(&database_path).await.unwrap();
        let generation = store.begin_scan(ScanReason::Startup).await.unwrap();
        store.ingest(generation, observed_event()).await.unwrap();
        let progress = ScanProgress {
            examined: 1,
            discovered: 1,
        };
        let committed = store
            .update_scan_progress(
                generation,
                ScanState::Scanning {
                    generation,
                    progress,
                },
            )
            .await
            .unwrap();
        let query = CatalogQuery::connect(&database_path).await.unwrap();
        let (event_sender, _event_receiver) = mpsc::channel(1);
        let (_scanner_owner, scan_handle) =
            spawn_catalog_scanner_owner(Box::new(IdleAdapter), SafeEventSink::new(event_sender));
        let security = ProcessSecurityState::new();
        let request_security = ApiSecurityState::unrestricted(&security);
        let state = ApiState::new(query, store, scan_handle, "/safe/codex-home", security);

        let response = api_router(state, request_security)
            .oneshot(
                Request::builder()
                    .uri("/api/v1/catalog")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        let keys = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        assert_eq!(
            keys,
            [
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
            .collect()
        );
        assert_eq!(json["revision"], committed.revision);
        assert_eq!(json["resolvedCodexHome"], "/safe/codex-home");
        assert_eq!(json["scan"]["state"], "scanning");
        assert_eq!(json["scan"]["generation"], generation.0);
        assert_eq!(json["scan"]["progress"]["examined"], 1);
        assert_eq!(json["scan"]["progress"]["discovered"], 1);
        assert_eq!(json["sessions"].as_array().unwrap().len(), 1);

        let serialized = String::from_utf8(body.to_vec()).unwrap();
        for forbidden in [
            SOURCE_ID,
            "rollout-2026-07-14.jsonl",
            "/private/source",
            "/workspace/cwd",
            "raw compatibility error",
            "PROMPT_CANARY_DO_NOT_PERSIST",
        ] {
            assert!(!serialized.contains(forbidden));
        }
    }

    struct IdleAdapter;

    #[async_trait]
    impl SourceAdapter for IdleAdapter {
        async fn scan(
            &mut self,
            _reason: ScanReason,
            _sink: &SafeEventSink,
        ) -> Result<ScanProgress, SourceAdapterError> {
            Ok(ScanProgress::default())
        }
    }

    fn observed_event() -> NormalizedEvent {
        NormalizedEvent::V1(NormalizedEventV1 {
            schema_version: NORMALIZED_EVENT_SCHEMA_V1,
            source_kind: SourceKind::CodexDesktop,
            event_kind: EventKind::SessionObserved,
            source_session_id: SourceSessionId::parse(SOURCE_ID).unwrap(),
            source_revision: "o1:1".to_owned(),
            occurred_at_ms: 1_720_958_400_000,
            observed_at_ms: 1_720_958_400_100,
            archived: false,
            safe_title: SafeTitle::from_session_index_thread_name("Safe explicit title"),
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
}
