//! Provider-aware chat client for the desktop app.
//!
//! `HttpChatClient` is the OpenAI-compatible client the vertical slice, the UI
//! and the existing tests use: `ChatClient::complete` keeps that wire shape
//! and `new()` still works unchanged. Native Anthropic support, provider
//! selection, streaming and model listing are additive because `ChatRequest`
//! carries no provider id:
//!
//! - [`HttpChatClient::complete_for_provider`] routes a request by the provider
//!   id the chat service already knows (`lecturo_domain::find_provider`):
//!   OpenAI-compatible for `openai`/`kimi`/`openrouter`/`deepseek`/`lecturo`,
//!   native Messages API for `anthropic`.
//! - [`AnthropicChatClient`] implements the native Messages API as a
//!   `ChatClient`.
//! - [`client_for`] / [`HttpChatClient::for_provider`] build the right
//!   `Arc<dyn ChatClient>` for a provider id, and [`streaming_client_for`]
//!   does the same for [`StreamingChatClient`].
//! - [`HttpChatClient::complete_streaming`],
//!   [`HttpChatClient::complete_for_provider_streaming`] and the
//!   `AnthropicChatClient` equivalents stream SSE deltas; the callback sees
//!   every fragment as it arrives and the returned [`ChatReply`] carries the
//!   full trimmed text plus usage when the stream reported it.
//! - [`fetch_models`] lists a provider's models for Settings.
//!
//! `ChatClient` and `ChatRequest` live in `ports` and are unchanged. Wiring
//! the chat service to call `complete_for_provider(provider_id, ..)` (or to
//! pick a client through `client_for`) is the integration step that turns on
//! native Anthropic support; until then `ChatClient::complete` stays the
//! OpenAI-compatible default the slice expects.

#[path = "llm/mod.rs"]
pub mod llm;

use std::sync::Arc;

use anyhow::Result;

use crate::ports::{ChatClient, ChatReply, ChatRequest};
use llm::{anthropic, openai, wire};

pub use llm::{
    client_for, fetch_models, fetch_models_with, parse_provider_error, streaming_client_for,
    AnthropicChatClient, ChatOptions, ProviderError, ProviderFamily, StreamingChatClient,
};

/// The OpenAI-compatible chat client (also the default `ChatClient` path).
pub struct HttpChatClient {
    client: reqwest::blocking::Client,
}

