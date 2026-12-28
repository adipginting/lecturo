//! Model listing for both provider families.
//!
//! OpenAI-compatible providers answer `GET {base}/models` with bearer auth;
//! Anthropic answers `GET {base}/v1/models` with `x-api-key` and
//! `anthropic-version`. Both return model ids under `data[].id`.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

use super::wire::{
    anthropic_models_url, build_http_client, embedded_error, http_status_error, openai_models_url,
    ANTHROPIC_VERSION,
};

/// Lists a provider's models, building a short-lived HTTP client for the call.
pub fn fetch_models(provider_id: &str, base_url: &str, api_key: &str) -> Result<Vec<String>> {
    let client = build_http_client()?;
    fetch_models_with(&client, provider_id, base_url, api_key)
}

/// Lists a provider's models over an existing HTTP client.
pub fn fetch_models_with(
    client: &reqwest::blocking::Client,
    provider_id: &str,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>> {
    let provider = lecturo_domain::find_provider(provider_id)
        .ok_or_else(|| anyhow!("Unknown provider '{provider_id}'."))?;
    if !provider.supported {
        bail!("{} has no public model API.", provider.label);
    }

    let key = api_key.trim();
    let (url, call) = if provider.anthropic {
        let url = anthropic_models_url(base_url)?;
        let mut call = client
            .get(&url)
            .header("anthropic-version", ANTHROPIC_VERSION);
        if !key.is_empty() {
            call = call.header("x-api-key", key);
        }
        (url, call)
    } else {
        let url = openai_models_url(base_url)?;
        let mut call = client.get(&url);
        if !key.is_empty() {
            call = call.bearer_auth(key);
        }
        (url, call)
    };

    let response = call.send().with_context(|| format!("calling {url}"))?;
    let status = response.status();
    let text = response.text().context("reading the provider response")?;
    if !status.is_success() {
        return Err(http_status_error(status, &text));
    }
    parse_model_ids(&text)
}

/// Parses model ids out of a listing response's `data[].id` entries.
pub fn parse_model_ids(body: &str) -> Result<Vec<String>> {
    let value: Value =
        serde_json::from_str(body).context("parsing the provider response as JSON")?;
    let Some(data) = value.get("data").and_then(Value::as_array) else {
        if let Some(error) = embedded_error(&value) {
            return Err(error);
        }
        bail!("The provider's model list had no data.");
    };
    let mut ids = Vec::new();
    for entry in data {
        if let Some(id) = entry.get("id").and_then(Value::as_str) {
            if !id.trim().is_empty() {
                ids.push(id.to_owned());
            }
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_client::llm::test_support::{MockResponse, MockServer};

    #[test]
    fn parses_ids_from_both_listing_shapes_and_rejects_malformed_bodies() {
        let openai =
            parse_model_ids(r#"{"object":"list","data":[{"id":"gpt-4o-mini"},{"id":"gpt-4o"}]}"#)
                .expect("ids");
        assert_eq!(openai, vec!["gpt-4o-mini".to_owned(), "gpt-4o".to_owned()]);
        let anthropic = parse_model_ids(
            r#"{"data":[{"id":"claude-sonnet-4-5","type":"model"},{"id":"claude-opus-4-1","type":"model"}],"has_more":false}"#,
        )
        .expect("ids");
        assert_eq!(
            anthropic,
            vec!["claude-sonnet-4-5".to_owned(), "claude-opus-4-1".to_owned()]
        );
        let skipped =
            parse_model_ids(r#"{"data":[{"id":""},{"id":"  "},{"id":"good"},{"type":"model"}]}"#)
                .expect("ids");
        assert_eq!(skipped, vec!["good".to_owned()]);
        assert!(parse_model_ids(r#"{"data":[]}"#).expect("ids").is_empty());
        let error = parse_model_ids(r#"{"error":{"message":"bad key"}}"#).expect_err("error");
        assert!(error.to_string().contains("bad key"), "{error:#}");
        let malformed = parse_model_ids(r#"{"object":"list"}"#).expect_err("no data");
        assert!(
            malformed.to_string().contains("had no data"),
            "{malformed:#}"
        );
        let non_json = parse_model_ids("not json").expect_err("non json");
        assert!(
            non_json
                .to_string()
                .contains("parsing the provider response as JSON"),
            "{non_json:#}"
        );
    }

    #[test]
    fn fetch_models_uses_bearer_for_openai_compatible_and_anthropic_headers() {
        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"data":[{"id":"gpt-4o-mini"},{"id":"gpt-4o"}]}"#,
        ));
        let ids = fetch_models("openai", server.base_url(), "sk-openai").expect("models");
        assert_eq!(ids, vec!["gpt-4o-mini".to_owned(), "gpt-4o".to_owned()]);
        let requests = server.finish();
        let request = &requests[0];
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/models");
        assert_eq!(request.header("authorization"), Some("Bearer sk-openai"));
        assert_eq!(request.header("x-api-key"), None);

        let server = MockServer::start(MockResponse::json(
            200,
            r#"{"data":[{"id":"claude-sonnet-4-5","type":"model"},{"id":"claude-opus-4-1","type":"model"}],"has_more":false}"#,
        ));
        let client = crate::chat_client::HttpChatClient::new().expect("http client");
        let ids = client
            .fetch_models("anthropic", server.base_url(), "sk-ant")
            .expect("models");
        assert_eq!(
            ids,
            vec!["claude-sonnet-4-5".to_owned(), "claude-opus-4-1".to_owned()]
        );
        let requests = server.finish();
        let request = &requests[0];
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/v1/models");
        assert_eq!(request.header("x-api-key"), Some("sk-ant"));
        assert_eq!(request.header("anthropic-version"), Some(ANTHROPIC_VERSION));
        assert_eq!(request.header("authorization"), None);
    }

    #[test]
    fn fetch_models_reports_http_errors_and_refuses_stubbed_or_unknown_providers() {
        let server = MockServer::start(MockResponse::json(
            401,
            r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","code":"invalid_api_key"}}"#,
        ));
        let error = fetch_models("openai", server.base_url(), "sk-bad").expect_err("unauthorized");
        assert!(error.to_string().contains("HTTP 401"), "{error:#}");
        assert!(
            error.to_string().contains("Incorrect API key provided"),
            "{error:#}"
        );
        assert_eq!(server.finish().len(), 1);

        let stubbed = fetch_models("copilot", "http://127.0.0.1:1", "").expect_err("stubbed");
        assert!(
            stubbed.to_string().contains("no public model API"),
            "{stubbed:#}"
        );
        let unknown = fetch_models("mystery", "http://127.0.0.1:1", "").expect_err("unknown");
        assert!(
            unknown.to_string().contains("Unknown provider 'mystery'"),
            "{unknown:#}"
        );
        let blank = fetch_models("openai", "  ", "sk-key").expect_err("blank base");
        assert!(blank.to_string().contains("base URL is empty"), "{blank:#}");
    }
}
