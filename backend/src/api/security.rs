use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{HeaderName, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

pub const MAX_MUTATION_BODY_BYTES: usize = 256;

static MUTATION_TOKEN_HEADER: HeaderName = HeaderName::from_static("x-codex-profiler-token");

#[derive(Clone)]
pub struct ProcessSecurityState {
    server_instance_id: Arc<str>,
    mutation_token: Arc<str>,
}

impl ProcessSecurityState {
    pub fn new() -> Self {
        Self {
            server_instance_id: Uuid::new_v4().to_string().into(),
            mutation_token: Uuid::new_v4().to_string().into(),
        }
    }

    pub fn server_instance_id(&self) -> &str {
        &self.server_instance_id
    }

    pub fn mutation_token(&self) -> &str {
        &self.mutation_token
    }

    pub fn accepts_mutation_token(&self, candidate: &str) -> bool {
        candidate == self.mutation_token.as_ref()
    }
}

impl Default for ProcessSecurityState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct ApiSecurityState {
    authority: Option<Arc<str>>,
    origin: Option<Arc<str>>,
    mutation_token: Arc<str>,
}

impl ApiSecurityState {
    pub fn new(authority: impl Into<Arc<str>>, process: &ProcessSecurityState) -> Self {
        let authority = authority.into();
        Self {
            origin: Some(format!("http://{authority}").into()),
            authority: Some(authority),
            mutation_token: process.mutation_token.clone(),
        }
    }

    #[doc(hidden)]
    pub fn unrestricted(process: &ProcessSecurityState) -> Self {
        Self {
            authority: None,
            origin: None,
            mutation_token: process.mutation_token.clone(),
        }
    }

    pub fn authority(&self) -> Option<&str> {
        self.authority.as_deref()
    }

    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }
}

pub async fn enforce_request_security(
    security: ApiSecurityState,
    request: Request<Body>,
    next: Next,
) -> Response {
    let Some(authority) = security.authority() else {
        return next.run(request).await;
    };
    if !header_equals(request.headers().get(HOST), authority) {
        return StatusCode::FORBIDDEN.into_response();
    }

    if is_mutation(request.method()) && request.uri().path() != "/v1/logs" {
        let origin = security.origin().unwrap_or_default();
        if !header_equals(request.headers().get(ORIGIN), origin)
            || !header_equals(
                request.headers().get(&MUTATION_TOKEN_HEADER),
                &security.mutation_token,
            )
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        let is_json = request
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"));
        if !is_json {
            return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
        }
        let oversized = request
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<usize>().ok())
            .is_some_and(|length| length > MAX_MUTATION_BODY_BYTES);
        if oversized {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }
    }

    next.run(request).await
}

fn header_equals(value: Option<&axum::http::HeaderValue>, expected: &str) -> bool {
    value
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == expected)
}

fn is_mutation(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}
