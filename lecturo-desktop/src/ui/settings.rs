//! Settings screen: provider configuration, API keys (via the secret store),
//! servers, prompts, marketplace URL and the device id.

use gpui::relative;
use lecturo_domain::find_provider;

use super::widgets::FocusableControl;
use super::*;
use crate::models::ProviderConfig;

impl SettingsState {
    pub(super) fn from_settings(settings: &AppSettings) -> Self {
        let provider = if settings.active_provider.trim().is_empty() {
            lecturo_domain::DEFAULT_PROVIDER.to_owned()
        } else {
            settings.active_provider.clone()
        };
        let config = settings
            .provider(&provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(&provider));
        Self {
            selected_provider: provider,
            base_url: config.base_url,
            model: config.model,
            api_key: String::new(),
            threshold_text: settings
                .context_threshold
                .map(|value| value.to_string())
                .unwrap_or_default(),
            calibre_url: settings.calibre_url.clone().unwrap_or_default(),
            calibre_username: settings.calibre_username.clone().unwrap_or_default(),
            calibre_password: String::new(),
            zotero_user_id: settings.zotero_user_id.clone().unwrap_or_default(),
            zotero_api_key: String::new(),
            zotero_base_url: settings.zotero_base_url.clone(),
            marketplace_url: settings.marketplace_url.clone().unwrap_or_default(),
            device_id: settings.device_id.clone(),
            prompt_title: String::new(),
            prompt_body: String::new(),
            editing_prompt: None,
            available_models: Vec::new(),
            models_provider: None,
            models_busy: false,
            model_search: String::new(),
            status: String::new(),
        }
    }

    /// True when an editable setting or the prompt editor differs from what is
    /// stored. Drives the unsaved-changes bar, window title and leave guard.
    pub(super) fn is_dirty(&self, settings: &AppSettings, prompts: &[Prompt]) -> bool {
        let stored_provider = if settings.active_provider.trim().is_empty() {
            lecturo_domain::DEFAULT_PROVIDER
        } else {
            settings.active_provider.as_str()
        };
        if self.selected_provider != stored_provider {
            return true;
        }
        let config = settings
            .provider(stored_provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(stored_provider));
        if self.base_url.trim() != config.base_url.trim()
            || self.model.trim() != config.model.trim()
            || !self.api_key.trim().is_empty()
        {
            return true;
        }
        let threshold = settings
            .context_threshold
            .map(|value| value.to_string())
            .unwrap_or_default();
        if self.threshold_text.trim() != threshold
            || self.calibre_url.trim() != settings.calibre_url.as_deref().unwrap_or("")
            || self.calibre_username.trim() != settings.calibre_username.as_deref().unwrap_or("")
            || !self.calibre_password.trim().is_empty()
            || self.zotero_user_id.trim() != settings.zotero_user_id.as_deref().unwrap_or("")
            || !self.zotero_api_key.trim().is_empty()
            || self.zotero_base_url.trim() != settings.zotero_base_url.trim()
            || self.marketplace_url.trim() != settings.marketplace_url.as_deref().unwrap_or("")
            || self.device_id.trim() != settings.device_id.trim()
        {
            return true;
        }
        let title = self.prompt_title.trim();
        let body = self.prompt_body.trim();
        match &self.editing_prompt {
            Some(id) => match prompts.iter().find(|prompt| &prompt.id == id) {
                Some(prompt) => title != prompt.title.trim() || body != prompt.body.trim(),
                None => true,
            },
            None => !title.is_empty() || !body.is_empty(),
        }
    }
}

