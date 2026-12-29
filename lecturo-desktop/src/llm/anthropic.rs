//! Anthropic's native Messages API wire shape.
//!
//! The system prompt is a top-level `system` field, every call carries
//! `max_tokens` and `anthropic-version: 2023-06-01` with `x-api-key` auth,
//! replies are text content blocks, and an image context is a base64 `image`
//! block on the latest user turn. Streaming reads the Messages SSE events
//! (`message_start`, `content_block_delta`, `message_delta`, `message_stop`,
//! `error`). This module also owns the public [`super::AnthropicChatClient`]
//! type's implementation (re-exported by `llm` and `chat_client`).

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::ports::{ChatClient, ChatReply, ChatRequest};

use super::sse::{read_sse, SseStep};
use super::wire::{
    anthropic_messages_url, build_http_client, embedded_error, finish_stream_reply,
    http_status_error, insert_temperature_and_stream, last_user_index, provider_role,
    request_image, stream_error, token_count, ChatOptions, LoadedImage, ANTHROPIC_VERSION,
    DEFAULT_ANTHROPIC_MAX_TOKENS,
};

/// Builds the `/v1/messages` request body.
pub(crate) fn build_body(
    request: &ChatRequest,
    image: Option<&LoadedImage>,
    options: &ChatOptions,
    stream: bool,
) -> Value {
    let mut messages = Vec::with_capacity(request.history.len());
    let attach_at = last_user_index(&request.history);
    for (index, turn) in request.history.iter().enumerate() {
        let role = provider_role(turn);
        let content = match image {
            Some(image) if Some(index) == attach_at => json!([
                {
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": image.media_type,
                        "data": image.base64,
                    },
                },
                {"type": "text", "text": turn.text},
            ]),
            _ => json!(turn.text),
        };
        messages.push(json!({"role": role, "content": content}));
    }

    let max_tokens = options
        .max_tokens
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_ANTHROPIC_MAX_TOKENS);
    let mut body = Map::new();
    body.insert("model".to_owned(), json!(request.model));
    body.insert("max_tokens".to_owned(), json!(max_tokens));
    body.insert("system".to_owned(), json!(request.system_prompt));
    body.insert("messages".to_owned(), Value::Array(messages));
    insert_temperature_and_stream(&mut body, options, stream);
    Value::Object(body)
}

fn post(
    client: &reqwest::blocking::Client,
    request: &ChatRequest,
    body: &Value,
    stream: bool,
) -> Result<reqwest::blocking::Response> {
    let url = anthropic_messages_url(&request.base_url)?;
    let mut call = client
        .post(&url)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(body);
    if stream {
        call = call.header(reqwest::header::ACCEPT, "text/event-stream");
    }
    let key = request.api_key.trim();
    if !key.is_empty() {
        call = call.header("x-api-key", key);
    }
    call.send().with_context(|| format!("calling {url}"))
}

/// Parses a complete `/v1/messages` response, joining every text block.
pub(crate) fn parse_response(value: &Value) -> Result<ChatReply> {
    if let Some(error) = embedded_error(value) {
        return Err(error);
    }
    let blocks = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("The provider response had no content."))?;
    let mut text = String::new();
    let mut found_text = false;
    for block in blocks {
        if block.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(piece) = block.get("text").and_then(Value::as_str) {
                found_text = true;
                text.push_str(piece);
            }
        }
    }
    if !found_text {
        bail!("The provider response had no text content.");
    }
    let text = text.trim().to_owned();
    if text.is_empty() {
        bail!("The provider returned an empty reply.");
    }
    Ok(ChatReply {
        text,
        prompt_tokens: token_count(value.pointer("/usage/input_tokens")),
        completion_tokens: token_count(value.pointer("/usage/output_tokens")),
    })
}

/// Sends a blocking `/v1/messages` request.
pub(crate) fn complete(
    client: &reqwest::blocking::Client,
    request: &ChatRequest,
    options: &ChatOptions,
) -> Result<ChatReply> {
    let image = request_image(request)?;
    let body = build_body(request, image.as_ref(), options, false);
    let response = post(client, request, &body, false)?;
    let status = response.status();
    let text = response.text().context("reading the provider response")?;
    if !status.is_success() {
        return Err(http_status_error(status, &text));
    }
    let value: Value =
        serde_json::from_str(&text).context("parsing the provider response as JSON")?;
    parse_response(&value)
}

