use std::convert::Infallible;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, Request, StatusCode};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use lecturo_relay::quota::{current_day_utc, DeviceUsage};
use lecturo_relay::{build_app, AppState, RelayConfig};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Notify};
use tokio_stream::wrappers::ReceiverStream;
use tower::ServiceExt;

#[derive(Debug, Clone)]
struct CapturedRequest {
    authorization: Option<String>,
    content_type: Option<String>,
    body: Value,
}

#[derive(Clone)]
enum MockResponse {
    Json {
        status: u16,
        content_type: String,
        body: String,
    },
    Sse {
        chunks: Vec<String>,
    },
    GatedSse {
        first: String,
        rest: String,
        release: Arc<Notify>,
    },
}

#[derive(Clone)]
struct MockUpstream {
    captured: Arc<Mutex<Vec<CapturedRequest>>>,
    response: Arc<Mutex<MockResponse>>,
}

impl MockUpstream {
    fn new(response: MockResponse) -> Self {
        Self {
            captured: Arc::new(Mutex::new(Vec::new())),
            response: Arc::new(Mutex::new(response)),
        }
    }

    fn captured(&self) -> Vec<CapturedRequest> {
        self.captured.lock().expect("mock lock").clone()
    }

    fn call_count(&self) -> usize {
        self.captured.lock().expect("mock lock").len()
    }
}

fn sse_response(receiver: mpsc::Receiver<Result<Bytes, Infallible>>) -> Response {
    let mut response = Response::new(Body::from_stream(ReceiverStream::new(receiver)));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    response
}

async fn mock_chat(State(mock): State<MockUpstream>, headers: HeaderMap, body: Bytes) -> Response {
    let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    mock.captured
        .lock()
        .expect("mock lock")
        .push(CapturedRequest {
            authorization: headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            content_type: headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            body: parsed,
        });
    let response = mock.response.lock().expect("mock lock").clone();
    match response {
        MockResponse::Json {
            status,
            content_type,
            body,
        } => {
            let mut response = Response::new(Body::from(body));
            *response.status_mut() = StatusCode::from_u16(status).expect("mock status");
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_str(&content_type).expect("mock content type"),
            );
            response
        }
        MockResponse::Sse { chunks } => {
            let (sender, receiver) = mpsc::channel::<Result<Bytes, Infallible>>(16);
            tokio::spawn(async move {
                for chunk in chunks {
                    if sender.send(Ok(Bytes::from(chunk))).await.is_err() {
                        break;
                    }
                }
            });
            sse_response(receiver)
        }
        MockResponse::GatedSse {
            first,
            rest,
            release,
        } => {
            let (sender, receiver) = mpsc::channel::<Result<Bytes, Infallible>>(16);
            tokio::spawn(async move {
                if sender.send(Ok(Bytes::from(first))).await.is_err() {
                    return;
                }
                release.notified().await;
                let _ = sender.send(Ok(Bytes::from(rest))).await;
            });
            sse_response(receiver)
        }
    }
}

async fn spawn_mock(response: MockResponse) -> (MockUpstream, String) {
    let mock = MockUpstream::new(response);
    let app = Router::new()
        .route("/chat/completions", post(mock_chat))
        .with_state(mock.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock upstream");
    let address = listener.local_addr().expect("mock address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (mock, format!("http://{address}"))
}

fn test_config(upstream_base_url: &str, quota_file: &Path) -> RelayConfig {
    RelayConfig {
        port: 0,
        upstream_base_url: upstream_base_url.to_owned(),
        upstream_api_key: "upstream-key".to_owned(),
        model: "relay-model".to_owned(),
        free_daily_requests: 50,
        free_daily_tokens: 100_000,
        quota_file: quota_file.to_string_lossy().into_owned(),
    }
}

async fn spawn_relay(state: Arc<AppState>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind relay");
    let address = listener.local_addr().expect("relay address");
    let app = build_app(state);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{address}")
}

async fn oneshot(app: Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = app.oneshot(request).await.expect("relay response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body");
    (
        status,
        headers,
        String::from_utf8(bytes.to_vec()).expect("UTF-8 response"),
    )
}

fn chat_request(uri: &str, authorization: Option<&str>, body: &Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(authorization) = authorization {
        builder = builder.header(header::AUTHORIZATION, authorization);
    }
    builder
        .body(Body::from(body.to_string()))
        .expect("chat request")
}

fn error_code(body: &str, expected_code: &str) -> String {
    let value: Value = serde_json::from_str(body).expect("error JSON");
    assert_eq!(value["error"]["code"], expected_code, "error body: {body}");
    let message = value["error"]["message"]
        .as_str()
        .expect("error message")
        .to_owned();
    assert!(!message.is_empty(), "error message is present");
    message
}

fn header_text(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn success_json_response(prompt_tokens: i64, completion_tokens: i64) -> MockResponse {
    MockResponse::Json {
        status: 200,
        content_type: "application/json; charset=utf-8".to_owned(),
        body: json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}}],
            "usage": {
                "prompt_tokens": prompt_tokens,
                "completion_tokens": completion_tokens,
                "total_tokens": prompt_tokens + completion_tokens
            }
        })
        .to_string(),
    }
}

