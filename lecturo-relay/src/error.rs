use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use lecturo_domain::error::ErrorEnvelope;

/// Build the canonical relay-generated error response.
pub fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    let body = serde_json::to_string(&ErrorEnvelope::new(code, message)).unwrap_or_else(|_| {
        r#"{"error":{"code":"internal_error","message":"Internal error."}}"#.to_owned()
    });
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}