/// Sends a streaming `/v1/messages` request and calls `on_delta` for every text
/// delta as it arrives.
pub(crate) fn complete_streaming(
    client: &reqwest::blocking::Client,
    request: &ChatRequest,
    options: &ChatOptions,
    on_delta: &mut dyn FnMut(&str),
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<ChatReply> {
    let image = request_image(request)?;
    let body = build_body(request, image.as_ref(), options, true);
    let mut response = post(client, request, &body, true)?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().context("reading the provider response")?;
        return Err(http_status_error(status, &text));
    }

    // Some proxies ignore `stream` and answer with a complete JSON body.
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if content_type.contains("application/json") {
        let text = response.text().context("reading the provider response")?;
        let value: Value =
            serde_json::from_str(&text).context("parsing the provider response as JSON")?;
        let reply = parse_response(&value)?;
        on_delta(&reply.text);
        return Ok(reply);
    }

    let mut text = String::new();
    let mut prompt_tokens = None;
    let mut completion_tokens = None;
    read_sse(&mut response, &mut |event| {
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            anyhow::bail!("Stopped.");
        }
        let data = event.data.trim();
        if data.is_empty() {
            return Ok(SseStep::Continue);
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return Ok(SseStep::Continue);
        };
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if event.event == "error" || kind == "error" {
            return Err(stream_error(&value));
        }
        match kind {
            "message_start" => {
                if let Some(count) = token_count(value.pointer("/message/usage/input_tokens")) {
                    prompt_tokens = Some(count);
                }
            }
            "content_block_start" => {
                if value.pointer("/content_block/type").and_then(Value::as_str) == Some("text") {
                    if let Some(piece) = value
                        .pointer("/content_block/text")
                        .and_then(Value::as_str)
                        .filter(|piece| !piece.is_empty())
                    {
                        text.push_str(piece);
                        on_delta(piece);
                    }
                }
            }
            "content_block_delta" => {
                if let Some(piece) = value
                    .pointer("/delta/text")
                    .and_then(Value::as_str)
                    .filter(|piece| !piece.is_empty())
                {
                    text.push_str(piece);
                    on_delta(piece);
                }
            }
            "message_delta" => {
                if let Some(count) = token_count(value.pointer("/usage/output_tokens")) {
                    completion_tokens = Some(count);
                }
                if let Some(count) = token_count(value.pointer("/usage/input_tokens")) {
                    prompt_tokens = Some(count);
                }
            }
            "message_stop" => return Ok(SseStep::Stop),
            _ => {}
        }
        Ok(SseStep::Continue)
    })?;

    finish_stream_reply(text, prompt_tokens, completion_tokens)
}

/// The native Anthropic Messages API client.
pub struct AnthropicChatClient {
    client: reqwest::blocking::Client,
}

impl AnthropicChatClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: build_http_client()?,
        })
    }

    /// A blocking completion with explicit generation options.
    pub fn complete_with(&self, request: &ChatRequest, options: &ChatOptions) -> Result<ChatReply> {
        complete(&self.client, request, options)
    }

    /// A streaming completion with explicit generation options.
    pub fn complete_streaming_with(
        &self,
        request: &ChatRequest,
        options: &ChatOptions,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        complete_streaming(&self.client, request, options, on_delta, None)
    }

    /// Streaming completion that stops at the next chunk when `cancel` is set.
    pub fn complete_streaming_with_cancel(
        &self,
        request: &ChatRequest,
        options: &ChatOptions,
        on_delta: &mut dyn FnMut(&str),
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<ChatReply> {
        complete_streaming(&self.client, request, options, on_delta, cancel)
    }

    /// A streaming completion with default options.
    pub fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        self.complete_streaming_with(request, &ChatOptions::default(), on_delta)
    }

    /// Lists Anthropic's models through its native `/v1/models` endpoint.
    pub fn fetch_models(&self, base_url: &str, api_key: &str) -> Result<Vec<String>> {
        super::models::fetch_models_with(&self.client, "anthropic", base_url, api_key)
    }
}

impl Default for AnthropicChatClient {
    fn default() -> Self {
        Self::new().expect("building the HTTP client")
    }
}

impl ChatClient for AnthropicChatClient {
    fn complete(&self, request: &ChatRequest) -> Result<ChatReply> {
        self.complete_with(request, &ChatOptions::default())
    }
}

impl super::StreamingChatClient for AnthropicChatClient {
    fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply> {
        AnthropicChatClient::complete_streaming(self, request, on_delta)
    }

