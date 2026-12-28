//! Per-provider vision defaults and per-model overrides.
//!
//! Pinned by `spec/fixtures/vision.json`.

use std::collections::HashMap;

pub const OPENAI_PREFIXES: &[&str] = &["gpt-4o", "gpt-4.1", "gpt-5"];
pub const ANTHROPIC_PREFIXES: &[&str] = &["claude-3", "claude-sonnet-4", "claude-opus-4"];
pub const KIMI_PREFIXES: &[&str] = &["kimi-k2"];

/// Stored overrides keyed by the exact `"{provider}/{model}"` string.
pub type VisionOverrides = HashMap<String, bool>;

fn any_prefix(model: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| model.starts_with(prefix))
}

fn openai_vision(model: &str) -> bool {
    any_prefix(model, OPENAI_PREFIXES)
}

fn anthropic_vision(model: &str) -> bool {
    any_prefix(model, ANTHROPIC_PREFIXES)
}

fn kimi_vision(model: &str) -> bool {
    if any_prefix(model, KIMI_PREFIXES) {
        return true;
    }
    model.starts_with("moonshot-v1-") && model.contains("vision")
}

/// The provider rule alone, ignoring stored overrides. `model` must already be
/// trimmed and lowercased.
fn provider_default(provider: &str, model: &str) -> bool {
    match provider {
        "openai" => openai_vision(model),
        "anthropic" => anthropic_vision(model),
        "kimi" => kimi_vision(model),
        "openrouter" => {
            let remainder = model
                .split_once('/')
                .map(|(_, remainder)| remainder)
                .unwrap_or(model);
            openai_vision(remainder) || anthropic_vision(remainder) || kimi_vision(remainder)
        }
        // Lecturo Cloud always accepts images, whatever model id is behind it.
        "lecturo" => true,
        _ => false,
    }
}

/// Whether `provider` / `model` is vision-capable.
///
/// A stored override for the exact `"{provider}/{model}"` key wins in both
/// directions. Otherwise the model id is trimmed and lowercased before the
/// provider rule is applied.
pub fn supports_vision(provider: &str, model: &str, overrides: &VisionOverrides) -> bool {
    let key = format!("{provider}/{model}");
    if let Some(override_value) = overrides.get(&key) {
        return *override_value;
    }

    let normalized_provider = provider.trim().to_lowercase();
    let normalized_model = model.trim().to_lowercase();
    provider_default(&normalized_provider, &normalized_model)
}
