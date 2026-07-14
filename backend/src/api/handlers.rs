use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use crate::domain::session::RecordId;
use crate::store::StoreError;

use super::ApiState;
use super::dto::{CatalogSnapshotDto, EmptyMutationRequest};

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
    headers: HeaderMap,
    Json(_request): Json<EmptyMutationRequest>,
) -> Result<StatusCode, ApiError> {
    let token = headers
        .get("x-codex-profiler-token")
        .and_then(|value| value.to_str().ok())
        .ok_or(ApiError::Forbidden)?;
    if !state.security.accepts_mutation_token(token) {
        return Err(ApiError::Forbidden);
    }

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
