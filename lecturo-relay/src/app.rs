use std::convert::Infallible;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use lecturo_domain::error::codes;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::config::RelayConfig;
use crate::error::error_response;
use crate::quota::{current_day_utc, quota_verdict, Plan, QuotaVerdict};
use crate::quota_store::FileQuotaStore;
use crate::stream::{usage_from_json_body, SseUsageScanner};
use crate::upstream::{prepare_upstream_request, Upstream};

const DOCS_HTML: &str = include_str!("../resources/docs.html");
const OPENAPI_JSON: &str = include_str!("../resources/openapi.json");
const HEALTH_BODY: &str = r#"{"status":"ok"}"#;

const UNAUTHORIZED_MESSAGE: &str =
    "Missing device id — the app identifies the install, no sign-in exists";
const INVALID_PAYLOAD_MESSAGE: &str = "The request body is not valid.";
const NOT_FOUND_MESSAGE: &str = "Not found.";
const METHOD_NOT_ALLOWED_MESSAGE: &str = "Method not allowed.";
const CHAT_METHOD_NOT_ALLOWED_MESSAGE: &str = "Use POST";
const UPSTREAM_FAILED_MESSAGE: &str = "The upstream service failed.";

pub struct AppState {
    pub config: RelayConfig,
    pub store: Arc<FileQuotaStore>,
    pub upstream: Upstream,
    pub plan: Plan,
}

impl AppState {
    pub fn new(config: RelayConfig) -> Arc<Self> {
        let store = Arc::new(FileQuotaStore::open(&config.quota_file));
        let upstream = Upstream::new(&config);
        let plan = Plan::free(&config);
        Arc::new(Self {
            config,
            store,
            upstream,
            plan,
        })
    }
}

pub fn build_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health).fallback(method_not_allowed))
        .route("/v1/models", get(models).fallback(method_not_allowed))
        .route("/models", get(models).fallback(method_not_allowed))
        .route("/docs", get(docs_redirect).fallback(method_not_allowed))
        .route("/docs/", get(docs_html).fallback(method_not_allowed))
        .route(
            "/openapi.json",
            get(openapi_json).fallback(method_not_allowed),
        )
        .route(
            "/v1/chat/completions",
            post(chat).fallback(chat_method_not_allowed),
        )
        .route(
            "/chat/completions",
            post(chat).fallback(chat_method_not_allowed),
        )
        .fallback(not_found)
        .with_state(state)
}

async fn health() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        HEALTH_BODY,
    )
        .into_response()
}

async fn models(State(state): State<Arc<AppState>>) -> Response {
    let body = serde_json::json!({
        "data": [{ "id": &state.config.model }]
    })
    .to_string();
    json_response(StatusCode::OK, body)
}

async fn docs_redirect() -> Response {
    (StatusCode::FOUND, [(header::LOCATION, "/docs/")]).into_response()
}

async fn docs_html() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        DOCS_HTML,
    )
        .into_response()
}

async fn openapi_json() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        OPENAPI_JSON,
    )
        .into_response()
}

async fn not_found() -> Response {
    error_response(StatusCode::NOT_FOUND, codes::NOT_FOUND, NOT_FOUND_MESSAGE)
}

async fn method_not_allowed() -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        codes::METHOD_NOT_ALLOWED,
        METHOD_NOT_ALLOWED_MESSAGE,
    )
}

async fn chat_method_not_allowed() -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        codes::METHOD_NOT_ALLOWED,
        CHAT_METHOD_NOT_ALLOWED_MESSAGE,
    )
}

