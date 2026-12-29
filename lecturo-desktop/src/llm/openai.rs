//! OpenAI-compatible chat-completions wire shape.
//!
//! OpenAI, Kimi, OpenRouter, DeepSeek and the Lecturo Cloud relay share this
//! client: the system prompt is the first message, history keeps its provider
//! roles, an image context rides on the latest user turn as a data-URL content
//! part, and bearer auth is sent when a key (or the Lecturo device id) is
//! present. Streaming reads SSE `data:` chunks until `[DONE]`.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::ports::{ChatReply, ChatRequest};

use super::sse::{read_sse, SseStep};
use super::wire::{
    embedded_error, finish_stream_reply, http_status_error, insert_temperature_and_stream,
    last_user_index, openai_chat_url, provider_role, request_image, stream_error, token_count,
    ChatOptions, LoadedImage,
};

/// Builds the `/chat/completions` request body.
pub(crate) fn build_body(
    request: &ChatRequest,
    image: Option<&LoadedImage>,
    options: &ChatOptions,
    stream: bool,
) -> Value {
    let mut messages = Vec::with_capacity(request.history.len() + 1);
    messages.push(json!({
        "role": "system",
        "content": request.system_prompt,
    }));
    let attach_at = last_user_index(&request.history);
    for (index, turn) in request.history.iter().enumerate() {
        let role = provider_role(turn);
        let content = match image {
            Some(image) if Some(index) == attach_at => json!([
                {"type": "text", "text": turn.text},
                {"type": "image_url", "image_url": {"url": image.data_url()}},
            ]),
            _ => json!(turn.text),
        };
        messages.push(json!({"role": role, "content": content}));
    }

    let mut body = Map::new();
    body.insert("model".to_owned(), json!(request.model));
    body.insert("messages".to_owned(), Value::Array(messages));
    if let Some(max_tokens) = options.max_tokens.filter(|value| *value > 0) {
        body.insert("max_tokens".to_owned(), json!(max_tokens));
    }
    insert_temperature_and_stream(&mut body, options, stream);
    Value::Object(body)
}

fn post(
    client: &reqwest::blocking::Client,
    request: &ChatRequest,
    body: &Value,
    stream: bool,
) -> Result<reqwest::blocking::Response> {
    let url = openai_chat_url(&request.base_url)?;
    let mut call = client.post(&url).json(body);
    if stream {
        call = call.header(reqwest::header::ACCEPT, "text/event-stream");
    }
    let key = request.api_key.trim();
    if !key.is_empty() {
        call = call.bearer_auth(key);
    }
    call.send().with_context(|| format!("calling {url}"))
}

/// Parses a complete `/chat/completions` response.
pub(crate) fn parse_response(value: &Value) -> Result<ChatReply> {
    if let Some(error) = embedded_error(value) {
        return Err(error);
    }
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/choices/0/text").and_then(Value::as_str))
        .ok_or_else(|| anyhow!("The provider response had no message content."))?;
    let text = content.trim().to_owned();
    if text.is_empty() {
        bail!("The provider returned an empty reply.");
    }
    Ok(ChatReply {
        text,
        prompt_tokens: token_count(value.pointer("/usage/prompt_tokens")),
        completion_tokens: token_count(value.pointer("/usage/completion_tokens")),
    })
}

/// Sends a blocking `/chat/completions` request.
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