#[tokio::test]
async fn health_and_models_routes_respond() {
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(
        "http://127.0.0.1:1",
        &directory.path().join("quota.json"),
    ));
    let app = build_app(state);

    let (status, headers, body) = oneshot(
        app.clone(),
        Request::builder()
            .uri("/health")
            .body(Body::empty())
            .expect("health request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header_text(&headers, "content-type").as_deref(),
        Some("application/json")
    );
    assert_eq!(body, r#"{"status":"ok"}"#);

    for path in ["/v1/models", "/models"] {
        let (status, _, body) = oneshot(
            app.clone(),
            Request::builder()
                .uri(path)
                .body(Body::empty())
                .expect("models request"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let value: Value = serde_json::from_str(&body).expect("models JSON");
        assert_eq!(value, json!({"data": [{"id": "relay-model"}]}));
    }

    let (status, _, body) = oneshot(
        app.clone(),
        Request::builder()
            .method("POST")
            .uri("/health")
            .body(Body::empty())
            .expect("wrong method request"),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    error_code(&body, "method_not_allowed");

    let (status, _, body) = oneshot(
        app.clone(),
        Request::builder()
            .uri("/nope")
            .body(Body::empty())
            .expect("not found request"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    error_code(&body, "not_found");

    let (status, _, body) = oneshot(
        app,
        Request::builder()
            .uri("/v1/chat/completions")
            .body(Body::empty())
            .expect("chat wrong method request"),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(error_code(&body, "method_not_allowed"), "Use POST");
}

#[tokio::test]
async fn docs_and_openapi_are_embedded() {
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(
        "http://127.0.0.1:1",
        &directory.path().join("quota.json"),
    ));
    let app = build_app(state);

    let (status, headers, body) = oneshot(
        app.clone(),
        Request::builder()
            .uri("/docs")
            .body(Body::empty())
            .expect("docs request"),
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(header_text(&headers, "location").as_deref(), Some("/docs/"));
    assert!(body.is_empty());

    let (status, headers, body) = oneshot(
        app.clone(),
        Request::builder()
            .uri("/docs/")
            .body(Body::empty())
            .expect("docs html request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(header_text(&headers, "content-type")
        .as_deref()
        .is_some_and(|value| value.starts_with("text/html")));
    assert!(body.contains("SwaggerUIBundle"));
    assert!(body.contains("openapi.json"));

    let (status, headers, body) = oneshot(
        app.clone(),
        Request::builder()
            .uri("/openapi.json")
            .body(Body::empty())
            .expect("openapi request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(header_text(&headers, "content-type")
        .as_deref()
        .is_some_and(|value| value.starts_with("application/json")));
    let spec: Value = serde_json::from_str(&body).expect("OpenAPI JSON");
    assert_eq!(spec["openapi"], "3.0.3");

    let error_schema = &spec["components"]["schemas"]["Error"]["properties"]["error"];
    let required = error_schema["required"].as_array().expect("Error required");
    assert!(required.contains(&Value::String("code".to_owned())));
    assert!(required.contains(&Value::String("message".to_owned())));
    assert!(error_schema["properties"]["code"].is_object());
    assert_eq!(
        spec["components"]["schemas"]["Error"]["example"]["error"]["code"],
        "quota_exceeded"
    );

    let chat = &spec["paths"]["/v1/chat/completions"]["post"];
    let description = chat["description"].as_str().expect("chat description");
    assert!(description.contains("UTC"));
    assert!(description.contains("Server-Sent Events"));
    assert!(chat["responses"]["400"].is_object());
    assert!(chat["responses"]["200"]["content"]
        .get("text/event-stream")
        .is_some());
    let stream_description = spec["components"]["schemas"]["ChatRequest"]["properties"]["stream"]
        ["description"]
        .as_str()
        .expect("stream description");
    assert!(stream_description.contains("Server-Sent Events"));

    let (status, _, body) = oneshot(
        app,
        Request::builder()
            .uri("/docs/unknown")
            .body(Body::empty())
            .expect("unknown docs request"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    error_code(&body, "not_found");
}

#[tokio::test]
async fn chat_requires_a_non_blank_bearer_device_id() {
    let (mock, upstream) = spawn_mock(success_json_response(1, 1)).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    for authorization in [
        None,
        Some("Bearer    "),
        Some("Basic device-1"),
        Some("Bearer"),
    ] {
        let (status, _, body) = oneshot(
            app.clone(),
            chat_request("/v1/chat/completions", authorization, &payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
        error_code(&body, "unauthorized");
    }

    let (status, _, body) = oneshot(
        app,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("missing auth request"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    error_code(&body, "unauthorized");

    assert_eq!(
        mock.call_count(),
        0,
        "unauthenticated calls are not forwarded"
    );
    assert_eq!(
        state.store.usage("device", &current_day_utc()),
        DeviceUsage::default()
    );
}

#[tokio::test]
async fn chat_overrides_model_forwards_fields_and_counts_json_usage() {
    let usage_body = json!({
        "id": "cmpl-1",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}}],
        "usage": {"prompt_tokens": 12, "completion_tokens": 3, "total_tokens": 15}
    })
    .to_string();
    let (mock, upstream) = spawn_mock(MockResponse::Json {
        status: 200,
        content_type: "application/json; charset=utf-8".to_owned(),
        body: usage_body.clone(),
    })
    .await;
    let directory = tempfile::tempdir().expect("temp dir");
    let quota_file = directory.path().join("quota.json");
    let state = AppState::new(test_config(&upstream, &quota_file));
    let app = build_app(state.clone());
    let payload = json!({
        "model": "client-model",
        "messages": [{"role": "user", "content": "Hello"}],
        "stream": false,
        "temperature": 0.5,
        "extra": {"nested": [1, 2, 3]}
    });

    let (status, headers, body) = oneshot(
        app,
        chat_request(
            "/v1/chat/completions",
            Some("Bearer   device-a  "),
            &payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, usage_body);
    assert_eq!(
        header_text(&headers, "content-type").as_deref(),
        Some("application/json; charset=utf-8")
    );

    let captured = mock.captured();
    assert_eq!(captured.len(), 1);
    assert_eq!(
        captured[0].authorization.as_deref(),
        Some("Bearer upstream-key")
    );
    assert_eq!(
        captured[0].content_type.as_deref(),
        Some("application/json")
    );
    assert_eq!(captured[0].body["model"], "relay-model");
    assert_eq!(captured[0].body["messages"], payload["messages"]);
    assert_eq!(captured[0].body["stream"], false);
    assert_eq!(captured[0].body["temperature"], 0.5);
    assert_eq!(captured[0].body["extra"], payload["extra"]);

    let day = current_day_utc();
    assert_eq!(
        state.store.usage("device-a", &day),
        DeviceUsage {
            requests: 1,
            tokens: 15
        }
    );
    let stored: Value = serde_json::from_str(&fs::read_to_string(&quota_file).expect("quota file"))
        .expect("quota JSON");
    assert_eq!(stored["days"][day.as_str()]["device-a"]["requests"], 1);
    assert_eq!(stored["days"][day.as_str()]["device-a"]["tokens"], 15);
}

#[tokio::test]
async fn chat_root_alias_and_missing_model_are_supported() {
    let (mock, upstream) = spawn_mock(success_json_response(2, 3)).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    let (status, _, _) = oneshot(
        app,
        chat_request("/chat/completions", Some("Bearer alias-device"), &payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let captured = mock.captured();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].body["model"], "relay-model");
    assert_eq!(
        state.store.usage("alias-device", &current_day_utc()),
        DeviceUsage {
            requests: 1,
            tokens: 5
        }
    );
}

#[tokio::test]
async fn malformed_json_is_rejected_with_invalid_payload() {
    let (mock, upstream) = spawn_mock(success_json_response(1, 1)).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());

    for body in ["{ not json", "", "[1, 2, 3]", "\"text\""] {
        let request = Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, "Bearer device-1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .expect("malformed request");
        let (status, _, response_body) = oneshot(app.clone(), request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "body: {body:?}");
        assert_eq!(
            error_code(&response_body, "invalid_payload"),
            "The request body is not valid."
        );
    }

    assert_eq!(mock.call_count(), 0);
    assert_eq!(
        state.store.usage("device-1", &current_day_utc()),
        DeviceUsage::default()
    );
}

#[tokio::test]
async fn upstream_http_errors_are_forwarded_verbatim_and_not_counted() {
    let upstream_body = r#"{"error":{"message":"upstream rate limit","type":"rate_limit"}}"#;
    let (mock, upstream) = spawn_mock(MockResponse::Json {
        status: 429,
        content_type: "application/json".to_owned(),
        body: upstream_body.to_owned(),
    })
    .await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    let (status, headers, body) = oneshot(
        app,
        chat_request("/v1/chat/completions", Some("Bearer device-1"), &payload),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body, upstream_body);
    assert_eq!(
        header_text(&headers, "content-type").as_deref(),
        Some("application/json")
    );
    assert_eq!(mock.call_count(), 1);
    assert_eq!(
        state.store.usage("device-1", &current_day_utc()),
        DeviceUsage::default()
    );
}

#[tokio::test]
async fn upstream_network_errors_return_502_upstream_failed() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("reserve closed port");
    let address = listener.local_addr().expect("closed port address");
    drop(listener);

    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(
        &format!("http://{address}"),
        &directory.path().join("quota.json"),
    ));
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    let (status, _, body) = oneshot(
        app,
        chat_request("/v1/chat/completions", Some("Bearer device-1"), &payload),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    error_code(&body, "upstream_failed");
    assert_eq!(
        state.store.usage("device-1", &current_day_utc()),
        DeviceUsage::default()
    );
}

#[tokio::test]
async fn request_quota_is_checked_before_forwarding() {
    let (mock, upstream) = spawn_mock(success_json_response(5, 5)).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let mut config = test_config(&upstream, &directory.path().join("quota.json"));
    config.free_daily_requests = 2;
    let state = AppState::new(config);
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    for _ in 0..2 {
        let (status, _, _) = oneshot(
            app.clone(),
            chat_request(
                "/v1/chat/completions",
                Some("Bearer quota-device"),
                &payload,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(mock.call_count(), 2);
    assert_eq!(
        state.store.usage("quota-device", &current_day_utc()),
        DeviceUsage {
            requests: 2,
            tokens: 20
        }
    );

    let (status, _, body) = oneshot(
        app,
        chat_request(
            "/v1/chat/completions",
            Some("Bearer quota-device"),
            &payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        error_code(&body, "quota_exceeded"),
        "Daily free limit reached (2 requests). It resets at midnight UTC."
    );
    assert_eq!(mock.call_count(), 2, "denied calls are not forwarded");
}

#[tokio::test]
async fn token_quota_is_checked_before_forwarding() {
    let (mock, upstream) = spawn_mock(success_json_response(6, 5)).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let mut config = test_config(&upstream, &directory.path().join("quota.json"));
    config.free_daily_tokens = 10;
    let state = AppState::new(config);
    let app = build_app(state.clone());
    let payload = json!({"messages": [{"role": "user", "content": "hi"}]});

    let (status, _, _) = oneshot(
        app.clone(),
        chat_request(
            "/v1/chat/completions",
            Some("Bearer token-device"),
            &payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        state.store.usage("token-device", &current_day_utc()),
        DeviceUsage {
            requests: 1,
            tokens: 11
        }
    );

    let (status, _, body) = oneshot(
        app,
        chat_request(
            "/v1/chat/completions",
            Some("Bearer token-device"),
            &payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        error_code(&body, "quota_exceeded"),
        "Daily free token budget reached (10 tokens). It resets at midnight UTC."
    );
    assert_eq!(mock.call_count(), 1);
}

#[tokio::test]
async fn streaming_sse_is_passed_through_and_usage_is_counted_from_chunks() {
    let chunks = vec![
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n".to_owned(),
        "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n".to_owned(),
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":4}}\n\n"
            .to_owned(),
        "data: [DONE]\n\n".to_owned(),
    ];
    let expected_body = chunks.concat();
    let (mock, upstream) = spawn_mock(MockResponse::Sse { chunks }).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());
    let payload = json!({
        "model": "client-model",
        "stream": true,
        "messages": [{"role": "user", "content": "hi"}]
    });

    let (status, headers, body) = oneshot(
        app,
        chat_request(
            "/v1/chat/completions",
            Some("Bearer stream-device"),
            &payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, expected_body);
    assert!(header_text(&headers, "content-type")
        .as_deref()
        .is_some_and(|value| value.starts_with("text/event-stream")));
    assert_eq!(
        header_text(&headers, "cache-control").as_deref(),
        Some("no-cache")
    );
    assert_eq!(
        header_text(&headers, "x-accel-buffering").as_deref(),
        Some("no")
    );

    let captured = mock.captured();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].body["model"], "relay-model");
    assert_eq!(captured[0].body["stream"], true);
    assert_eq!(captured[0].body["messages"], payload["messages"]);

    assert_eq!(
        state.store.usage("stream-device", &current_day_utc()),
        DeviceUsage {
            requests: 1,
            tokens: 14
        }
    );
}

#[tokio::test]
async fn upstream_sse_content_type_streams_without_request_stream_flag() {
    let chunks = vec![
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":7}}\n\n"
            .to_owned(),
        "data: [DONE]\n\n".to_owned(),
    ];
    let expected_body = chunks.concat();
    let (mock, upstream) = spawn_mock(MockResponse::Sse { chunks }).await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let app = build_app(state.clone());
    let payload = json!({"stream": false, "messages": []});

    let (status, headers, body) = oneshot(
        app,
        chat_request("/v1/chat/completions", Some("Bearer sse-device"), &payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, expected_body);
    assert!(header_text(&headers, "content-type")
        .as_deref()
        .is_some_and(|value| value.starts_with("text/event-stream")));
    assert_eq!(mock.call_count(), 1);
    assert_eq!(
        state.store.usage("sse-device", &current_day_utc()),
        DeviceUsage {
            requests: 1,
            tokens: 10
        }
    );
}

#[tokio::test]
async fn client_receives_sse_chunks_before_upstream_finishes() {
    let release = Arc::new(Notify::new());
    let first = "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n".to_owned();
    let rest =
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n"
            .to_owned();
    let (mock, upstream) = spawn_mock(MockResponse::GatedSse {
        first: first.clone(),
        rest: rest.clone(),
        release: Arc::clone(&release),
    })
    .await;
    let directory = tempfile::tempdir().expect("temp dir");
    let state = AppState::new(test_config(&upstream, &directory.path().join("quota.json")));
    let relay_base = spawn_relay(state.clone()).await;
    let client = reqwest::Client::new();
    let payload = json!({
        "model": "client-model",
        "stream": true,
        "messages": [{"role": "user", "content": "hi"}]
    });

    let mut response = client
        .post(format!("{relay_base}/v1/chat/completions"))
        .header(header::AUTHORIZATION, "Bearer streaming-device")
        .header(header::CONTENT_TYPE, "application/json")
        .body(payload.to_string())
        .send()
        .await
        .expect("relay response");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream")));

    // The mock upstream will not send the rest until `release` is notified, so
    // receiving this chunk proves the relay forwarded it instead of buffering.
    let first_chunk = tokio::time::timeout(Duration::from_secs(3), response.chunk())
        .await
        .expect("first chunk arrives before the upstream finishes")
        .expect("first chunk result")
        .expect("first chunk exists");
    assert!(String::from_utf8_lossy(&first_chunk).contains("Hel"));
    release.notify_one();

    let mut received = first_chunk.to_vec();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(3), response.chunk())
            .await
            .expect("next chunk arrives")
            .expect("next chunk result");
        match next {
            Some(chunk) => received.extend_from_slice(&chunk),
            None => break,
        }
    }
    assert_eq!(
        String::from_utf8(received).expect("UTF-8 stream"),
        format!("{first}{rest}")
    );
    assert_eq!(
        state.store.usage("streaming-device", &current_day_utc()),
        DeviceUsage {
            requests: 1,
            tokens: 9
        }
    );
    assert_eq!(mock.call_count(), 1);
}

#[test]
fn the_binary_refuses_to_start_without_required_environment() {
    let binary = env!("CARGO_BIN_EXE_lecturo-relay");
    let output = std::process::Command::new(binary)
        .env_clear()
        .output()
        .expect("run relay binary");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Missing required environment variable UPSTREAM_BASE_URL"),
        "stderr: {stderr}"
    );

    let output = std::process::Command::new(binary)
        .env_clear()
        .env("UPSTREAM_BASE_URL", "https://api.example.com/v1")
        .output()
        .expect("run relay binary");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Missing required environment variable UPSTREAM_API_KEY"),
        "stderr: {stderr}"
    );
}