impl HttpChatClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: wire::build_http_client()?,
        })
    }

    /// The blocking client for a catalogue provider: OpenAI-compatible for
    /// `openai`, `kimi`, `openrouter`, `deepseek` and `lecturo`; the native
    /// Messages API for `anthropic`.
    pub fn for_provider(provider_id: &str) -> Result<Arc<dyn ChatClient>> {
        client_for(provider_id)
    }

    /// Completes `request` using the wire family of `provider_id`.
    pub fn complete_for_provider(
        &self,
        provider_id: &str,
        request: &ChatRequest,
    ) -> Result<ChatReply> {
        self.complete_for_provider_with(provider_id, request, &ChatOptions::default())
    }

    /// Completes `request` for `provider_id` with explicit generation options.
    pub fn complete_for_provider_with(
        &self,
        provider_id: &str,
        request: &ChatRequest,
        options: &ChatOptions,
    ) -> Result<ChatReply> {
        match llm::family_for(provider_id)? {
            ProviderFamily::OpenAiCompatible => openai::complete(&self.client, request, options),
            ProviderFamily::Anthropic => anthropic::complete(&self.client, request, options),
        }
    }

    /// Streams `request` using the wire family of `provider_id`.
    pub fn complete_for_provider_streaming(
        &self,
        provider_id: &str,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        self.complete_for_provider_streaming_with(
            provider_id,
            request,
            &ChatOptions::default(),
            on_delta,
        )
    }

    /// Streams `request` for `provider_id` with explicit generation options.
    pub fn complete_for_provider_streaming_with(
        &self,
        provider_id: &str,
        request: &ChatRequest,
        options: &ChatOptions,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        match llm::family_for(provider_id)? {
            ProviderFamily::OpenAiCompatible => {
                openai::complete_streaming(&self.client, request, options, on_delta, None)
            }
            ProviderFamily::Anthropic => {
                anthropic::complete_streaming(&self.client, request, options, on_delta, None)
            }
        }
    }

    /// An OpenAI-compatible blocking completion with explicit options.
    pub fn complete_with(&self, request: &ChatRequest, options: &ChatOptions) -> Result<ChatReply> {
        openai::complete(&self.client, request, options)
    }

    /// An OpenAI-compatible streaming completion with explicit options.
    pub fn complete_streaming_with(
        &self,
        request: &ChatRequest,
        options: &ChatOptions,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        openai::complete_streaming(&self.client, request, options, on_delta, None)
    }

    /// An OpenAI-compatible streaming completion with a cancellation flag.
    pub fn complete_streaming_with_cancel(
        &self,
        request: &ChatRequest,
        options: &ChatOptions,
        on_delta: &mut dyn FnMut(&str),
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<ChatReply> {
        openai::complete_streaming(&self.client, request, options, on_delta, cancel)
    }

    /// An OpenAI-compatible streaming completion with default options.
    pub fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        self.complete_streaming_with(request, &ChatOptions::default(), on_delta)
    }

    /// Lists a provider's models with the family's endpoint and headers.
    pub fn fetch_models(
        &self,
        provider_id: &str,
        base_url: &str,
        api_key: &str,
    ) -> Result<Vec<String>> {
        fetch_models_with(&self.client, provider_id, base_url, api_key)
    }
}

impl Default for HttpChatClient {
    fn default() -> Self {
        Self::new().expect("building the HTTP client")
    }
}

impl ChatClient for HttpChatClient {
    /// The OpenAI-compatible default the slice and UI call today.
    fn complete(&self, request: &ChatRequest) -> Result<ChatReply> {
        self.complete_with(request, &ChatOptions::default())
    }
}

