//! Provider catalogue, picker order, defaults, and base URLs.
//!
//! Pinned by `spec/fixtures/providers.json`.

/// The provider a fresh installation starts on.
pub const DEFAULT_PROVIDER: &str = "deepseek";

/// The canonical picker order.
pub const PROVIDER_ORDER: &[&str] = &[
    "openai",
    "kimi",
    "openrouter",
    "deepseek",
    "anthropic",
    "lecturo",
    "copilot",
];

/// Lecturo Cloud's base URL is deployment/user configuration, never a fixture
/// constant.
pub const LECTURO_PROVIDER_ID: &str = "lecturo";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    pub label: &'static str,
    pub default_base_url: Option<&'static str>,
    pub default_model: &'static str,
    pub requires_key: bool,
    pub supported: bool,
    pub anthropic: bool,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "openai",
        label: "OpenAI",
        default_base_url: Some("https://api.openai.com/v1"),
        default_model: "gpt-4o-mini",
        requires_key: true,
        supported: true,
        anthropic: false,
    },
    Provider {
        id: "kimi",
        label: "Kimi",
        default_base_url: Some("https://api.moonshot.ai/v1"),
        default_model: "moonshot-v1-8k",
        requires_key: true,
        supported: true,
        anthropic: false,
    },
    Provider {
        id: "openrouter",
        label: "OpenRouter",
        default_base_url: Some("https://openrouter.ai/api/v1"),
        default_model: "openai/gpt-4o-mini",
        requires_key: true,
        supported: true,
        anthropic: false,
    },
    Provider {
        id: "deepseek",
        label: "DeepSeek",
        default_base_url: Some("https://api.deepseek.com"),
        default_model: "deepseek-chat",
        requires_key: true,
        supported: true,
        anthropic: false,
    },
    Provider {
        id: "anthropic",
        label: "Anthropic Claude",
        default_base_url: Some("https://api.anthropic.com"),
        default_model: "claude-sonnet-4-5",
        requires_key: true,
        supported: true,
        anthropic: true,
    },
    Provider {
        id: "lecturo",
        label: "Lecturo Cloud",
        default_base_url: None,
        default_model: "lecturo-cloud",
        requires_key: false,
        supported: true,
        anthropic: false,
    },
    Provider {
        id: "copilot",
        label: "GitHub Copilot",
        default_base_url: Some(""),
        default_model: "",
        requires_key: false,
        supported: false,
        anthropic: false,
    },
];

/// Find a provider by its canonical id.
pub fn find_provider(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

/// The default provider entry.
pub fn default_provider() -> &'static Provider {
    find_provider(DEFAULT_PROVIDER).expect("the canonical default provider is in the catalogue")
}

/// The catalogue in canonical picker order.
pub fn providers_in_order() -> Vec<&'static Provider> {
    PROVIDER_ORDER
        .iter()
        .filter_map(|id| find_provider(id))
        .collect()
}

/// The effective base URL for `provider`.
///
/// Lecturo Cloud has no fixture URL: it comes from deployment configuration or
/// user settings. Every other provider uses its catalogue URL, which may be an
/// empty string for a stub provider.
pub fn effective_base_url<'a>(
    provider: &Provider,
    lecturo_base_url: Option<&'a str>,
) -> Option<&'a str> {
    if provider.id == LECTURO_PROVIDER_ID {
        lecturo_base_url
    } else {
        provider.default_base_url
    }
}

/// Convenience lookup by provider id, resolving the Lecturo Cloud URL from
/// `lecturo_base_url`.
pub fn base_url<'a>(provider_id: &str, lecturo_base_url: Option<&'a str>) -> Option<&'a str> {
    find_provider(provider_id).and_then(|provider| effective_base_url(provider, lecturo_base_url))
}