fn json_response(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// The device id from `Authorization: Bearer <device id>`, trimmed. A missing,
/// non-Bearer, or blank credential yields `None`.
fn device_id(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let mut parts = raw.splitn(2, char::is_whitespace);
    let scheme = parts.next()?;
    let token = parts.next().unwrap_or("").trim();
    if !scheme.eq_ignore_ascii_case("Bearer") || token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

fn is_event_stream(content_type: &str) -> bool {
    content_type
        .to_ascii_lowercase()
        .contains("text/event-stream")
}

async fn chat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    let Some(device) = device_id(&headers) else {
        return error_response(
            StatusCode::UNAUTHORIZED,
            codes::UNAUTHORIZED,
            UNAUTHORIZED_MESSAGE,
        );
    };

    let day = current_day_utc();
    if let QuotaVerdict::Denied { message } =
        quota_verdict(state.store.usage(&device, &day), &state.plan)
    {
        return error_response(
            StatusCode::TOO_MANY_REQUESTS,
            codes::QUOTA_EXCEEDED,
            &message,
        );
    }

    let body = match axum::body::to_bytes(request.into_body(), usize::MAX).await {
        Ok(body) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                codes::INVALID_PAYLOAD,
                INVALID_PAYLOAD_MESSAGE,
            );
        }
    };

    let (upstream_body, request_stream) = match prepare_upstream_request(&body, &state.config.model)
    {
        Ok(prepared) => prepared,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                codes::INVALID_PAYLOAD,
                INVALID_PAYLOAD_MESSAGE,
            );
        }
    };

    let upstream = match state.upstream.send(upstream_body).await {
        Ok(response) => response,
        Err(_) => {
            return error_response(
                StatusCode::BAD_GATEWAY,
                codes::UPSTREAM_FAILED,
                UPSTREAM_FAILED_MESSAGE,
            );
        }
    };

    let status = upstream.status();
    let content_type = upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    if !status.is_success() {
        return match upstream.bytes().await {
            Ok(bytes) => forward_non_streaming(status, content_type.as_deref(), bytes),
            Err(_) => error_response(
                StatusCode::BAD_GATEWAY,
                codes::UPSTREAM_FAILED,
                UPSTREAM_FAILED_MESSAGE,
            ),
        };
    }

    let upstream_is_sse = content_type
        .as_deref()
        .map(is_event_stream)
        .unwrap_or(false);
    if upstream_is_sse || request_stream {
        return stream_sse_response(state, upstream, status, content_type, device, day);
    }

    match upstream.bytes().await {
        Ok(bytes) => {
            let usage = usage_from_json_body(&bytes);
            state.store.record(&device, &day, 1, usage.total());
            forward_non_streaming(status, content_type.as_deref(), bytes)
        }
        Err(_) => error_response(
            StatusCode::BAD_GATEWAY,
            codes::UPSTREAM_FAILED,
            UPSTREAM_FAILED_MESSAGE,
        ),
    }
}

fn forward_non_streaming(status: StatusCode, content_type: Option<&str>, body: Bytes) -> Response {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    let content_type = content_type
        .and_then(|value| HeaderValue::from_str(value).ok())
        .unwrap_or_else(|| HeaderValue::from_static("application/json"));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, content_type);
    response
}

fn stream_sse_response(
    state: Arc<AppState>,
    mut upstream: reqwest::Response,
    status: StatusCode,
    content_type: Option<String>,
    device: String,
    day: String,
) -> Response {
    let (sender, receiver) = mpsc::channel::<Result<Bytes, Infallible>>(16);
    tokio::spawn(async move {
        let mut scanner = SseUsageScanner::new();
        let mut client_connected = true;
        loop {
            match upstream.chunk().await {
                Ok(Some(chunk)) => {
                    scanner.feed(&chunk);
                    // If the client disconnects, keep draining the upstream so
                    // the completed request is still metered accurately.
                    if client_connected && sender.send(Ok(chunk)).await.is_err() {
                        client_connected = false;
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
        let usage = scanner.finish();
        state.store.record(&device, &day, 1, usage.total());
    });

    let content_type = content_type
        .filter(|value| is_event_stream(value))
        .and_then(|value| HeaderValue::from_str(&value).ok())
        .unwrap_or_else(|| HeaderValue::from_static("text/event-stream"));

    let mut response = Response::new(Body::from_stream(ReceiverStream::new(receiver)));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_requires_a_non_blank_bearer_token() {
        let mut headers = HeaderMap::new();
        assert_eq!(device_id(&headers), None);

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer device-1"),
        );
        assert_eq!(device_id(&headers).as_deref(), Some("device-1"));

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer   paused  "),
        );
        assert_eq!(device_id(&headers).as_deref(), Some("paused"));

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer    "),
        );
        assert_eq!(device_id(&headers), None);

        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer"));
        assert_eq!(device_id(&headers), None);

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Basic device-1"),
        );
        assert_eq!(device_id(&headers), None);

        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("   "));
        assert_eq!(device_id(&headers), None);
    }
}
