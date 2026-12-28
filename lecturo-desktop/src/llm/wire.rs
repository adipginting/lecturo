//! Shared wire helpers for the chat provider families.
//!
//! The shared provider catalogue decides the family: `openai`, `kimi`,
//! `openrouter`, `deepseek` and `lecturo` speak the OpenAI chat-completions
//! shape, and `anthropic` uses its native Messages API. Endpoints, image
//! encoding, role mapping, generation options and provider-error extraction
//! live here so both clients agree.

use std::fmt;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use serde_json::{json, Map, Value};

use crate::ports::{ChatReply, ChatRequest, ChatTurn};

/// The Anthropic Messages API version header every request must carry.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// The reply cap Anthropic requires on every call, matching the C# client.
pub const DEFAULT_ANTHROPIC_MAX_TOKENS: u32 = 4096;

/// The two wire shapes the providers speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderFamily {
    OpenAiCompatible,
    Anthropic,
}

/// The family a catalogue provider speaks.
pub fn family_of(provider: &lecturo_domain::Provider) -> ProviderFamily {
    if provider.anthropic {
        ProviderFamily::Anthropic
    } else {
        ProviderFamily::OpenAiCompatible
    }
}

/// Resolves a catalogue provider id to its wire family.
pub fn family_for(provider_id: &str) -> Result<ProviderFamily> {
    let provider = lecturo_domain::find_provider(provider_id)
        .ok_or_else(|| anyhow!("Unknown provider '{provider_id}'."))?;
    if !provider.supported {
        bail!("{} has no callable chat API.", provider.label);
    }
    Ok(family_of(provider))
}

/// Optional generation settings; `None` keeps the provider's own default.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChatOptions {
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
}

impl ChatOptions {
    pub fn with_temperature(mut self, temperature: f64) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = Some(max_tokens);
        self
    }
}

pub(crate) fn build_http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(120))
        .build()
        .context("building HTTP client")
}

fn normalized_base_url(base_url: &str) -> Result<&str> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        bail!("The provider base URL is empty.");
    }
    Ok(base)
}

/// The OpenAI-compatible chat-completions endpoint for `base_url`.
pub fn openai_chat_url(base_url: &str) -> Result<String> {
    Ok(format!(
        "{}/chat/completions",
        normalized_base_url(base_url)?
    ))
}

/// The OpenAI-compatible model-listing endpoint for `base_url`.
pub fn openai_models_url(base_url: &str) -> Result<String> {
    Ok(format!("{}/models", normalized_base_url(base_url)?))
}

fn anthropic_v1_url(base_url: &str, path: &str) -> Result<String> {
    let base = normalized_base_url(base_url)?;
    if base.to_ascii_lowercase().ends_with("/v1") {
        Ok(format!("{base}/{path}"))
    } else {
        Ok(format!("{base}/v1/{path}"))
    }
}

/// The Anthropic Messages endpoint for `base_url`, tolerating a base that
/// already ends in `/v1`.
pub fn anthropic_messages_url(base_url: &str) -> Result<String> {
    anthropic_v1_url(base_url, "messages")
}

/// The Anthropic model-listing endpoint for `base_url`, tolerating a base that
/// already ends in `/v1`.
pub fn anthropic_models_url(base_url: &str) -> Result<String> {
    anthropic_v1_url(base_url, "models")
}

/// The role a provider is told about. Summaries are assistant turns; the
/// shared crate already maps `MessageRole` that way, and the explicit flag
/// keeps that true if the role enum grows a summary variant.
pub(crate) fn provider_role(turn: &ChatTurn) -> &'static str {
    if turn.is_summary {
        "assistant"
    } else {
        turn.role.provider_role().as_str()
    }
}

/// Index of the latest user turn, where an image rides. `None` when there is
/// no user turn, so an image is never attached to a model turn.
pub(crate) fn last_user_index(history: &[ChatTurn]) -> Option<usize> {
    history
        .iter()
        .rposition(|turn| provider_role(turn) == "user")
}

/// An image read once and encoded for the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedImage {
    pub media_type: &'static str,
    pub base64: String,
}

impl LoadedImage {
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.media_type, self.base64)
    }
}

