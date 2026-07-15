use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use crate::domain::session::{IgnoredId, RecordId, ScanReason};
use crate::store::{
    ClearAllPayload, ClearAllResult, ClearConfirmation, RestorePayload, StoreError,
};

use super::ApiState;
use super::dto::{
    AnalysisSnapshotDto, CatalogSnapshotDto, ClearSessionsConflictResponse, ClearSessionsRequest,
    ClearSessionsResponse, EmptyMutationRequest, OtlpEvidenceDto, OtlpStatusDto, OtlpToggleRequest,
};

pub async fn get_catalog(
    State(state): State<ApiState>,
) -> Result<Json<CatalogSnapshotDto>, ApiError> {
    let snapshot = state
        .query
        .catalog_snapshot()
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(CatalogSnapshotDto::from_db_snapshot(
        snapshot,
        &state.resolved_codex_home,
        &state.security,
    )))
}

pub async fn get_otlp(State(state): State<ApiState>) -> Json<OtlpStatusDto> {
    Json(OtlpStatusDto::from(state.otlp.status()))
}

pub async fn get_session_evidence(
    State(state): State<ApiState>,
    Path(record_id): Path<String>,
) -> Result<Json<Vec<OtlpEvidenceDto>>, ApiError> {
    let record_id = Uuid::parse_str(&record_id)
        .map(RecordId)
        .map_err(|_| ApiError::BadRequest)?;
    let evidence = state
        .query
        .otlp_evidence_for_record(record_id)
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .map(OtlpEvidenceDto::from)
        .collect();
    Ok(Json(evidence))
}

pub async fn get_session_analysis(
    State(state): State<ApiState>,
    Path(record_id): Path<String>,
) -> Result<Json<AnalysisSnapshotDto>, ApiError> {
    let record_id = Uuid::parse_str(&record_id)
        .map(RecordId)
        .map_err(|_| ApiError::BadRequest)?;
    let analysis = state
        .query
        .analysis_for_record(record_id)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(AnalysisSnapshotDto::from(analysis)))
}

pub async fn set_otlp(
    State(state): State<ApiState>,
    Json(request): Json<OtlpToggleRequest>,
) -> Result<Json<OtlpStatusDto>, ApiError> {
    if request.enabled {
        state
            .otlp
            .configure_codex()
            .await
            .map_err(|_| ApiError::Internal)?;
    }
    state.otlp.set_enabled(request.enabled);
    Ok(Json(OtlpStatusDto::from(state.otlp.status())))
}

pub async fn ingest_otlp(
    State(state): State<ApiState>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    if !state.otlp.enabled() {
        return Err(ApiError::NotFound);
    }
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .unwrap_or_default();
    let batch = match crate::otlp::decode_payload(content_type, &body) {
        Ok(batch) => batch,
        Err(_) => {
            state.otlp.record_rejection();
            return Err(ApiError::BadRequest);
        }
    };
    let received_at_ms = Utc::now().timestamp_millis();
    let (evidence, accounting) = batch.into_parts();
    let summary = if evidence.is_empty() {
        Default::default()
    } else {
        state
            .store
            .ingest_otlp(evidence, received_at_ms)
            .await
            .map_err(ApiError::from_store)?
    };
    state
        .otlp
        .record_ingest(accounting, summary, received_at_ms);
    Ok(StatusCode::OK)
}

pub async fn delete_session(
    State(state): State<ApiState>,
    Path(record_id): Path<String>,
    Json(_request): Json<EmptyMutationRequest>,
) -> Result<StatusCode, ApiError> {
    let record_id = Uuid::parse_str(&record_id)
        .map(RecordId)
        .map_err(|_| ApiError::BadRequest)?;
    state
        .store
        .delete_one(record_id)
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn clear_sessions(
    State(state): State<ApiState>,
    Json(request): Json<ClearSessionsRequest>,
) -> Result<Response, ApiError> {
    let confirmation =
        ClearConfirmation::parse_exact(&request.confirmation).ok_or(ApiError::BadRequest)?;
    let _lease = state.scan_handle.quiesce().await;
    let result = state
        .store
        .clear_all(ClearAllPayload {
            confirmation,
            expected_revision: request.expected_revision,
            expected_count: request.expected_count,
        })
        .await
        .map_err(ApiError::from_store)?;

    Ok(match result {
        ClearAllResult::Committed(ack) => Json(ClearSessionsResponse::from(ack)).into_response(),
        ClearAllResult::Conflict(conflict) => (
            StatusCode::CONFLICT,
            Json(ClearSessionsConflictResponse::from(conflict)),
        )
            .into_response(),
    })
}

pub async fn restore_ignored(
    State(state): State<ApiState>,
    Path(ignored_id): Path<String>,
    Json(_request): Json<EmptyMutationRequest>,
) -> Result<Json<CatalogSnapshotDto>, ApiError> {
    let ignored_id = Uuid::parse_str(&ignored_id)
        .map(IgnoredId)
        .map_err(|_| ApiError::BadRequest)?;
    state
        .store
        .restore(RestorePayload { ignored_id })
        .await
        .map_err(ApiError::from_store)?;
    state
        .scan_handle
        .rescan_and_wait(ScanReason::Restore)
        .await
        .map_err(|_| ApiError::Internal)?;
    let snapshot = state
        .query
        .catalog_snapshot()
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(CatalogSnapshotDto::from_db_snapshot(
        snapshot,
        &state.resolved_codex_home,
        &state.security,
    )))
}

pub enum ApiError {
    BadRequest,
    Forbidden,
    NotFound,
    Internal,
}

impl ApiError {
    fn from_store(error: StoreError) -> Self {
        match error {
            StoreError::RecordNotFound => Self::NotFound,
            _ => Self::Internal,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        status.into_response()
    }
}