fn optional(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

impl DesktopApp {
    /// Whether Settings currently holds unsaved edits (including prompt text).
    pub(super) fn settings_dirty(&self) -> bool {
        self.settings_state
            .is_dirty(&self.settings_data, &self.saved_prompts)
    }
    pub(super) fn load_settings_state(&mut self) {
        if let Ok(settings) = self.settings.load() {
            self.settings_data = settings;
        }
        self.settings_state = SettingsState::from_settings(&self.settings_data);
        self.refresh_prompts();
    }

    pub(super) fn select_settings_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        if find_provider(&provider).is_none() {
            return;
        }
        self.settings_state.selected_provider = provider.clone();
        let config = self
            .settings_data
            .provider(&provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(&provider));
        self.settings_state.base_url = config.base_url;
        self.settings_state.model = config.model;
        self.settings_state.api_key.clear();
        self.settings_state.available_models.clear();
        self.settings_state.models_provider = None;
        self.settings_state.models_busy = false;
        self.settings_state.model_search.clear();
        self.settings_state.status.clear();
        self.settings_provider_menu_open = false;
        self.editor = None;
        self.active_field = None;
        cx.notify();
    }

    pub(super) fn save_provider_settings(&mut self, cx: &mut Context<Self>) {
        let provider = self.settings_state.selected_provider.clone();
        let label = find_provider(&provider)
            .map(|info| info.label.to_owned())
            .unwrap_or_else(|| provider.clone());
        let base_url = self.settings_state.base_url.trim().to_owned();
        let model = self.settings_state.model.trim().to_owned();
        let threshold_text = self.settings_state.threshold_text.trim().to_owned();
        let threshold = if threshold_text.is_empty() {
            None
        } else {
            match threshold_text.parse::<i64>() {
                Ok(value) if value > 0 => Some(value),
                Ok(_) => None,
                Err(_) => {
                    self.settings_state.status =
                        "The context threshold must be a positive whole number, or blank for the model default."
                            .to_owned();
                    cx.notify();
                    return;
                }
            }
        };
        let api_key = self.settings_state.api_key.trim().to_owned();
        let mut config = self
            .settings_data
            .provider(&provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(&provider));
        config.base_url = base_url;
        config.model = model;
        let saved = (|| -> Result<()> {
            self.settings.save_provider_config(&config, None)?;
            self.settings.set_active_provider(&provider)?;
            self.settings.set_context_threshold(threshold)?;
            if !api_key.is_empty() {
                self.settings.set_api_key(&provider, &api_key)?;
            }
            Ok(())
        })();
        match saved {
            Ok(()) => {
                if !api_key.is_empty() {
                    self.settings_state.api_key.clear();
                }
                if let Ok(settings) = self.settings.load() {
                    self.settings_data = settings;
                }
                self.settings_state.status = format!("Saved {label}.");
                self.reload_editor_from_field();
                self.notify_success(self.settings_state.status.clone());
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not save {label}: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn request_clear_provider_key(&mut self, cx: &mut Context<Self>) {
        let provider = self.settings_state.selected_provider.clone();
        let label = find_provider(&provider)
            .map(|info| info.label.to_owned())
            .unwrap_or_else(|| provider.clone());
        self.ask_confirm(
            format!("Remove the {label} API key?"),
            "The saved key is deleted from your system secret store. You can paste a new key at any time.",
            "Remove key",
            ConfirmAction::ClearProviderKey { provider },
            cx,
        );
    }

    pub(super) fn perform_clear_provider_key(&mut self, provider: &str, cx: &mut Context<Self>) {
        match self.settings.clear_api_key(provider) {
            Ok(()) => {
                self.settings_state.api_key.clear();
                self.settings_state.status = "API key cleared.".to_owned();
                self.reload_editor_from_field();
                self.notify_success("API key removed.");
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not clear the API key: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn save_server_settings(&mut self, cx: &mut Context<Self>) {
        let calibre_url = self.settings_state.calibre_url.clone();
        let calibre_username = self.settings_state.calibre_username.clone();
        let calibre_password = self.settings_state.calibre_password.trim().to_owned();
        let zotero_user_id = self.settings_state.zotero_user_id.clone();
        let zotero_api_key = self.settings_state.zotero_api_key.trim().to_owned();
        let zotero_base_url = self.settings_state.zotero_base_url.clone();
        let saved = (|| -> Result<()> {
            self.settings.set_calibre_url(optional(&calibre_url))?;
            self.settings
                .set_calibre_username(optional(&calibre_username))?;
            if !calibre_password.is_empty() {
                self.settings
                    .set_secret(crate::models::SECRET_CALIBRE_PASSWORD, &calibre_password)?;
            }
            self.settings
                .set_zotero_user_id(optional(&zotero_user_id))?;
            self.settings.set_zotero_base_url(&zotero_base_url)?;
            if !zotero_api_key.is_empty() {
                self.settings
                    .set_secret(crate::models::SECRET_ZOTERO_API_KEY, &zotero_api_key)?;
            }
            Ok(())
        })();
        match saved {
            Ok(()) => {
                if !calibre_password.is_empty() {
                    self.settings_state.calibre_password.clear();
                }
                if !zotero_api_key.is_empty() {
                    self.settings_state.zotero_api_key.clear();
                }
                if let Ok(settings) = self.settings.load() {
                    self.settings_data = settings;
                }
                self.settings_state.status = "Saved servers.".to_owned();
                self.reload_editor_from_field();
                self.notify_success("Saved servers.");
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not save servers: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn request_clear_server_secret(
        &mut self,
        name: &'static str,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        self.ask_confirm(
            format!("Remove the saved {label}?"),
            "The saved secret is deleted from your system secret store.",
            "Remove secret",
            ConfirmAction::ClearServerSecret { name },
            cx,
        );
    }

    pub(super) fn perform_clear_server_secret(
        &mut self,
        name: &'static str,
        cx: &mut Context<Self>,
    ) {
        match self.settings.delete_secret(name) {
            Ok(()) => {
                if name == crate::models::SECRET_CALIBRE_PASSWORD {
                    self.settings_state.calibre_password.clear();
                } else {
                    self.settings_state.zotero_api_key.clear();
                }
                self.settings_state.status = "Secret cleared.".to_owned();
                self.reload_editor_from_field();
                self.notify_success("Secret removed.");
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not clear the secret: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn save_marketplace_setting(&mut self, cx: &mut Context<Self>) {
        let url = self.settings_state.marketplace_url.clone();
        match self.settings.set_marketplace_url(optional(&url)) {
            Ok(()) => {
                if let Ok(settings) = self.settings.load() {
                    self.settings_data = settings;
                }
                self.settings_state.status = "Saved skills marketplace URL.".to_owned();
                self.notify_success("Saved skills marketplace URL.");
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status = format!(
                    "Could not save the marketplace URL: {}",
                    util::user_error(&raw)
                );
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn save_device_id(&mut self, cx: &mut Context<Self>) {
        let device_id = self.settings_state.device_id.trim().to_owned();
        if device_id.is_empty() {
            self.settings_state.status = "The device id cannot be empty.".to_owned();
            cx.notify();
            return;
        }
        match self.settings.set_device_id(&device_id) {
            Ok(()) => {
                if let Ok(settings) = self.settings.load() {
                    self.settings_data = settings;
                }
                self.settings_state.device_id = device_id;
                self.settings_state.status = "Saved the device id.".to_owned();
                self.notify_success("Saved the installation id.");
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not save the device id: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn fetch_models_for_provider(&mut self, cx: &mut Context<Self>) {
        if self.settings_state.models_busy {
            return;
        }
        let provider = self.settings_state.selected_provider.clone();
        let Some(info) = find_provider(&provider) else {
            self.settings_state.status = format!("Unknown provider '{provider}'.");
            cx.notify();
            return;
        };
        if !info.supported {
            self.settings_state.status =
                format!("{} can't list models in Lecturo yet.", info.label);
            cx.notify();
            return;
        }
        let config = self
            .settings_data
            .provider(&provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(&provider));
        let base_url = if !self.settings_state.base_url.trim().is_empty() {
            self.settings_state.base_url.trim().to_owned()
        } else {
            let mut config = config.clone();
            config.base_url.clear();
            config.effective_base_url()
        };
        let key = if info.requires_key {
            if !self.settings_state.api_key.trim().is_empty() {
                self.settings_state.api_key.trim().to_owned()
            } else {
                self.settings
                    .api_key(&provider)
                    .ok()
                    .flatten()
                    .unwrap_or_default()
            }
        } else {
            self.settings_data.device_id.clone()
        };
        if info.requires_key && key.trim().is_empty() {
            self.settings_state.status = format!("Enter an API key for {} first.", info.label);
            cx.notify();
            return;
        }
        self.settings_state.models_busy = true;
        self.settings_state.models_provider = Some(provider.clone());
        self.settings_state.status = format!("Fetching models for {}…", info.label);
        let tx = self.task_tx.clone();
        let provider_for_thread = provider.clone();
        std::thread::spawn(move || {
            let result = crate::chat_client::fetch_models(&provider_for_thread, &base_url, &key)
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::ModelsDone {
                provider: provider_for_thread,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_models(
        &mut self,
        provider: String,
        result: Result<Vec<String>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.settings_state.selected_provider != provider {
            return;
        }
        self.settings_state.models_busy = false;
        self.settings_state.models_provider = Some(provider);
        match result {
            Ok(models) => {
                let count = models.len();
                self.settings_state.available_models = models;
                self.settings_state.status = format!("Found {count} models.");
            }
            Err(error) => {
                self.settings_state.available_models.clear();
                self.settings_state.status =
                    format!("Could not fetch models: {}", util::user_error(&error));
                self.notify_error(self.settings_state.status.clone(), Some(error));
            }
        }
        cx.notify();
    }

    pub(super) fn choose_model(&mut self, model: String, cx: &mut Context<Self>) {
        self.settings_state.model = model.clone();
        self.settings_state.status = format!("Model set to {model}. Save provider to keep it.");
        cx.notify();
    }

    pub(super) fn toggle_vision_override(&mut self, cx: &mut Context<Self>) {
        let provider = self.settings_state.selected_provider.clone();
        let model = self.settings_effective_model();
        let key = format!("{provider}/{model}");
        let current = lecturo_domain::supports_vision(
            &provider,
            &model,
            &self.settings_data.vision_overrides,
        );
        let mut overrides = self.settings_data.vision_overrides.clone();
        overrides.insert(key.clone(), !current);
        match self.settings.set_vision_overrides(&overrides) {
            Ok(()) => {
                self.settings_data.vision_overrides = overrides;
                self.settings_state.status =
                    format!("Vision for {key}: {}.", if current { "off" } else { "on" });
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status = format!(
                    "Could not save the vision override: {}",
                    util::user_error(&raw)
                );
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_typeset_formulas(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings_data.typeset_formulas;
        match self.settings.set_typeset_formulas(next) {
            Ok(()) => {
                self.settings_data.typeset_formulas = next;
                self.settings_state.status =
                    format!("Typeset formulas {}.", if next { "on" } else { "off" });
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status = format!(
                    "Could not save the formula toggle: {}",
                    util::user_error(&raw)
                );
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    /// Persisted appearance preference. When off (or when the environment
    /// forces reduced transparency), every glass tier falls back to solid
    /// leather chrome and opaque parchment.
    pub(super) fn toggle_glass_effects(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings_data.glass_effects;
        match self.settings.set_glass_effects(next) {
            Ok(()) => {
                self.settings_data.glass_effects = next;
                self.settings_state.status = if theme::glass_env_forced_off() {
                    format!(
                        "Reduce transparency saved {} — a launch setting currently keeps it on.",
                        if next { "on" } else { "off" }
                    )
                } else {
                    format!("Reduce transparency {}.", if next { "on" } else { "off" })
                };
                self.notify_success(if next {
                    "Paper sheets stay opaque; chrome and dialogs keep their warm translucency."
                } else {
                    "Chrome and dialogs are now fully opaque."
                });
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status = format!(
                    "Could not save the transparency preference: {}",
                    util::user_error(&raw)
                );
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    /// Saves every editable Settings section at once (the unsaved-changes bar).
    pub(super) fn save_all_settings(&mut self, cx: &mut Context<Self>) {
        let had_provider_edits = {
            let stored = &self.settings_data;
            let provider = &self.settings_state.selected_provider;
            let config = stored
                .provider(provider)
                .cloned()
                .unwrap_or_else(|| ProviderConfig::defaults(provider));
            self.settings_state.selected_provider != stored.active_provider
                || self.settings_state.base_url.trim() != config.base_url.trim()
                || self.settings_state.model.trim() != config.model.trim()
                || !self.settings_state.api_key.trim().is_empty()
                || self.settings_state.threshold_text.trim()
                    != stored
                        .context_threshold
                        .map(|value| value.to_string())
                        .unwrap_or_default()
        };
        if had_provider_edits {
            self.save_provider_settings(cx);
        }
        self.save_server_settings(cx);
        if !self.settings_state.marketplace_url.trim().is_empty()
            || self.settings_data.marketplace_url.is_some()
        {
            self.save_marketplace_setting(cx);
        }
        if self.settings_state.device_id.trim() != self.settings_data.device_id.trim() {
            self.save_device_id(cx);
        }
        if !self.settings_dirty() {
            self.notify_success("All settings saved.");
        }
    }

    /// Discards unsaved Settings edits by reloading the stored values.
    pub(super) fn discard_settings_changes(&mut self, cx: &mut Context<Self>) {
        self.load_settings_state();
        self.active_field = None;
        self.editor = None;
        self.settings_state.status = "Discarded unsaved changes.".to_owned();
        self.notify_info("Discarded unsaved changes.");
        self.focus_after_render("settings-provider-menu");
        cx.notify();
    }

    pub(super) fn settings_effective_model(&self) -> String {
        let state = &self.settings_state;
        let trimmed = state.model.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
        self.settings_data
            .provider(&state.selected_provider)
            .map(|config| config.effective_model())
            .or_else(|| {
                find_provider(&state.selected_provider).map(|info| info.default_model.to_owned())
            })
            .unwrap_or_default()
    }

    // ---- Prompt editor ----------------------------------------------------

    pub(super) fn new_prompt_editor(&mut self, cx: &mut Context<Self>) {
        self.settings_state.editing_prompt = None;
        self.settings_state.prompt_title.clear();
        self.settings_state.prompt_body.clear();
        self.focus_after_render(&Field::PromptTitle.focus_key());
        self.settings_state.status.clear();
        cx.notify();
    }

    pub(super) fn edit_prompt(&mut self, prompt: &Prompt, cx: &mut Context<Self>) {
        self.settings_state.editing_prompt = Some(prompt.id.clone());
        self.settings_state.prompt_title = prompt.title.clone();
        self.settings_state.prompt_body = prompt.body.clone();
        self.focus_after_render(&Field::PromptTitle.focus_key());
        cx.notify();
    }

    pub(super) fn save_prompt_editor(&mut self, cx: &mut Context<Self>) {
        let title = self.settings_state.prompt_title.trim().to_owned();
        let body = self.settings_state.prompt_body.trim().to_owned();
        if title.is_empty() || body.is_empty() {
            self.settings_state.status = "A prompt needs a title and a body.".to_owned();
            cx.notify();
            return;
        }
        let editing = self.settings_state.editing_prompt.clone();
        let result = match editing.as_deref() {
            Some(id) => self
                .prompts_service
                .update(id, &title, &body)
                .map(|updated| (updated.is_some(), "Prompt updated.")),
            None => self
                .prompts_service
                .add(&title, &body)
                .map(|_| (true, "Prompt saved.")),
        };
        match result {
            Ok((true, message)) => {
                self.settings_state.editing_prompt = None;
                self.settings_state.prompt_title.clear();
                self.settings_state.prompt_body.clear();
                self.settings_state.status = message.to_owned();
                self.refresh_prompts();
                self.active_field = None;
            }
            Ok((false, _)) => {
                self.settings_state.status = "That prompt no longer exists.".to_owned();
                self.settings_state.editing_prompt = None;
                self.refresh_prompts();
            }
            Err(error) => {
                self.settings_state.status =
                    friendly_prompt_error(&util::user_error(&format!("{error:#}")));
            }
        }
        cx.notify();
    }

    pub(super) fn request_delete_prompt(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(prompt) = self
            .saved_prompts
            .iter()
            .find(|prompt| prompt.id == id)
            .cloned()
        else {
            return;
        };
        self.ask_confirm(
            format!("Delete “{}”?", prompt.title),
            "This saved prompt is removed from your prompt list. Existing conversations keep their frozen copy. This can't be undone.",
            "Delete prompt",
            ConfirmAction::DeletePrompt {
                id: prompt.id.clone(),
            },
            cx,
        );
    }

    pub(super) fn perform_delete_prompt(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.prompts_service.delete(id) {
            Ok(()) => {
                if self.settings_state.editing_prompt.as_deref() == Some(id) {
                    self.settings_state.editing_prompt = None;
                    self.settings_state.prompt_title.clear();
                    self.settings_state.prompt_body.clear();
                }
                self.settings_state.status = "Prompt deleted.".to_owned();
                self.notify_success("Prompt deleted.");
                self.refresh_prompts();
            }
            Err(error) => {
                let raw = format!("{error:#}");
                self.settings_state.status =
                    format!("Could not delete the prompt: {}", util::user_error(&raw));
                self.notify_error(self.settings_state.status.clone(), Some(raw));
            }
        }
        cx.notify();
    }

    // ---- Rendering --------------------------------------------------------

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look();
        let dirty = self.settings_dirty();
        let mut screen = div()
            .id("settings-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(self.screen_header(
                "Settings",
                "Connect a chat provider, choose how surfaces look, and manage saved prompts. Servers and diagnostics live under Advanced.",
                "settings-chat-toggle",
                cx,
            ));

        if dirty {
            let save_handle = self.focus_handle_for("settings-save-all", cx);
            let discard_handle = self.focus_handle_for("settings-discard", cx);
            screen = screen.child(
                div().px(px(28.0)).pb(px(10.0)).child(
                    widgets::overlay_card(look)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .p_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::WAX_SEAL))
                                        .child("Unsaved changes"),
                                )
                                .child(widgets::meta(
                                    "Save to keep them, or discard to return to the stored settings.",
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    widgets::ghost_danger_button("settings-discard", "Discard")
                                        .control_focus(
                                            &discard_handle,
                                            "Discard unsaved settings changes",
                                            Role::Button,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.discard_settings_changes(cx);
                                        })),
                                )
                                .child(
                                    widgets::primary_button("settings-save-all", "Save changes")
                                        .control_focus(
                                            &save_handle,
                                            "Save all settings changes",
                                            Role::Button,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_all_settings(cx);
                                        })),
                                ),
                        ),
                ),
            );
        }

        if !self.settings_state.status.is_empty() {
            screen = screen.child(div().px(px(28.0)).pb(px(10.0)).child(widgets::notice(
                &self.settings_state.status,
                util::looks_like_error(&self.settings_state.status),
                look,
            )));
        }

        let mut column = div().flex().flex_col().gap_4().w_full().max_w(px(920.0));

        // ---- Chat provider (most common task, always on top) --------------
        let provider = self.settings_state.selected_provider.clone();
        let info = find_provider(&provider);
        let label = info
            .map(|provider| provider.label.to_owned())
            .unwrap_or_else(|| provider.clone());
        let supports_key = info.map(|info| info.requires_key).unwrap_or(true);
        let supported = info.map(|info| info.supported).unwrap_or(false);
        let effective_model = self.settings_effective_model();
        let has_key = self.settings.has_api_key(&provider).unwrap_or(false);
        let readiness = util::provider_readiness(&provider, has_key);
        let vision_now = lecturo_domain::supports_vision(
            &provider,
            &effective_model,
            &self.settings_data.vision_overrides,
        );
        let vision_default = lecturo_domain::supports_vision(
            &provider,
            &effective_model,
            &std::collections::HashMap::new(),
        );

        let provider_menu_handle = self.focus_handle_for("settings-provider-menu", cx);
        let fetch_handle = self.focus_handle_for("settings-fetch-models", cx);
        let save_provider_handle = self.focus_handle_for("settings-save-provider", cx);
        let mut provider_card = widgets::card(look)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Chat provider"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(widgets::meta(format!("Active: {label}")))
                            .when(has_key, |this| {
                                this.child(widgets::badge(
                                    "Key saved",
                                    theme::PRIMARY_CONTAINER,
                                    theme::ON_PRIMARY_CONTAINER,
                                ))
                            }),
                    ),
            )
            .child(
                widgets::ghost_button("settings-provider-menu", format!("{label} ▾"))
                    .control_focus(
                        &provider_menu_handle,
                        format!("Chat provider: {label}. Open provider list"),
                        Role::Button,
                    )
                    .aria_expanded(self.settings_provider_menu_open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_provider_menu_open = !this.settings_provider_menu_open;
                        cx.notify();
                    })),
            );
        if self.settings_provider_menu_open {
            let mut menu = widgets::overlay_card(look).p_2().gap_1();
            for candidate in lecturo_domain::providers_in_order() {
                let selected = candidate.id == provider;
                let control_key = format!("settings-provider-option:{}", candidate.id);
                let handle = self.focus_handle_for(&control_key, cx);
                let candidate_id = candidate.id.to_owned();
                menu = menu.child(
                    widgets::ghost_button(
                        SharedString::from(format!("settings-provider-{}", candidate.id)),
                        format!("{} {}", if selected { "●" } else { "○" }, candidate.label),
                    )
                    .control_focus(&handle, format!("Use {}", candidate.label), Role::Button)
                    .aria_selected(selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_settings_provider(candidate_id.clone(), cx);
                    })),
                );
            }
            provider_card = provider_card.child(menu);
        }
        if !supported {
            provider_card = provider_card.child(widgets::notice(
                &format!("{label} isn't available for chat in Lecturo yet."),
                true,
                look,
            ));
        } else if readiness == util::ProviderReadiness::NeedsKey {
            provider_card = provider_card.child(widgets::notice(
                &format!("{label} needs an API key before it can reply. Paste one below and save."),
                false,
                look,
            ));
        }
        provider_card = provider_card
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .items_end()
                    .child(self.labeled_field(
                        cx,
                        "Base URL",
                        Field::SettingsBaseUrl,
                        &self.settings_state.base_url,
                        "Provider base URL",
                    ))
                    .child(self.labeled_field(
                        cx,
                        "Model",
                        Field::SettingsModel,
                        &self.settings_state.model,
                        "Model id",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        if self.settings_state.models_busy {
                            widgets::disabled_button("settings-fetch-models", "Fetching models…")
                        } else {
                            widgets::ghost_button("settings-fetch-models", "Browse models")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.fetch_models_for_provider(cx);
                                }))
                        }
                        .control_focus(
                            &fetch_handle,
                            if self.settings_state.models_busy {
                                "Fetching the model list"
                            } else {
                                "Fetch available models for this provider"
                            },
                            Role::Button,
                        ),
                    )
                    .child(widgets::meta(
                        if self.settings_state.model.trim().is_empty() {
                            format!("Empty uses the default: {effective_model}")
                        } else {
                            format!("Model: {effective_model}")
                        },
                    )),
            );
        if !self.settings_state.available_models.is_empty()
            && self.settings_state.models_provider.as_deref() == Some(provider.as_str())
        {
            let filter = self.settings_state.model_search.trim().to_lowercase();
            let showing = self
                .settings_state
                .available_models
                .iter()
                .enumerate()
                .filter(|(_, model)| filter.is_empty() || model.to_lowercase().contains(&filter))
                .collect::<Vec<_>>();
            let mut model_box = div()
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .rounded(px(12.0))
                .bg(look.inset_fill())
                .border_1()
                .border_color(look.vellum_border_soft())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(widgets::meta(format!(
                            "{} models · {} shown",
                            self.settings_state.available_models.len(),
                            showing.len()
                        )))
                        .child(div().flex_1())
                        .child(div().w(px(220.0)).child(self.field_view(
                            cx,
                            Field::SettingsModelSearch,
                            &self.settings_state.model_search,
                            "Filter models…",
                            32.0,
                        ))),
                );
            let mut list = div()
                .id("settings-model-list")
                .flex()
                .flex_col()
                .gap_1()
                .max_h(px(180.0))
                .overflow_y_scroll();
            for (index, model) in showing {
                let selected = self.settings_state.model.trim() == model.as_str();
                let control_key = format!("settings-model-option:{index}");
                let handle = self.focus_handle_for(&control_key, cx);
                let model_for_click = model.clone();
                list = list.child(
                    widgets::chip(
                        SharedString::from(format!("settings-model-{index}")),
                        format!("{} {}", if selected { "●" } else { "○" }, model),
                        selected,
                    )
                    .control_focus(&handle, format!("Use model {model}"), Role::Button)
                    .aria_selected(selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_model(model_for_click.clone(), cx);
                    })),
                );
            }
            if showing_empty(&self.settings_state.available_models, &filter) {
                list = list.child(widgets::meta("No models match that filter."));
            }
            model_box = model_box.child(list);
            provider_card = provider_card.child(model_box);
        }
        if supports_key {
            let mut key_row = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(widgets::meta("API key"))
                        .when(has_key, |this| {
                            this.child(widgets::badge(
                                "Saved in secret store",
                                theme::PRIMARY_CONTAINER,
                                theme::ON_PRIMARY_CONTAINER,
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                            cx,
                            Field::SettingsApiKey,
                            &self.settings_state.api_key,
                            if has_key {
                                "Saved — type a new key to replace it"
                            } else {
                                "Paste an API key"
                            },
                            36.0,
                        )))
                        .when(has_key, |this| {
                            let clear_handle = self.focus_handle_for("settings-clear-key", cx);
                            this.child(
                                widgets::ghost_danger_button("settings-clear-key", "Clear key")
                                    .control_focus(
                                        &clear_handle,
                                        "Remove the saved API key",
                                        Role::Button,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.request_clear_provider_key(cx);
                                    })),
                            )
                        }),
                );
            key_row = key_row.child(widgets::meta(
                "Keys are kept in your system secret store; leave blank to keep the saved key.",
            ));
            provider_card = provider_card.child(key_row);
        } else if provider == lecturo_domain::LECTURO_PROVIDER_ID {
            provider_card = provider_card.child(widgets::meta(
                "Lecturo Cloud answers without an API key; it identifies this install by the installation id under Advanced.",
            ));
        }
        provider_card = provider_card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    widgets::primary_button("settings-save-provider", "Save provider")
                        .control_focus(
                            &save_provider_handle,
                            "Save provider settings",
                            Role::Button,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_provider_settings(cx);
                        })),
                )
                .child(widgets::meta(
                    "Base URL, model and API key are saved together.",
                )),
        );
        column = column.child(provider_card);

        // ---- Appearance ----------------------------------------------------
        let reduced = !self.settings_data.glass_effects;
        let glass_handle = self.focus_handle_for("settings-glass-switch", cx);
        let mut appearance = widgets::card(look)
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Appearance"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child("Reduce transparency"),
                            )
                            .child(widgets::meta(if reduced {
                                "Chrome and dialogs are fully opaque."
                            } else {
                                "Paper and reading sheets stay opaque vellum; the leather rail, top bars and dialogs keep their warm translucency."
                            })),
                    )
                    .child(
                        widgets::switch("settings-glass-switch", reduced, look)
                            .control_focus(
                                &glass_handle,
                                "Reduce transparency",
                                Role::Switch,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_glass_effects(cx);
                            })),
                    ),
            );
        if theme::glass_env_forced_off() {
            appearance = appearance.child(widgets::meta(
                "A launch setting currently forces reduced transparency; the switch records your preference for next time.",
            ));
        }
        column = column.child(appearance);

        // ---- Saved prompts -------------------------------------------------
        let mut prompts_card = widgets::card(look).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Saved prompts"),
                )
                .child(widgets::meta(format!(
                    "{} / {}",
                    self.saved_prompts.len(),
                    self.prompts_service.cap()
                ))),
        );
        if self.saved_prompts.is_empty() {
            prompts_card = prompts_card.child(widgets::meta(
                "No saved prompts yet. They appear as chips in the chat panel and can start a draft.",
            ));
        } else {
            for prompt in &self.saved_prompts {
                let editing =
                    self.settings_state.editing_prompt.as_deref() == Some(prompt.id.as_str());
                let edit_prompt = prompt.clone();
                let delete_id = prompt.id.clone();
                let edit_handle = self.focus_handle_for(&format!("prompt-edit:{}", prompt.id), cx);
                let delete_handle =
                    self.focus_handle_for(&format!("prompt-delete:{}", prompt.id), cx);
                prompts_card = prompts_card.child(
                    widgets::vellum_row(look)
                        .p_3()
                        .when(editing, |this| {
                            this.bg(look.vellum_fill_strong())
                                .border_color(rgb(theme::BRASS))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(prompt.title.clone()),
                                )
                                .child(widgets::meta(util::preview(&prompt.body, 140))),
                        )
                        .child(
                            widgets::ghost_button(
                                SharedString::from(format!("prompt-edit-{}", prompt.id)),
                                "Edit",
                            )
                            .control_focus(
                                &edit_handle,
                                format!("Edit prompt {}", prompt.title),
                                Role::Button,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.edit_prompt(&edit_prompt, cx);
                                },
                            )),
                        )
                        .child(
                            widgets::ghost_danger_button(
                                SharedString::from(format!("prompt-delete-{}", prompt.id)),
                                "Delete",
                            )
                            .control_focus(&delete_handle, "Delete saved prompt", Role::Button)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.request_delete_prompt(&delete_id, cx);
                                },
                            )),
                        ),
                );
            }
        }
        let editor_label = if self.settings_state.editing_prompt.is_some() {
            "Edit prompt"
        } else {
            "New prompt"
        };
        let editor_dirty = {
            let title = self.settings_state.prompt_title.trim();
            let body = self.settings_state.prompt_body.trim();
            match &self.settings_state.editing_prompt {
                Some(id) => self
                    .saved_prompts
                    .iter()
                    .find(|prompt| &prompt.id == id)
                    .is_some_and(|prompt| {
                        title != prompt.title.trim() || body != prompt.body.trim()
                    }),
                None => !title.is_empty() || !body.is_empty(),
            }
        };
        let mut editor = widgets::inset_card(look).gap_2().p_3().child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(widgets::meta(editor_label))
                .when(editor_dirty, |this| {
                    this.child(widgets::badge(
                        "Unsaved prompt",
                        theme::PRIMARY_CONTAINER,
                        theme::ON_PRIMARY_CONTAINER,
                    ))
                }),
        );
        let prompt_save_handle = self.focus_handle_for("prompt-save", cx);
        let prompt_new_handle = self.focus_handle_for("prompt-new", cx);
        editor = editor
            .child(self.labeled_field(
                cx,
                "Title",
                Field::PromptTitle,
                &self.settings_state.prompt_title,
                "Prompt title",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(widgets::meta("Body"))
                    .child(self.field_view(
                        cx,
                        Field::PromptBody,
                        &self.settings_state.prompt_body,
                        "Instructions the model should follow for this conversation",
                        90.0,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        widgets::primary_button(
                            "prompt-save",
                            if self.settings_state.editing_prompt.is_some() {
                                "Update prompt"
                            } else {
                                "Save prompt"
                            },
                        )
                        .control_focus(&prompt_save_handle, "Save prompt", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_prompt_editor(cx);
                        })),
                    )
                    .child(
                        widgets::ghost_button("prompt-new", "New prompt")
                            .control_focus(&prompt_new_handle, "Start a new prompt", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.new_prompt_editor(cx);
                            })),
                    ),
            );
        prompts_card = prompts_card.child(editor);
        column = column.child(prompts_card);

        // ---- Advanced disclosure ------------------------------------------
        let advanced_handle = self.focus_handle_for("settings-advanced-toggle", cx);
        column = column.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    widgets::ghost_button(
                        "settings-advanced-toggle",
                        if self.settings_advanced_open {
                            "Advanced settings ▴"
                        } else {
                            "Advanced settings ▾"
                        },
                    )
                    .control_focus(
                        &advanced_handle,
                        if self.settings_advanced_open {
                            "Hide advanced settings"
                        } else {
                            "Show advanced settings: servers, marketplace, device id, interaction and diagnostics"
                        },
                        Role::Button,
                    )
                    .aria_expanded(self.settings_advanced_open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_advanced_open = !this.settings_advanced_open;
                        cx.notify();
                    })),
                )
                .child(widgets::meta(
                    "Servers, skills marketplace, installation id, interaction and diagnostics.",
                )),
        );

        if self.settings_advanced_open {
            // Servers card.
            let calibre_saved = self
                .settings
                .secret(crate::models::SECRET_CALIBRE_PASSWORD)
                .ok()
                .flatten()
                .is_some();
            let zotero_saved = self
                .settings
                .secret(crate::models::SECRET_ZOTERO_API_KEY)
                .ok()
                .flatten()
                .is_some();
            let servers_save_handle = self.focus_handle_for("settings-save-servers", cx);
            let mut servers = widgets::card(look).child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Servers"),
            );
            servers = servers
                .child(widgets::meta(
                    "Connect Calibre or Zotero so their libraries appear in the Library tabs.",
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .items_end()
                        .child(self.labeled_field(
                            cx,
                            "Calibre Content Server URL",
                            Field::SettingsCalibreUrl,
                            &self.settings_state.calibre_url,
                            "http://calibre.local:8080",
                        ))
                        .child(self.labeled_field(
                            cx,
                            "Calibre username",
                            Field::SettingsCalibreUsername,
                            &self.settings_state.calibre_username,
                            "Optional",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(widgets::meta("Calibre password"))
                                .when(calibre_saved, |this| {
                                    this.child(widgets::badge(
                                        "Saved in secret store",
                                        theme::PRIMARY_CONTAINER,
                                        theme::ON_PRIMARY_CONTAINER,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                                    cx,
                                    Field::SettingsCalibrePassword,
                                    &self.settings_state.calibre_password,
                                    if calibre_saved {
                                        "Saved — type a new password to replace it"
                                    } else {
                                        "Optional Calibre password"
                                    },
                                    36.0,
                                )))
                                .when(calibre_saved, |this| {
                                    let clear_handle =
                                        self.focus_handle_for("settings-clear-calibre", cx);
                                    this.child(
                                        widgets::ghost_danger_button(
                                            "settings-clear-calibre",
                                            "Clear",
                                        )
                                        .control_focus(
                                            &clear_handle,
                                            "Remove the saved Calibre password",
                                            Role::Button,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.request_clear_server_secret(
                                                    crate::models::SECRET_CALIBRE_PASSWORD,
                                                    "Calibre password",
                                                    cx,
                                                );
                                            }),
                                        ),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .items_end()
                        .child(self.labeled_field(
                            cx,
                            "Zotero user id",
                            Field::SettingsZoteroUserId,
                            &self.settings_state.zotero_user_id,
                            "Numeric Zotero user id",
                        ))
                        .child(self.labeled_field(
                            cx,
                            "Zotero API base URL",
                            Field::SettingsZoteroBaseUrl,
                            &self.settings_state.zotero_base_url,
                            "https://api.zotero.org",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(widgets::meta("Zotero API key"))
                                .when(zotero_saved, |this| {
                                    this.child(widgets::badge(
                                        "Saved in secret store",
                                        theme::PRIMARY_CONTAINER,
                                        theme::ON_PRIMARY_CONTAINER,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                                    cx,
                                    Field::SettingsZoteroApiKey,
                                    &self.settings_state.zotero_api_key,
                                    if zotero_saved {
                                        "Saved — type a new key to replace it"
                                    } else {
                                        "Zotero API key"
                                    },
                                    36.0,
                                )))
                                .when(zotero_saved, |this| {
                                    let clear_handle =
                                        self.focus_handle_for("settings-clear-zotero", cx);
                                    this.child(
                                        widgets::ghost_danger_button(
                                            "settings-clear-zotero",
                                            "Clear",
                                        )
                                        .control_focus(
                                            &clear_handle,
                                            "Remove the saved Zotero API key",
                                            Role::Button,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.request_clear_server_secret(
                                                    crate::models::SECRET_ZOTERO_API_KEY,
                                                    "Zotero API key",
                                                    cx,
                                                );
                                            }),
                                        ),
                                    )
                                }),
                        ),
                )
                .child(
                    widgets::primary_button("settings-save-servers", "Save servers")
                        .control_focus(&servers_save_handle, "Save server settings", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_server_settings(cx);
                        })),
                );
            column = column.child(servers);

            // Skills marketplace card.
            let marketplace_handle = self.focus_handle_for("settings-save-marketplace", cx);
            column = column.child(
                widgets::card(look)
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Skills marketplace"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_end()
                            .gap_2()
                            .child(div().flex_1().min_w(px(0.0)).child(self.labeled_field(
                                cx,
                                "Marketplace JSON URL",
                                Field::SettingsMarketplaceUrl,
                                &self.settings_state.marketplace_url,
                                "https://example.com/skills.json",
                            )))
                            .child(
                                widgets::primary_button("settings-save-marketplace", "Save")
                                    .control_focus(
                                        &marketplace_handle,
                                        "Save skills marketplace URL",
                                        Role::Button,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_marketplace_setting(cx);
                                    })),
                            ),
                    )
                    .child(widgets::meta(
                        "The Skills screen browses this catalog and installs skills locally.",
                    )),
            );

            // Interaction card: threshold, vision override, formula typesetting.
            let vision_handle = self.focus_handle_for("settings-vision-switch", cx);
            let typeset_handle = self.focus_handle_for("settings-typeset-switch", cx);
            column = column.child(
                widgets::card(look)
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Interaction"),
                    )
                    .child(self.labeled_field(
                        cx,
                        "Context budget threshold override (tokens; blank = model default)",
                        Field::SettingsThreshold,
                        &self.settings_state.threshold_text,
                        "Blank for the model's own budget",
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .child(format!("Vision for {effective_model}")),
                                    )
                                    .child(widgets::meta(format!(
                                        "Model default: {}",
                                        if vision_default { "supported" } else { "not supported" }
                                    ))),
                            )
                            .child(
                                widgets::switch("settings-vision-switch", vision_now, look)
                                    .control_focus(
                                        &vision_handle,
                                        format!("Vision for {effective_model}"),
                                        Role::Switch,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_vision_override(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .child("Typeset formulas"),
                                    )
                                    .child(widgets::meta(
                                        "Approximate rendering: TeX is simplified to Unicode monospace, not full TeX layout.",
                                    )),
                            )
                            .child(
                                widgets::switch(
                                    "settings-typeset-switch",
                                    self.settings_data.typeset_formulas,
                                    look,
                                )
                                .control_focus(
                                    &typeset_handle,
                                    "Typeset formulas",
                                    Role::Switch,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_typeset_formulas(cx);
                                })),
                            ),
                    ),
            );

            // Device id card.
            let device_handle = self.focus_handle_for("settings-save-device", cx);
            column = column.child(
                widgets::card(look)
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Installation id"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_end()
                            .gap_2()
                            .child(div().flex_1().min_w(px(0.0)).child(self.labeled_field(
                                cx,
                                "Installation id (sent to Lecturo Cloud)",
                                Field::SettingsDeviceId,
                                &self.settings_state.device_id,
                                "Installation id",
                            )))
                            .child(
                                widgets::primary_button("settings-save-device", "Save")
                                    .control_focus(
                                        &device_handle,
                                        "Save installation id",
                                        Role::Button,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_device_id(cx);
                                    })),
                            ),
                    ),
            );

            // Secrets & diagnostics.
            let mut stored_keys = Vec::new();
            for provider in lecturo_domain::providers_in_order() {
                if provider.requires_key && self.settings.has_api_key(provider.id).unwrap_or(false)
                {
                    stored_keys.push(format!("{} key", provider.label));
                }
            }
            if self
                .settings
                .secret(crate::models::SECRET_CALIBRE_PASSWORD)
                .ok()
                .flatten()
                .is_some()
            {
                stored_keys.push("Calibre password".to_owned());
            }
            if self
                .settings
                .secret(crate::models::SECRET_ZOTERO_API_KEY)
                .ok()
                .flatten()
                .is_some()
            {
                stored_keys.push("Zotero API key".to_owned());
            }
            let diagnostics_handle = self.focus_handle_for("settings-diagnostics-toggle", cx);
            let mut secrets_card = widgets::card(look)
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Keys and secrets"),
                )
                .child(widgets::meta(if stored_keys.is_empty() {
                    "No API keys or server secrets are stored yet.".to_owned()
                } else {
                    format!("Stored: {}.", stored_keys.join(", "))
                }))
                .child(widgets::meta(
                    "Secrets are kept in your system secret store, never in the library database.",
                ));
            if let Some(warning) = self.secrets.warning() {
                secrets_card = secrets_card.child(widgets::notice(&warning, true, look));
            }
            secrets_card = secrets_card.child(
                widgets::ghost_button(
                    "settings-diagnostics-toggle",
                    if self.settings_diagnostics_open {
                        "Hide diagnostics ▴"
                    } else {
                        "Diagnostics ▾"
                    },
                )
                .control_focus(
                    &diagnostics_handle,
                    if self.settings_diagnostics_open {
                        "Hide technical diagnostics"
                    } else {
                        "Show technical diagnostics"
                    },
                    Role::Button,
                )
                .aria_expanded(self.settings_diagnostics_open)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_diagnostics_open = !this.settings_diagnostics_open;
                    cx.notify();
                })),
            );
            if self.settings_diagnostics_open {
                let mut details = String::new();
                details.push_str(&format!("Secret store: {}\n", self.secrets.backend()));
                if theme::glass_env_forced_off() {
                    details.push_str(
                        "Reduced transparency is forced by LECTURO_REDUCE_TRANSPARENCY or LECTURO_GLASS=0.\n",
                    );
                }
                details.push_str(&format!(
                    "Provider readiness: {}\n",
                    match readiness {
                        util::ProviderReadiness::Ready => "ready",
                        util::ProviderReadiness::NeedsKey => "needs an API key",
                        util::ProviderReadiness::Unsupported => "unsupported provider",
                    }
                ));
                secrets_card = secrets_card.child(
                    div()
                        .font_family(theme::MONO_FONT)
                        .text_size(px(11.5))
                        .line_height(relative(1.5))
                        .text_color(rgb(theme::ON_SURFACE_VARIANT))
                        .child(details),
                );
            }
            column = column.child(secrets_card);
        }

        screen.child(
            div()
                .id("settings-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(28.0))
                .pb(px(24.0))
                .child(column),
        )
    }
}