/// Reads an image context file and base64-encodes it. JPEG and WebP keep their
/// media type; everything else is treated as PNG, as in the C# client.
pub fn load_image(path: &str) -> Result<LoadedImage> {
    let path = path.trim();
    let bytes =
        fs::read(Path::new(path)).with_context(|| format!("reading image context {path}"))?;
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let media_type = match extension.as_deref() {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    Ok(LoadedImage {
        media_type,
        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// The request's image, or `None` when no non-blank path is attached.
pub(crate) fn request_image(request: &ChatRequest) -> Result<Option<LoadedImage>> {
    request
        .image_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(load_image)
        .transpose()
}

/// A provider's non-2xx answer, with its own message extracted when present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub status: u16,
    pub message: String,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "The provider answered HTTP {}: {}",
            self.status, self.message
        )
    }
}

impl std::error::Error for ProviderError {}

/// The message inside a JSON error envelope, when there is one. Handles both
/// OpenAI's and Anthropic's `error.message` shapes, a bare-string `error`, and
/// a top-level `message`.
pub fn error_message_from_value(value: &Value) -> Option<String> {
    let message = value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/error").and_then(Value::as_str))
        .or_else(|| value.get("message").and_then(Value::as_str))?;
    let message = message.trim();
    if message.is_empty() {
        None
    } else {
        Some(message.to_owned())
    }
}

fn fallback_error_text(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty response".to_owned()
    } else {
        trimmed.chars().take(300).collect()
    }
}

/// The human-readable message from a provider error body, falling back to
/// the trimmed body text.
pub fn error_message_from_body(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| error_message_from_value(&value))
        .unwrap_or_else(|| fallback_error_text(body))
}

/// Parses a non-2xx provider answer into a structured error.
pub fn parse_provider_error(status: u16, body: &str) -> ProviderError {
    ProviderError {
        status,
        message: error_message_from_body(body),
    }
}

pub(crate) fn http_status_error(status: reqwest::StatusCode, body: &str) -> anyhow::Error {
    anyhow::Error::new(parse_provider_error(status.as_u16(), body))
}

/// A provider-reported error carried inside a 200 payload or an SSE event.
pub(crate) fn embedded_error(value: &Value) -> Option<anyhow::Error> {
    error_message_from_value(value)
        .map(|message| anyhow!("The provider reported an error: {message}"))
}

/// Always returns an error for an SSE error event, even without a message.
pub(crate) fn stream_error(value: &Value) -> anyhow::Error {
    if let Some(error) = embedded_error(value) {
        return error;
    }
    let compact = value.to_string();
    let truncated: String = compact.chars().take(300).collect();
    anyhow!("The provider reported an error: {truncated}")
}

pub(crate) fn token_count(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|count| u32::try_from(count).ok())
}

pub(crate) fn insert_temperature_and_stream(
    body: &mut Map<String, Value>,
    options: &ChatOptions,
    stream: bool,
) {
    if let Some(temperature) = options.temperature {
        body.insert("temperature".to_owned(), json!(temperature));
    }
    if stream {
        body.insert("stream".to_owned(), json!(true));
    }
}

pub(crate) fn finish_stream_reply(
    text: String,
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
) -> Result<ChatReply> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        bail!("The provider returned an empty reply.");
    }
    Ok(ChatReply {
        text,
        prompt_tokens,
        completion_tokens,
    })
}

#[cfg(test)]
mod tests {
    use lecturo_domain::MessageRole;

    use super::*;
    use crate::chat_client::llm::test_support::TempImage;
    use crate::ports::ChatTurn;

    #[test]
    fn families_come_from_the_shared_catalogue() {
        for id in ["openai", "kimi", "openrouter", "deepseek", "lecturo"] {
            assert_eq!(
                family_for(id).expect("family"),
                ProviderFamily::OpenAiCompatible,
                "{id}"
            );
        }
        assert_eq!(
            family_for("anthropic").expect("family"),
            ProviderFamily::Anthropic
        );
        let unsupported = family_for("copilot").expect_err("copilot is stubbed");
        assert!(
            unsupported.to_string().contains("no callable chat API"),
            "{unsupported:#}"
        );
        let unknown = family_for("mystery").expect_err("unknown provider");
        assert!(
            unknown.to_string().contains("Unknown provider 'mystery'"),
            "{unknown:#}"
        );
    }

