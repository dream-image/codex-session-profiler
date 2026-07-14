use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use crate::domain::session::{IgnoredId, RecordId, ScanReason};
use crate::store::{
    ClearAllPayload, ClearAllResult, ClearConfirmation, RestorePayload, StoreError,
};

use super::ApiState;
use super::dto::{
    CatalogSnapshotDto, ClearSessionsConflictResponse, ClearSessionsRequest, ClearSessionsResponse,
    EmptyMutationRequest,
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
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        status.into_response()
    }
}