/// Whether the model filter hides every fetched model.
fn showing_empty(models: &[String], filter: &str) -> bool {
    !models.is_empty()
        && !models
            .iter()
            .any(|model| filter.is_empty() || model.to_lowercase().contains(filter))
}

fn friendly_prompt_error(message: &str) -> String {
    if message.starts_with("prompt_cap_reached:") {
        "Saved prompts are capped at twelve. Remove one before adding another.".to_owned()
    } else if message.starts_with("empty_prompt:") {
        "A prompt needs a title and a body.".to_owned()
    } else {
        message.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_state_loads_the_active_provider_and_connection_fields() {
        let mut settings = AppSettings::empty();
        settings.active_provider = "anthropic".to_owned();
        let mut config = ProviderConfig::defaults("anthropic");
        config.base_url = "https://proxy.example".to_owned();
        config.model = "claude-test".to_owned();
        settings.providers.push(config);
        settings.context_threshold = Some(12_000);
        settings.typeset_formulas = false;
        settings.calibre_url = Some("http://calibre.local:8080".to_owned());
        settings.calibre_username = Some("reader".to_owned());
        settings.zotero_user_id = Some("12345".to_owned());
        settings.zotero_base_url = "https://zotero.example".to_owned();
        settings.marketplace_url = Some("https://skills.example/catalog.json".to_owned());
        settings.device_id = "device-1".to_owned();

        let state = SettingsState::from_settings(&settings);
        assert_eq!(state.selected_provider, "anthropic");
        assert_eq!(state.base_url, "https://proxy.example");
        assert_eq!(state.model, "claude-test");
        assert_eq!(state.threshold_text, "12000");
        assert_eq!(state.calibre_url, "http://calibre.local:8080");
        assert_eq!(state.calibre_username, "reader");
        assert_eq!(state.zotero_user_id, "12345");
        assert_eq!(state.zotero_base_url, "https://zotero.example");
        assert_eq!(state.marketplace_url, "https://skills.example/catalog.json");
        assert_eq!(state.device_id, "device-1");
        // Secrets are never pre-filled into editable inputs.
        assert!(state.api_key.is_empty());
        assert!(state.calibre_password.is_empty());
        assert!(state.zotero_api_key.is_empty());
        assert!(state.editing_prompt.is_none());
        assert!(state.available_models.is_empty());
    }

    #[test]
    fn settings_state_uses_defaults_when_provider_fields_are_missing() {
        let mut settings = AppSettings::empty();
        settings.active_provider = "openai".to_owned();
        let state = SettingsState::from_settings(&settings);
        let defaults = ProviderConfig::defaults("openai");
        assert_eq!(state.base_url, defaults.base_url);
        assert_eq!(state.model, defaults.model);
        assert!(state.threshold_text.is_empty());
        assert_eq!(
            state.zotero_base_url,
            crate::models::DEFAULT_ZOTERO_BASE_URL
        );
    }

    #[test]
    fn prompt_errors_get_readable_messages() {
        assert!(
            friendly_prompt_error("prompt_cap_reached: you can keep at most twelve")
                .starts_with("Saved prompts are capped at twelve.")
        );
        assert!(friendly_prompt_error("empty_prompt: needs a title")
            .starts_with("A prompt needs a title and a body."));
        assert_eq!(friendly_prompt_error("something else"), "something else");
    }
    #[test]
    fn dirty_state_tracks_fields_switches_and_prompt_edits() {
        let mut settings = AppSettings::empty();
        settings.device_id = "device-1".to_owned();
        let clean = SettingsState::from_settings(&settings);
        assert!(!clean.is_dirty(&settings, &[]));

        let mut provider_edit = SettingsState::from_settings(&settings);
        provider_edit.base_url.push_str("/v2");
        assert!(provider_edit.is_dirty(&settings, &[]));

        let mut key_edit = SettingsState::from_settings(&settings);
        key_edit.api_key = "sk-new".to_owned();
        assert!(key_edit.is_dirty(&settings, &[]));

        let mut device_edit = SettingsState::from_settings(&settings);
        device_edit.device_id = "device-2".to_owned();
        assert!(device_edit.is_dirty(&settings, &[]));

        let mut prompt_edit = SettingsState::from_settings(&settings);
        prompt_edit.prompt_title = "Summarise".to_owned();
        assert!(prompt_edit.is_dirty(&settings, &[]));

        let prompt = Prompt {
            id: "p1".to_owned(),
            title: "Tone".to_owned(),
            body: "Be terse.".to_owned(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        let mut existing = SettingsState::from_settings(&settings);
        existing.editing_prompt = Some("p1".to_owned());
        existing.prompt_title = "Tone".to_owned();
        existing.prompt_body = "Be terse.".to_owned();
        assert!(!existing.is_dirty(&settings, std::slice::from_ref(&prompt)));
        existing.prompt_body.push_str(" Now.");
        assert!(existing.is_dirty(&settings, &[prompt]));
    }
}