    fn complete_streaming_cancellable(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<ChatReply> {
        AnthropicChatClient::complete_streaming_with_cancel(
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
    use lecturo_domain::MessageRole;
    use serde_json::json;

    use super::*;
    use crate::ports::ChatTurn;

    fn turn(role: MessageRole, is_summary: bool, text: &str) -> ChatTurn {
        ChatTurn {
            role,
            text: text.to_owned(),
            is_summary,
        }
    }

    fn sample_request(history: Vec<ChatTurn>) -> ChatRequest {
        ChatRequest {
            base_url: "http://host".into(),
            model: "claude-sonnet-4-5".into(),
            api_key: "sk-ant".into(),
            system_prompt: "System prompt.".into(),
            history,
            image_path: None,
        }
    }

    #[test]
    fn body_uses_top_level_system_required_max_tokens_and_image_blocks() {
        let image = LoadedImage {
            media_type: "image/jpeg",
            base64: "QUJD".into(),
        };
        let request = sample_request(vec![
            turn(MessageRole::Assistant, true, "Summary of earlier turns."),
            turn(MessageRole::User, false, "what is this?"),
            turn(MessageRole::Assistant, false, "a diagram"),
        ]);
        let body = build_body(&request, Some(&image), &ChatOptions::default(), false);
        assert_eq!(body["model"], json!("claude-sonnet-4-5"));
        assert_eq!(body["max_tokens"], json!(4096));
        assert_eq!(body["system"], json!("System prompt."));
        assert!(body.get("stream").is_none());
        assert!(body.get("temperature").is_none());
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 3);
        assert_eq!(
            messages[0],
            json!({"role": "assistant", "content": "Summary of earlier turns."})
        );
        assert_eq!(
            messages[1],
            json!({
                "role": "user",
                "content": [
                    {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": "image/jpeg",
                            "data": "QUJD",
                        },
                    },
                    {"type": "text", "text": "what is this?"},
                ]
            })
        );
        assert_eq!(
            messages[2],
            json!({"role": "assistant", "content": "a diagram"})
        );
        assert!(
            !body.to_string().contains("\"role\":\"system\""),
            "system must be top-level: {body}"
        );
    }

    #[test]
    fn body_accepts_option_overrides_and_stream_flag() {
        let request = sample_request(vec![turn(MessageRole::User, false, "hi")]);
        let options = ChatOptions::default()
            .with_temperature(0.5)
            .with_max_tokens(2048);
        let body = build_body(&request, None, &options, true);
        assert_eq!(body["max_tokens"], json!(2048));
        assert_eq!(body["temperature"], json!(0.5));
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["messages"], json!([{"role": "user", "content": "hi"}]));
        let default = build_body(
            &request,
            None,
            &ChatOptions::default().with_max_tokens(0),
            false,
        );
        assert_eq!(default["max_tokens"], json!(4096));
    }

    #[test]
    fn response_parsing_joins_text_blocks_and_reads_usage() {
        let reply = parse_response(&json!({
            "content": [
                {"type": "thinking", "thinking": "hidden"},
                {"type": "text", "text": "Part one. "},
                {"type": "text", "text": "Part two."}
            ],
            "usage": {"input_tokens": 20, "output_tokens": 5}
        }))
        .expect("reply");
        assert_eq!(reply.text, "Part one. Part two.");
        assert_eq!(reply.prompt_tokens, Some(20));
        assert_eq!(reply.completion_tokens, Some(5));

        let no_usage = parse_response(&json!({"content": [{"type": "text", "text": "Done."}]}))
            .expect("reply");
        assert_eq!(no_usage.text, "Done.");
        assert_eq!(no_usage.prompt_tokens, None);
        assert_eq!(no_usage.completion_tokens, None);

        let no_text =
            parse_response(&json!({"content": [{"type": "thinking", "thinking": "..."}]}))
                .expect_err("no text");
        assert!(
            no_text.to_string().contains("no text content"),
            "{no_text:#}"
        );
        let empty_content = parse_response(&json!({"content": []})).expect_err("empty");
        assert!(
            empty_content.to_string().contains("no text content"),
            "{empty_content:#}"
        );
        let embedded = parse_response(&json!({
            "type": "error",
            "error": {"type": "overloaded_error", "message": "Overloaded"}
        }))
        .expect_err("error");
        assert!(embedded.to_string().contains("Overloaded"), "{embedded:#}");
    }
}