/// Sends a streaming `/chat/completions` request and calls `on_delta` for every
/// content fragment as it arrives.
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
        if data == "[DONE]" {
            return Ok(SseStep::Stop);
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return Ok(SseStep::Continue);
        };
        if let Some(error) = embedded_error(&value) {
            return Err(error);
        }
        if event.event == "error" {
            return Err(stream_error(&value));
        }
        if let Some(usage) = value.get("usage").filter(|usage| usage.is_object()) {
            if let Some(count) = token_count(usage.get("prompt_tokens")) {
                prompt_tokens = Some(count);
            }
            if let Some(count) = token_count(usage.get("completion_tokens")) {
                completion_tokens = Some(count);
            }
        }
        if let Some(choices) = value.get("choices").and_then(Value::as_array) {
            for choice in choices {
                let delta = choice
                    .get("delta")
                    .and_then(|delta| delta.get("content"))
                    .and_then(Value::as_str)
                    .or_else(|| choice.pointer("/message/content").and_then(Value::as_str));
                if let Some(delta) = delta.filter(|delta| !delta.is_empty()) {
                    text.push_str(delta);
                    on_delta(delta);
                }
            }
        }
        Ok(SseStep::Continue)
    })?;

    finish_stream_reply(text, prompt_tokens, completion_tokens)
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
            base_url: "http://host/v1".into(),
            model: "gpt-4o-mini".into(),
            api_key: "sk-key".into(),
            system_prompt: "Answer about the excerpt.".into(),
            history,
            image_path: None,
        }
    }

    #[test]
    fn body_maps_summary_roles_and_attaches_the_image_to_the_last_user_turn() {
        let image = LoadedImage {
            media_type: "image/png",
            base64: "QUJD".into(),
        };
        let request = sample_request(vec![
            turn(MessageRole::Assistant, true, "Summary of earlier turns."),
            turn(MessageRole::User, false, "old question"),
            turn(MessageRole::Assistant, false, "old answer"),
            turn(MessageRole::User, false, "what is this?"),
        ]);
        let body = build_body(&request, Some(&image), &ChatOptions::default(), false);
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 5);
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
            messages[3],
            json!({"role": "assistant", "content": "old answer"})
        );
        assert_eq!(
            messages[4],
            json!({
                "role": "user",
                "content": [
                    {"type": "text", "text": "what is this?"},
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,QUJD"}},
                ]
            })
        );
        assert!(body.get("stream").is_none());
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
    }

    #[test]
    fn body_carries_temperature_max_tokens_and_stream_when_asked() {
        let request = sample_request(vec![turn(MessageRole::User, false, "hi")]);
        let options = ChatOptions::default()
            .with_temperature(0.2)
            .with_max_tokens(512);
        let body = build_body(&request, None, &options, true);
        assert_eq!(body["temperature"], json!(0.2));
        assert_eq!(body["max_tokens"], json!(512));
        assert_eq!(body["stream"], json!(true));
        assert_eq!(
            body["messages"][1],
            json!({"role": "user", "content": "hi"})
        );

        let zero = build_body(
            &request,
            None,
            &ChatOptions::default().with_max_tokens(0),
            false,
        );
        assert!(zero.get("max_tokens").is_none());
    }

    #[test]
    fn response_parsing_reads_content_and_usage_and_reports_errors() {
        let reply = parse_response(&json!({
            "choices": [{"message": {"role": "assistant", "content": "  pong  "}}],
            "usage": {"prompt_tokens": 21, "completion_tokens": 7}
        }))
        .expect("reply");
        assert_eq!(reply.text, "pong");
        assert_eq!(reply.prompt_tokens, Some(21));
        assert_eq!(reply.completion_tokens, Some(7));

        let legacy =
            parse_response(&json!({"choices": [{"text": "legacy"}]})).expect("legacy reply");
        assert_eq!(legacy.text, "legacy");
        assert_eq!(legacy.prompt_tokens, None);

        let empty = parse_response(&json!({"choices": [{"message": {"content": "   "}}]}))
            .expect_err("empty");
        assert!(empty.to_string().contains("empty reply"), "{empty:#}");
        let missing = parse_response(&json!({"choices": []})).expect_err("missing");
        assert!(
            missing.to_string().contains("no message content"),
            "{missing:#}"
        );
        let embedded =
            parse_response(&json!({"error": {"message": "quota exhausted"}})).expect_err("error");
        assert!(
            embedded.to_string().contains("quota exhausted"),
            "{embedded:#}"
        );
    }
}