    #[test]
    fn endpoints_append_family_and_v1_suffixes() {
        assert_eq!(
            openai_chat_url("http://host/v1/").expect("url"),
            "http://host/v1/chat/completions"
        );
        assert_eq!(
            openai_models_url("http://host/v1").expect("url"),
            "http://host/v1/models"
        );
        assert_eq!(
            anthropic_messages_url("http://host").expect("url"),
            "http://host/v1/messages"
        );
        assert_eq!(
            anthropic_messages_url("http://host/v1/").expect("url"),
            "http://host/v1/messages"
        );
        assert_eq!(
            anthropic_models_url("http://host").expect("url"),
            "http://host/v1/models"
        );
        assert_eq!(
            anthropic_models_url("http://host/V1").expect("url"),
            "http://host/V1/models"
        );
        for empty in ["", "   ", "/"] {
            let error = openai_chat_url(empty).expect_err("empty base");
            assert!(error.to_string().contains("base URL is empty"), "{error:#}");
            let error = anthropic_messages_url(empty).expect_err("empty base");
            assert!(error.to_string().contains("base URL is empty"), "{error:#}");
        }
    }

    #[test]
    fn provider_errors_extract_structured_messages_and_fall_back_to_the_body() {
        let openai = parse_provider_error(
            401,
            r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","code":"invalid_api_key"}}"#,
        );
        assert_eq!(openai.status, 401);
        assert_eq!(openai.message, "Incorrect API key provided");
        assert_eq!(
            openai.to_string(),
            "The provider answered HTTP 401: Incorrect API key provided"
        );

        let anthropic = parse_provider_error(
            400,
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"max_tokens: Field required"}}"#,
        );
        assert_eq!(anthropic.message, "max_tokens: Field required");
        assert_eq!(
            parse_provider_error(500, r#"{"error":"upstream exploded"}"#).message,
            "upstream exploded"
        );
        assert_eq!(
            parse_provider_error(502, r#"{"message":"Bad gateway"}"#).message,
            "Bad gateway"
        );
        assert_eq!(parse_provider_error(500, "   ").message, "empty response");
        let long = "x".repeat(400);
        assert_eq!(
            parse_provider_error(500, &long).message.chars().count(),
            300
        );
        assert_eq!(
            error_message_from_value(&json!({"error": {"message": "  "}})),
            None
        );
    }

    #[test]
    fn images_are_encoded_with_their_extension_media_type() {
        let bytes = b"not really an image";
        let expected = base64::engine::general_purpose::STANDARD.encode(bytes);
        for (extension, media_type) in [
            ("png", "image/png"),
            ("jpg", "image/jpeg"),
            ("jpeg", "image/jpeg"),
            ("webp", "image/webp"),
        ] {
            let file = TempImage::new(extension, bytes);
            let image = load_image(&file.path()).expect("load image");
            assert_eq!(image.media_type, media_type);
            assert_eq!(image.base64, expected);
            assert_eq!(
                image.data_url(),
                format!("data:{media_type};base64,{expected}")
            );
        }
        let missing =
            load_image("/definitely/missing/lecturo-image.png").expect_err("missing image");
        assert!(
            missing.to_string().contains("reading image context"),
            "{missing:#}"
        );
    }

    #[test]
    fn summaries_are_assistant_turns_and_images_ride_on_the_last_user_turn() {
        let turn = |role, is_summary, text: &str| ChatTurn {
            role,
            text: text.to_owned(),
            is_summary,
        };
        let summary = turn(MessageRole::Assistant, true, "summary");
        assert_eq!(provider_role(&summary), "assistant");
        assert_eq!(
            provider_role(&turn(MessageRole::User, false, "question")),
            "user"
        );
        let history = vec![
            turn(MessageRole::User, false, "old"),
            turn(MessageRole::Assistant, false, "answer"),
            turn(MessageRole::Assistant, true, "summary"),
            turn(MessageRole::User, false, "new"),
            turn(MessageRole::Assistant, false, "tail"),
        ];
        assert_eq!(last_user_index(&history), Some(3));
        assert_eq!(last_user_index(&[]), None);
        assert_eq!(
            last_user_index(&[turn(MessageRole::Assistant, false, "only")]),
            None
        );
    }
}
