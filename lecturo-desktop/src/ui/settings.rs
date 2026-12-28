//! Settings screen: provider configuration, API keys (via the secret store),
//! servers, prompts, marketplace URL and the device id.

use lecturo_domain::find_provider;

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
            status: String::new(),
        }
    }
}

fn optional(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

impl DesktopApp {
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
        self.settings_state.status.clear();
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
            }
            Err(error) => {
                self.settings_state.status = format!("Could not save {label}: {error:#}");
            }
        }
        cx.notify();
    }

    pub(super) fn clear_provider_key(&mut self, cx: &mut Context<Self>) {
        let provider = self.settings_state.selected_provider.clone();
        match self.settings.clear_api_key(&provider) {
            Ok(()) => {
                self.settings_state.api_key.clear();
                self.settings_state.status = "API key cleared.".to_owned();
            }
            Err(error) => {
                self.settings_state.status = format!("Could not clear the API key: {error:#}");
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
            }
            Err(error) => {
                self.settings_state.status = format!("Could not save servers: {error:#}");
            }
        }
        cx.notify();
    }

    pub(super) fn clear_server_secret(&mut self, name: &'static str, cx: &mut Context<Self>) {
        match self.settings.delete_secret(name) {
            Ok(()) => {
                if name == crate::models::SECRET_CALIBRE_PASSWORD {
                    self.settings_state.calibre_password.clear();
                } else {
                    self.settings_state.zotero_api_key.clear();
                }
                self.settings_state.status = "Secret cleared.".to_owned();
            }
            Err(error) => {
                self.settings_state.status = format!("Could not clear the secret: {error:#}");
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
            }
            Err(error) => {
                self.settings_state.status =
                    format!("Could not save the marketplace URL: {error:#}");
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
            }
            Err(error) => {
                self.settings_state.status = format!("Could not save the device id: {error:#}");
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
            self.settings_state.status = format!("{} has no public model API.", info.label);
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
                self.settings_state.status = format!("Could not fetch models: {error}");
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
                self.settings_state.status =
                    format!("Could not save the vision override: {error:#}");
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
                self.settings_state.status =
                    format!("Could not save the formula toggle: {error:#}");
            }
        }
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
        self.active_field = Some(Field::PromptTitle);
        self.settings_state.status.clear();
        cx.notify();
    }

    pub(super) fn edit_prompt(&mut self, prompt: &Prompt, cx: &mut Context<Self>) {
        self.settings_state.editing_prompt = Some(prompt.id.clone());
        self.settings_state.prompt_title = prompt.title.clone();
        self.settings_state.prompt_body = prompt.body.clone();
        self.active_field = Some(Field::PromptTitle);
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
                self.settings_state.status = friendly_prompt_error(&format!("{error:#}"));
            }
        }
        cx.notify();
    }

    pub(super) fn delete_prompt(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.prompts_service.delete(id) {
            Ok(()) => {
                if self.settings_state.editing_prompt.as_deref() == Some(id) {
                    self.settings_state.editing_prompt = None;
                    self.settings_state.prompt_title.clear();
                    self.settings_state.prompt_body.clear();
                }
                self.settings_state.status = "Prompt deleted.".to_owned();
                self.refresh_prompts();
            }
            Err(error) => {
                self.settings_state.status = format!("Could not delete the prompt: {error:#}");
            }
        }
        cx.notify();
    }

    // ---- Rendering --------------------------------------------------------

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = div().flex().flex_col().gap_4().w_full().max_w(px(920.0));

        // Secrets status.
        let mut stored_keys = Vec::new();
        for provider in lecturo_domain::providers_in_order() {
            if provider.requires_key && self.settings.has_api_key(provider.id).unwrap_or(false) {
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
        let mut secrets_card = widgets::panel_card().child(
            div()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme::ON_SURFACE_VARIANT))
                .child("SECRETS"),
        );
        if let Some(warning) = self.secrets.warning() {
            secrets_card = secrets_card.child(widgets::notice(&warning, true));
        }
        secrets_card = secrets_card
            .child(widgets::meta(format!(
                "Secret backend: {}",
                self.secrets.backend()
            )))
            .child(widgets::meta(if stored_keys.is_empty() {
                "No API keys or server secrets are stored yet.".to_owned()
            } else {
                format!("Stored: {}.", stored_keys.join(", "))
            }));
        column = column.child(secrets_card);

        // Provider card.
        let provider = self.settings_state.selected_provider.clone();
        let info = find_provider(&provider);
        let label = info
            .map(|provider| provider.label.to_owned())
            .unwrap_or_else(|| provider.clone());
        let supports_key = info.map(|info| info.requires_key).unwrap_or(true);
        let supported = info.map(|info| info.supported).unwrap_or(false);
        let effective_model = self.settings_effective_model();
        let has_key = self.settings.has_api_key(&provider).unwrap_or(false);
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

        let mut provider_card = widgets::card().child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(format!("Chat provider · {label}")),
        );
        let mut provider_chips = div().flex().flex_row().flex_wrap().gap_2();
        for candidate in lecturo_domain::providers_in_order() {
            let selected = candidate.id == provider;
            let id = SharedString::from(format!("settings-provider-{}", candidate.id));
            let candidate_id = candidate.id.to_owned();
            provider_chips =
                provider_chips.child(widgets::chip(id, candidate.label, selected).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.select_settings_provider(candidate_id.clone(), cx);
                    }),
                ));
        }
        provider_card = provider_card.child(provider_chips);
        if !supported {
            provider_card = provider_card.child(widgets::notice(
                &format!("{} has no callable public chat API (stub provider).", label),
                true,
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
                    .gap_2()
                    .child(
                        widgets::ghost_button(
                            "settings-fetch-models",
                            if self.settings_state.models_busy {
                                "Fetching models…"
                            } else {
                                "Fetch models"
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fetch_models_for_provider(cx);
                        })),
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
            let mut model_list = div()
                .id("settings-model-list")
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .max_h(px(150.0))
                .overflow_y_scroll();
            for (index, model) in self.settings_state.available_models.iter().enumerate() {
                let selected = self.settings_state.model.trim() == model.as_str();
                let model_for_click = model.clone();
                model_list = model_list.child(
                    widgets::chip(
                        SharedString::from(format!("settings-model-{index}")),
                        model.clone(),
                        selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_model(model_for_click.clone(), cx);
                    })),
                );
            }
            provider_card = provider_card.child(model_list);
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
                            this.child(
                                widgets::ghost_button("settings-clear-key", "Clear key").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.clear_provider_key(cx);
                                    }),
                                ),
                            )
                        }),
                );
            key_row = key_row.child(widgets::meta(
                "Keys are written to the OS secret store; leave blank to keep the saved key.",
            ));
            provider_card = provider_card.child(key_row);
        } else if provider == lecturo_domain::LECTURO_PROVIDER_ID {
            provider_card = provider_card.child(widgets::meta(
                "Lecturo Cloud answers without an API key; it identifies this install by the device id below.",
            ));
        }
        provider_card = provider_card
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
                    .flex_wrap()
                    .gap_2()
                    .child(
                        widgets::chip(
                            "settings-vision",
                            format!(
                                "Vision for {effective_model}: {}",
                                if vision_now { "yes" } else { "no" }
                            ),
                            vision_now,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_vision_override(cx);
                        })),
                    )
                    .child(widgets::meta(format!(
                        "Default for {provider}/{effective_model}: {}",
                        if vision_default { "yes" } else { "no" }
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        widgets::chip(
                            "settings-typeset",
                            format!(
                                "Typeset formulas: {}",
                                if self.settings_data.typeset_formulas {
                                    "on"
                                } else {
                                    "off"
                                }
                            ),
                            self.settings_data.typeset_formulas,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_typeset_formulas(cx);
                        })),
                    )
                    .child(widgets::meta(
                        "Approximate rendering: TeX is simplified to Unicode monospace, not full TeX layout.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        widgets::primary_button("settings-save-provider", "Save provider").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.save_provider_settings(cx);
                            }),
                        ),
                    ),
            );
        column = column.child(provider_card);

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
        let mut servers = widgets::card().child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Servers"),
        );
        servers = servers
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
                                this.child(
                                    widgets::ghost_button("settings-clear-calibre", "Clear")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_server_secret(
                                                crate::models::SECRET_CALIBRE_PASSWORD,
                                                cx,
                                            );
                                        })),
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
                                this.child(
                                    widgets::ghost_button("settings-clear-zotero", "Clear")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_server_secret(
                                                crate::models::SECRET_ZOTERO_API_KEY,
                                                cx,
                                            );
                                        })),
                                )
                            }),
                    ),
            )
            .child(
                widgets::primary_button("settings-save-servers", "Save servers").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.save_server_settings(cx);
                    }),
                ),
            );
        column = column.child(servers);

        // Skills marketplace card.
        column = column.child(
            widgets::card()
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
                            widgets::primary_button("settings-save-marketplace", "Save").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.save_marketplace_setting(cx);
                                }),
                            ),
                        ),
                )
                .child(widgets::meta(
                    "The Skills screen browses this catalog and installs skills locally.",
                )),
        );

        // Prompts card.
        let mut prompts_card = widgets::card().child(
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
                "No saved prompts yet. Prompt chips in the chat panel come from this list.",
            ));
        } else {
            for prompt in &self.saved_prompts {
                let editing =
                    self.settings_state.editing_prompt.as_deref() == Some(prompt.id.as_str());
                let edit_prompt = prompt.clone();
                let delete_id = prompt.id.clone();
                prompts_card = prompts_card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .p_3()
                        .rounded_md()
                        .bg(rgb(if editing {
                            theme::PRIMARY_CONTAINER
                        } else {
                            theme::WHITE
                        }))
                        .border_1()
                        .border_color(rgb(theme::OUTLINE_VARIANT))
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
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.edit_prompt(&edit_prompt, cx);
                                },
                            )),
                        )
                        .child(
                            widgets::ghost_button(
                                SharedString::from(format!("prompt-delete-{}", prompt.id)),
                                "Delete",
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.delete_prompt(&delete_id, cx);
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
        let mut editor = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(rgb(theme::SURFACE_LOW))
            .border_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .child(widgets::meta(editor_label));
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
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_prompt_editor(cx);
                        })),
                    )
                    .child(widgets::ghost_button("prompt-new", "New prompt").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.new_prompt_editor(cx);
                        }),
                    )),
            );
        prompts_card = prompts_card.child(editor);
        column = column.child(prompts_card);

        // Device id card.
        column = column.child(
            widgets::card()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Device id"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap_2()
                        .child(div().flex_1().min_w(px(0.0)).child(self.labeled_field(
                            cx,
                            "Installation device id (sent to Lecturo Cloud)",
                            Field::SettingsDeviceId,
                            &self.settings_state.device_id,
                            "UUIDv7",
                        )))
                        .child(
                            widgets::primary_button("settings-save-device", "Save").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.save_device_id(cx);
                                }),
                            ),
                        ),
                ),
        );

        div()
            .id("settings-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(self.screen_header(
                "Settings",
                "Providers, servers, prompts, skills marketplace and the installation identity.",
                "settings-chat-toggle",
                cx,
            ))
            .when(!self.settings_state.status.is_empty(), |this| {
                this.child(div().px(px(28.0)).pb(px(10.0)).child(widgets::notice(
                    &self.settings_state.status,
                    util::looks_like_error(&self.settings_state.status),
                )))
            })
            .child(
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

fn friendly_prompt_error(message: &str) -> String {
    if let Some(rest) = message.strip_prefix("prompt_cap_reached:") {
        format!("Saved prompts are capped at twelve.{}", rest)
    } else if let Some(rest) = message.strip_prefix("empty_prompt:") {
        format!("A prompt needs a title and a body.{}", rest)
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
}