impl StreamingChatClient for HttpChatClient {
    fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        HttpChatClient::complete_streaming(self, request, on_delta)
    }

    fn complete_streaming_cancellable(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<ChatReply> {
        HttpChatClient::complete_streaming_with_cancel(
            self,
            request,
            &ChatOptions::default(),
            on_delta,
            cancel,
        )
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use lecturo_domain::MessageRole;
    use serde_json::{json, Value};

    use super::*;
    use crate::chat_client::llm::test_support::{MockResponse, MockServer, TempImage};
    use crate::ports::ChatTurn;

    fn turn(role: MessageRole, is_summary: bool, text: &str) -> ChatTurn {
        ChatTurn {
            role,
            text: text.to_owned(),
            is_summary,
        }
    }

    fn sample_request(base_url: &str, model: &str) -> ChatRequest {
        ChatRequest {
            base_url: base_url.to_owned(),
            model: model.to_owned(),
            api_key: "sk-test".into(),
            system_prompt: "Answer about the excerpt.".into(),
            history: vec![turn(MessageRole::User, false, "Hello")],
            image_path: None,
        }
    }

    fn error_text(error: anyhow::Error) -> String {
        format!("{error:#}")
    }

    #[test]
    fn complete_keeps_openai_shape_image_parts_and_summary_role() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"choices":[{"message":{"role":"assistant","content":"pong"}}],"usage":{"prompt_tokens":21,"completion_tokens":7}}"#,
        ));
        let image_bytes = b"fake-png-bytes";
        let image_file = TempImage::new("png", image_bytes);
        let request = ChatRequest {
            base_url: server.base_url().to_owned(),
            model: "gpt-4o-mini".into(),
            api_key: "sk-slice".into(),
            system_prompt: "Answer about the excerpt.".into(),
            history: vec![
                turn(MessageRole::Assistant, true, "Summary of earlier turns."),
                turn(MessageRole::User, false, "old question"),
                turn(MessageRole::Assistant, false, "old answer"),
                turn(MessageRole::User, false, "what is this?"),
            ],
            image_path: Some(image_file.path()),
        };
        let client = HttpChatClient::new().expect("client");
        let reply = client.complete(&request).expect("complete");
        assert_eq!(reply.text, "pong");
        assert_eq!(reply.prompt_tokens, Some(21));
        assert_eq!(reply.completion_tokens, Some(7));

        let requests = server.finish();
        let captured = &requests[0];
        assert_eq!(captured.method, "POST");
        assert_eq!(captured.path, "/chat/completions");
        assert_eq!(captured.header("authorization"), Some("Bearer sk-slice"));
        assert!(captured
            .header("content-type")
            .is_some_and(|value| value.contains("application/json")));
        let body = captured.json();
        assert_eq!(body["model"], json!("gpt-4o-mini"));
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(
            messages[0],
            json!({"role": "system", "content": "Answer about the excerpt."})
        );
        assert_eq!(
            messages[1],
            json!({"role": "assistant", "content": "Summary of earlier turns."})
        );
        assert_eq!(
            messages[2],
            json!({"role": "user", "content": "old question"})
        );
        assert_eq!(
            messages[4],
            json!({
                "role": "user",
                "content": [
                    {"type": "text", "text": "what is this?"},
                    {
                        "type": "image_url",
                        "image_url": {
                            "url": format!(
                                "data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(image_bytes)
                            ),
                        },
                    },
                ]
            })
        );
        assert!(body.get("stream").is_none());
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
    }

    #[test]
    fn complete_with_sends_temperature_and_max_tokens() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"choices":[{"message":{"content":"ok"}}]}"#,
        ));
        let request = sample_request(server.base_url(), "gpt-4o-mini");
        let client = HttpChatClient::new().expect("client");
        let options = ChatOptions::default()
            .with_temperature(0.2)
            .with_max_tokens(1024);
        let reply = client.complete_with(&request, &options).expect("complete");
        assert_eq!(reply.text, "ok");
        let requests = server.finish();
        let body = requests[0].json();
        assert_eq!(body["temperature"], json!(0.2));
        assert_eq!(body["max_tokens"], json!(1024));
        assert!(body.get("stream").is_none());
    }

    #[test]
    fn lecturo_uses_the_device_id_as_bearer_and_omits_blank_auth() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"choices":[{"message":{"content":"ok"}}]}"#,
        ));
        let mut request = sample_request(server.base_url(), "lecturo-cloud");
        request.api_key = "device-42".into();
        let client = HttpChatClient::new().expect("client");
        client
            .complete_for_provider("lecturo", &request)
            .expect("complete");
        let requests = server.finish();
        assert_eq!(requests[0].path, "/chat/completions");
        assert_eq!(
            requests[0].header("authorization"),
            Some("Bearer device-42")
        );

        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"choices":[{"message":{"content":"ok"}}]}"#,
        ));
        request.base_url = server.base_url().to_owned();
        request.api_key = "   ".into();
        client
            .complete_for_provider("lecturo", &request)
            .expect("complete");
        let requests = server.finish();
        assert_eq!(requests[0].header("authorization"), None);
    }

    #[test]
    fn complete_for_provider_routes_anthropic_to_native_messages_api() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"content":[{"type":"thinking","thinking":"hidden"},{"type":"text","text":"Part one. "},{"type":"text","text":"Part two."}],"usage":{"input_tokens":20,"output_tokens":5}}"#,
        ));
        let request = ChatRequest {
            base_url: format!("{}/v1", server.base_url()),
            model: "claude-sonnet-4-5".into(),
            api_key: "sk-ant".into(),
            system_prompt: "Answer about the excerpt.".into(),
            history: vec![
                turn(MessageRole::User, false, "Hello"),
                turn(MessageRole::Assistant, false, "Hi"),
                turn(MessageRole::User, false, "Explain."),
            ],
            image_path: None,
        };
        let client = HttpChatClient::new().expect("client");
        let reply = client
            .complete_for_provider("anthropic", &request)
            .expect("complete");
        assert_eq!(reply.text, "Part one. Part two.");
        assert_eq!(reply.prompt_tokens, Some(20));
        assert_eq!(reply.completion_tokens, Some(5));

        let requests = server.finish();
        let captured = &requests[0];
        assert_eq!(captured.method, "POST");
        assert_eq!(captured.path, "/v1/messages");
        assert_eq!(captured.header("x-api-key"), Some("sk-ant"));
        assert_eq!(captured.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(captured.header("authorization"), None);
        let body = captured.json();
        assert_eq!(body["model"], json!("claude-sonnet-4-5"));
        assert_eq!(body["max_tokens"], json!(4096));
        assert_eq!(body["system"], json!("Answer about the excerpt."));
        assert_eq!(
            body["messages"],
            json!([
                {"role": "user", "content": "Hello"},
                {"role": "assistant", "content": "Hi"},
                {"role": "user", "content": "Explain."},
            ])
        );
        assert!(body.get("stream").is_none());
    }

    #[test]
    fn streaming_openai_reports_deltas_and_usage_across_chunk_boundaries() {
        let parts = [
            ": keep-alive\n\ndata: {\"choices\":[{\"delta\":{\"con",
            "tent\":\"Hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
            "data: not-json\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":3}}\n\n",
            "data: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n",
        ];
        let server = MockServer::start(MockResponse::sse(&parts));
        let request = sample_request(server.base_url(), "gpt-4o-mini");
        let client = streaming_client_for("openai").expect("client");
        let mut deltas = Vec::new();
        let reply = client
            .complete_streaming(&request, &mut |delta| deltas.push(delta.to_owned()))
            .expect("stream");
        assert_eq!(deltas, vec!["Hel".to_owned(), "lo".to_owned()]);
        assert_eq!(reply.text, "Hello");
        assert_eq!(reply.prompt_tokens, Some(11));
        assert_eq!(reply.completion_tokens, Some(3));

        let requests = server.finish();
        let captured = &requests[0];
        assert_eq!(captured.path, "/chat/completions");
        assert_eq!(captured.header("accept"), Some("text/event-stream"));
        assert_eq!(captured.header("authorization"), Some("Bearer sk-test"));
        let body = captured.json();
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["model"], json!("gpt-4o-mini"));
        assert_eq!(
            body["messages"][1],
            json!({"role": "user", "content": "Hello"})
        );
    }

    #[test]
    fn streaming_anthropic_reports_text_deltas_and_usage() {
        let parts = [
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"usage\":{\"input_tokens\":25}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\nevent: ping\ndata: {\"type\":\"ping\"}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" world\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":12}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
        ];
        let server = MockServer::start(MockResponse::sse(&parts));
        let request = sample_request(server.base_url(), "claude-sonnet-4-5");
        let client = HttpChatClient::new().expect("client");
        let mut deltas: Vec<String> = Vec::new();
        let reply = client
            .complete_for_provider_streaming("anthropic", &request, &mut |delta| {
                deltas.push(delta.to_owned());
            })
            .expect("stream");
        assert_eq!(deltas, vec!["Hello".to_owned(), " world".to_owned()]);
        assert_eq!(reply.text, "Hello world");
        assert_eq!(reply.prompt_tokens, Some(25));
        assert_eq!(reply.completion_tokens, Some(12));

        let requests = server.finish();
        let captured = &requests[0];
        assert_eq!(captured.path, "/v1/messages");
        assert_eq!(captured.header("x-api-key"), Some("sk-test"));
        assert_eq!(captured.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(captured.header("accept"), Some("text/event-stream"));
        let body = captured.json();
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["model"], json!("claude-sonnet-4-5"));
        assert_eq!(body["max_tokens"], json!(4096));
        assert_eq!(body["system"], json!("Answer about the excerpt."));
        assert_eq!(body["messages"][0]["role"], json!("user"));
    }

    #[test]
    fn anthropic_streaming_error_event_is_reported() {
        let parts = [
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":25}}}\n\n",
            "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n",
        ];
        let server = MockServer::start(MockResponse::sse(&parts));
        let request = sample_request(server.base_url(), "claude-sonnet-4-5");
        let client = streaming_client_for("anthropic").expect("client");
        let mut deltas = Vec::new();
        let error = client
            .complete_streaming(&request, &mut |delta| deltas.push(delta.to_owned()))
            .expect_err("stream error");
        let message = error_text(error);
        assert!(message.contains("Overloaded"), "{message}");
        assert!(message.contains("reported an error"), "{message}");
        assert!(deltas.is_empty());
        let _ = server.finish();
    }

    #[test]
    fn http_errors_use_structured_provider_messages_for_both_families() {
        let server = MockServer::start(MockResponse::json(
            401,
            r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","code":"invalid_api_key"}}"#,
        ));
        let request = sample_request(server.base_url(), "gpt-4o-mini");
        let client = HttpChatClient::new().expect("client");
        let error = client.complete(&request).expect_err("unauthorized");
        let message = error_text(error);
        assert_eq!(
            message,
            "The provider answered HTTP 401: Incorrect API key provided"
        );
        let _ = server.finish();

        let server = MockServer::start(MockResponse::json(
            400,
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"max_tokens: Field required"}}"#,
        ));
        let request = sample_request(server.base_url(), "claude-sonnet-4-5");
        let error = client
            .complete_for_provider("anthropic", &request)
            .expect_err("bad request");
        let message = error_text(error);
        assert_eq!(
            message,
            "The provider answered HTTP 400: max_tokens: Field required"
        );
        let _ = server.finish();
    }

    #[test]
    fn factories_choose_the_family_and_reject_unsupported_providers() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"content":[{"type":"text","text":"from anthropic"}]}"#,
        ));
        let request = sample_request(server.base_url(), "claude-sonnet-4-5");
        let client = client_for("anthropic").expect("client");
        let reply = client.complete(&request).expect("complete");
        assert_eq!(reply.text, "from anthropic");
        let requests = server.finish();
        assert_eq!(requests[0].path, "/v1/messages");

        let stubbed = client_for("copilot").err().expect("copilot is stubbed");
        assert!(
            stubbed.to_string().contains("no callable chat API"),
            "{stubbed:#}"
        );
        let unknown = client_for("mystery").err().expect("unknown provider");
        assert!(
            unknown.to_string().contains("Unknown provider 'mystery'"),
            "{unknown:#}"
        );
        let streaming_stubbed = streaming_client_for("copilot")
            .err()
            .expect("copilot is stubbed");
        assert!(
            streaming_stubbed
                .to_string()
                .contains("no callable chat API"),
            "{streaming_stubbed:#}"
        );
    }

    #[test]
    fn streaming_falls_back_to_a_json_body_when_the_upstream_ignores_stream() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"choices":[{"message":{"content":"complete answer"}}],"usage":{"prompt_tokens":4,"completion_tokens":2}}"#,
        ));
        let request = sample_request(server.base_url(), "gpt-4o-mini");
        let client = HttpChatClient::new().expect("client");
        let mut deltas = Vec::new();
        let reply = client
            .complete_streaming(&request, &mut |delta| deltas.push(delta.to_owned()))
            .expect("stream");
        assert_eq!(deltas, vec!["complete answer".to_owned()]);
        assert_eq!(reply.text, "complete answer");
        assert_eq!(reply.prompt_tokens, Some(4));
        assert_eq!(reply.completion_tokens, Some(2));
        let requests = server.finish();
        let body: Value = requests[0].json();
        assert_eq!(body["stream"], json!(true));
    }
}
