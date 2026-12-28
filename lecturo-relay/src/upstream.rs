//! Pass-through to the one model behind the relay.
//!
//! The relay authenticates devices, replaces whatever model the app asked for
//! with its own, and leaves everything else — history, images, prompts —
//! exactly as the app wrote it. Nothing but the token counts is ever read out
//! of the exchange.

use std::time::Duration;

use reqwest::Client;
use serde_json::Value;

use crate::config::RelayConfig;

pub struct Upstream {
    client: Client,
    chat_url: String,
    api_key: String,
}

impl Upstream {
    pub fn new(config: &RelayConfig) -> Self {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            chat_url: format!("{}/chat/completions", config.upstream_base_url),
            api_key: config.upstream_api_key.clone(),
        }
    }

    pub fn chat_url(&self) -> &str {
        &self.chat_url
    }

    pub async fn send(&self, body: Vec<u8>) -> Result<reqwest::Response, reqwest::Error> {
        self.client
            .post(&self.chat_url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", self.api_key),
            )
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
    }
}

/// The request body was not a JSON object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPayload;

/// Parse a chat request, overwrite `model` with the relay's configured model,
/// and preserve every other field. Returns the JSON to forward and whether the
/// caller asked for a stream.
pub fn prepare_upstream_request(
    raw_body: &[u8],
    model: &str,
) -> Result<(Vec<u8>, bool), InvalidPayload> {
    let mut value: Value = serde_json::from_slice(raw_body).map_err(|_| InvalidPayload)?;
    let Some(object) = value.as_object_mut() else {
        return Err(InvalidPayload);
    };
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    object.insert("model".to_owned(), Value::String(model.to_owned()));
    let body = serde_json::to_vec(&value).map_err(|_| InvalidPayload)?;
    Ok((body, stream))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_is_overwritten_and_every_other_field_is_preserved() {
        let original = br#"{
            "model": "client-model",
            "messages": [{"role": "user", "content": "Hello"}],
            "stream": true,
            "temperature": 0.5,
            "extra": {"nested": [1, 2, 3]}
        }"#;
        let (body, stream) =
            prepare_upstream_request(original, "relay-model").expect("valid request");
        assert!(stream);
        let forwarded: Value = serde_json::from_slice(&body).expect("forwarded JSON");
        assert_eq!(forwarded["model"], "relay-model");
        assert_eq!(
            forwarded["messages"],
            serde_json::json!([{"role": "user", "content": "Hello"}])
        );
        assert_eq!(forwarded["stream"], true);
        assert_eq!(forwarded["temperature"], 0.5);
        assert_eq!(forwarded["extra"], serde_json::json!({"nested": [1, 2, 3]}));
    }

    #[test]
    fn a_missing_model_and_stream_default_to_the_configured_model_and_false() {
        let (body, stream) =
            prepare_upstream_request(br#"{"messages":[]}"#, "relay-model").expect("valid request");
        assert!(!stream);
        let forwarded: Value = serde_json::from_slice(&body).expect("forwarded JSON");
        assert_eq!(forwarded["model"], "relay-model");
        assert_eq!(forwarded["messages"], serde_json::json!([]));
    }

    #[test]
    fn malformed_or_non_object_json_is_rejected() {
        assert!(prepare_upstream_request(b"{ not json", "model").is_err());
        assert!(prepare_upstream_request(b"", "model").is_err());
        assert!(prepare_upstream_request(b"[1, 2, 3]", "model").is_err());
        assert!(prepare_upstream_request(b"\"text\"", "model").is_err());
        assert!(prepare_upstream_request(b"null", "model").is_err());
    }
}
