//! Settings use cases: non-secret provider configuration and the anonymous
//! installation id. API keys go through the `SecretStore` port, never here.
//!
//! The scalar keys mirror what the C# app keeps in `AppSettings`: active
//! provider, per-provider base URL/model/context budget, device id, vision
//! overrides, the hand-set context threshold, the TeX typesetting toggle, the
//! Glass effects / Reduce transparency preference, and the
//! remote-library/marketplace connection strings.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use lecturo_domain::new_uuid_v7;

use crate::models::{
    AppSettings, ProviderConfig, DEFAULT_ZOTERO_BASE_URL, SETTING_ACTIVE_PROVIDER,
    SETTING_CALIBRE_URL, SETTING_CALIBRE_USERNAME, SETTING_CONTEXT_THRESHOLD, SETTING_DEVICE_ID,
    SETTING_GLASS_EFFECTS, SETTING_MARKETPLACE_URL, SETTING_TYPESET_FORMULAS,
    SETTING_VISION_OVERRIDES, SETTING_ZOTERO_BASE_URL, SETTING_ZOTERO_USER_ID,
};
use crate::ports::{SecretStore, SettingsStore};
use crate::secrets::api_key_name;

pub struct SettingsService {
    store: Arc<dyn SettingsStore>,
    secrets: Option<Arc<dyn SecretStore>>,
}

impl SettingsService {
    pub fn new(store: Arc<dyn SettingsStore>) -> Self {
        Self {
            store,
            secrets: None,
        }
    }

    /// Adds the OS secret store so API keys can be read and written through the
    /// same service that owns the rest of Settings.
    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Self {
        self.secrets = Some(secrets);
        self
    }

    /// Loads settings, generating and storing the installation device id on
    /// first use (UUIDv7, from the shared domain crate).
    pub fn load(&self) -> Result<AppSettings> {
        let active_provider = self
            .store
            .get_setting(SETTING_ACTIVE_PROVIDER)?
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| lecturo_domain::DEFAULT_PROVIDER.to_owned());

        let mut device_id = self
            .store
            .get_setting(SETTING_DEVICE_ID)?
            .unwrap_or_default();
        if device_id.trim().is_empty() {
            device_id = new_uuid_v7().to_string();
            self.store.set_setting(SETTING_DEVICE_ID, &device_id)?;
        }

        let vision_overrides = match self.store.get_setting(SETTING_VISION_OVERRIDES)? {
            Some(raw) if !raw.trim().is_empty() => {
                serde_json::from_str::<HashMap<String, bool>>(&raw).unwrap_or_default()
            }
            _ => HashMap::new(),
        };

        let context_threshold = parse_positive(self.store.get_setting(SETTING_CONTEXT_THRESHOLD)?);
        let typeset_formulas = parse_bool(self.store.get_setting(SETTING_TYPESET_FORMULAS)?, true);
        let glass_effects = parse_bool(self.store.get_setting(SETTING_GLASS_EFFECTS)?, true);
        let zotero_base_url = optional_value(self.store.get_setting(SETTING_ZOTERO_BASE_URL)?)
            .unwrap_or_else(|| DEFAULT_ZOTERO_BASE_URL.to_owned());

        let providers = self.store.list_provider_configs()?;
        Ok(AppSettings {
            active_provider,
            context_threshold,
            device_id,
            vision_overrides,
            typeset_formulas,
            glass_effects,
            calibre_url: optional_value(self.store.get_setting(SETTING_CALIBRE_URL)?),
            calibre_username: optional_value(self.store.get_setting(SETTING_CALIBRE_USERNAME)?),
            zotero_user_id: optional_value(self.store.get_setting(SETTING_ZOTERO_USER_ID)?),
            zotero_base_url,
            marketplace_url: optional_value(self.store.get_setting(SETTING_MARKETPLACE_URL)?),
            providers,
        })
    }

    /// Persists every non-secret field of `settings`, including each provider's
    /// base URL/model/context budget. Secrets are written through the API-key
    /// helpers instead.
    pub fn save(&self, settings: &AppSettings) -> Result<()> {
        self.set_active_provider(settings.active_provider.trim())?;
        if !settings.device_id.trim().is_empty() {
            self.store
                .set_setting(SETTING_DEVICE_ID, settings.device_id.trim())?;
        }
        self.set_context_threshold(settings.context_threshold)?;
        self.set_vision_overrides(&settings.vision_overrides)?;
        self.set_typeset_formulas(settings.typeset_formulas)?;
        self.set_glass_effects(settings.glass_effects)?;
        self.set_calibre_url(settings.calibre_url.as_deref())?;
        self.set_calibre_username(settings.calibre_username.as_deref())?;
        self.set_zotero_user_id(settings.zotero_user_id.as_deref())?;
        self.set_zotero_base_url(&settings.zotero_base_url)?;
        self.set_marketplace_url(settings.marketplace_url.as_deref())?;
        for config in &settings.providers {
            self.store.save_provider_config(config, None)?;
        }
        Ok(())
    }

    pub fn set_active_provider(&self, provider: &str) -> Result<()> {
        self.store.set_setting(SETTING_ACTIVE_PROVIDER, provider)
    }

    pub fn save_provider_config(
        &self,
        config: &ProviderConfig,
        credential_updated_at: Option<chrono::DateTime<Utc>>,
    ) -> Result<()> {
        self.store
            .save_provider_config(config, credential_updated_at)
    }

    pub fn provider_config(&self, provider: &str) -> Result<ProviderConfig> {
        Ok(self
            .store
            .get_provider_config(provider)?
            .unwrap_or_else(|| ProviderConfig::defaults(provider)))
    }

    pub fn set_vision_overrides(&self, overrides: &HashMap<String, bool>) -> Result<()> {
        let raw = serde_json::to_string(overrides).context("serialising vision overrides")?;
        self.store.set_setting(SETTING_VISION_OVERRIDES, &raw)
    }

    /// A positive reader threshold wins outright; `None` (or a non-positive
    /// value) means "ask the model", the C# app's default sentinel.
    pub fn set_context_threshold(&self, threshold: Option<i64>) -> Result<()> {
        let value = threshold
            .filter(|value| *value > 0)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "0".to_owned());
        self.store.set_setting(SETTING_CONTEXT_THRESHOLD, &value)
    }

    pub fn set_device_id(&self, device_id: &str) -> Result<()> {
        self.store.set_setting(SETTING_DEVICE_ID, device_id.trim())
    }

    pub fn set_typeset_formulas(&self, enabled: bool) -> Result<()> {
        self.store.set_setting(
            SETTING_TYPESET_FORMULAS,
            if enabled { "true" } else { "false" },
        )
    }

    /// Persists the Glass effects / Reduce transparency preference. In the Q22
    /// material decision, content surfaces are always opaque vellum sheets;
    /// this preference switches the chrome and dialogs between warm translucent
    /// leather/vellum and the fully opaque fallback.
    pub fn set_glass_effects(&self, enabled: bool) -> Result<()> {
        self.store.set_setting(
            SETTING_GLASS_EFFECTS,
            if enabled { "true" } else { "false" },
        )
    }

    pub fn set_calibre_url(&self, url: Option<&str>) -> Result<()> {
        self.write_optional(SETTING_CALIBRE_URL, url)
    }

    pub fn set_calibre_username(&self, username: Option<&str>) -> Result<()> {
        self.write_optional(SETTING_CALIBRE_USERNAME, username)
    }

    pub fn set_zotero_user_id(&self, user_id: Option<&str>) -> Result<()> {
        self.write_optional(SETTING_ZOTERO_USER_ID, user_id)
    }

    pub fn set_zotero_base_url(&self, base_url: &str) -> Result<()> {
        let value = base_url.trim();
        let value = if value.is_empty() {
            DEFAULT_ZOTERO_BASE_URL
        } else {
            value
        };
        self.store.set_setting(SETTING_ZOTERO_BASE_URL, value)
    }

    pub fn set_marketplace_url(&self, url: Option<&str>) -> Result<()> {
        self.write_optional(SETTING_MARKETPLACE_URL, url)
    }

    /// Reads an opaque UI preference (composer drafts, saved window geometry)
    /// stored in the settings table without exposing the SQLite store.
    pub fn raw_setting(&self, key: &str) -> Result<Option<String>> {
        self.store.get_setting(key)
    }

    /// Writes an opaque UI preference under `key`.
    pub fn set_raw_setting(&self, key: &str, value: &str) -> Result<()> {
        self.store.set_setting(key, value)
    }

    fn write_optional(&self, key: &str, value: Option<&str>) -> Result<()> {
        let value = value.map(str::trim).unwrap_or_default();
        self.store.set_setting(key, value)
    }

    /// The stored provider key, trimmed; `None` when no secret store is attached
    /// or no key is present.
    pub fn api_key(&self, provider: &str) -> Result<Option<String>> {
        self.secret(&api_key_name(provider))
    }

    /// Reads a named secret (provider keys use [`api_key_name`]; remote-library
    /// credentials use the `calibre-password` / `zotero-api-key` names).
    pub fn secret(&self, name: &str) -> Result<Option<String>> {
        let Some(secrets) = &self.secrets else {
            return Ok(None);
        };
        let value = secrets.get(name)?;
        Ok(value
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty()))
    }

    /// Stores a trimmed provider key, or removes it when the value is blank.
    pub fn set_api_key(&self, provider: &str, key: &str) -> Result<()> {
        self.set_secret(&api_key_name(provider), key)
    }

    /// Stores a trimmed named secret, or removes it when the value is blank.
    pub fn set_secret(&self, name: &str, value: &str) -> Result<()> {
        let Some(secrets) = &self.secrets else {
            bail!("The secret store is not available.");
        };
        let value = value.trim();
        if value.is_empty() {
            secrets.delete(name)?;
        } else {
            secrets.set(name, value)?;
        }
        Ok(())
    }

    pub fn clear_api_key(&self, provider: &str) -> Result<()> {
        self.delete_secret(&api_key_name(provider))
    }

    pub fn delete_secret(&self, name: &str) -> Result<()> {
        let Some(secrets) = &self.secrets else {
            bail!("The secret store is not available.");
        };
        secrets.delete(name)
    }

    pub fn has_api_key(&self, provider: &str) -> Result<bool> {
        Ok(self.api_key(provider)?.is_some())
    }

    /// Current time helper so callers need not import chrono.
    pub fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }
}

fn optional_value(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_positive(value: Option<String>) -> Option<i64> {
    value
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
}

fn parse_bool(value: Option<String>, default: bool) -> bool {
    match value.map(|raw| raw.trim().to_ascii_lowercase()) {
        None => default,
        Some(raw) if raw.is_empty() => default,
        Some(raw) => match raw.as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
    }
}
