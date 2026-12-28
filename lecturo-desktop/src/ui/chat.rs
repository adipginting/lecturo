//! Docked chat panel: drafts/conversations, streaming sends, compaction,
//! prompt chips, and Markdown/TeX rendering.

use std::sync::Arc;

use gpui::{img, relative, FontStyle, FontWeight, StyledText, TextRun, UnderlineStyle};

use super::markdown::{self, Block, Inline};
use super::*;
use lecturo_domain::find_provider;

impl DesktopApp {
    pub(super) fn refresh_prompts(&mut self) {
        self.saved_prompts = self.prompts_service.list().unwrap_or_default();
    }

    // ---- Panel state ------------------------------------------------------

    pub(super) fn open_conversation_in_panel(&mut self, conversation: Conversation) {
        let provider = conversation.provider.clone();
        self.panel_open = true;
        self.panel.conversation = Some(conversation.clone());
        self.panel.provider = provider.clone();
        self.panel.input.clear();
        self.panel.status.clear();
        self.panel.busy = false;
        self.panel.streaming.clear();
        self.panel.pending_user = None;
        self.panel.failed_send = None;
        self.panel.renaming = false;
        self.panel.rename_text = conversation.title.clone();
        // Like the C# panel, opening a conversation selects its provider and
        // persists it as the active provider.
        let _ = self.settings.set_active_provider(&provider);
        if let Ok(settings) = self.settings.load() {
            self.settings_data = settings;
        }
        self.reload_panel_messages(&conversation.id);
        self.active_field = Some(Field::ChatComposer);
    }

    pub(super) fn clear_panel(&mut self) {
        let provider = self.current_provider();
        self.panel = ChatPanelState::empty(provider);
    }

    pub(super) fn reload_panel_messages(&mut self, conversation_id: &str) {
        self.panel.messages = self
            .chat
            .chats()
            .list_messages(conversation_id)
            .unwrap_or_default();
        self.panel.conversation = self
            .chat
            .chats()
            .get_conversation(conversation_id)
            .ok()
            .flatten();
        if self.panel.conversation.is_none() {
            self.panel.messages.clear();
        }
        self.panel_scroll.scroll_to_bottom();
    }

    // ---- Sending ----------------------------------------------------------

    pub(super) fn send_from_composer(&mut self, cx: &mut Context<Self>) {
        let text = self.panel.input.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if self.panel.conversation.is_none() {
            self.panel.status = "Capture an excerpt or start a conversation first.".to_owned();
            cx.notify();
            return;
        }
        if self.panel.busy {
            return;
        }
        self.panel.input.clear();
        self.start_panel_send(text, cx);
    }

    /// Sends `text` in the panel's open conversation. Used by the composer and
    /// by ADR 0005's append-to-open-conversation path.
    pub(super) fn start_panel_send(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(conversation) = self.panel.conversation.clone() else {
            self.panel.status = "Capture an excerpt or start a conversation first.".to_owned();
            cx.notify();
            return;
        };
        if self.panel.busy {
            self.panel.input = text;
            cx.notify();
            return;
        }
        let provider = self.panel.provider.clone();
        let Some(info) = find_provider(&provider) else {
            self.panel.status = format!("Unknown provider '{provider}'.");
            cx.notify();
            return;
        };
        if !info.supported {
            self.panel.status = format!("{} has no public chat API.", info.label);
            cx.notify();
            return;
        }
        self.panel.busy = true;
        self.panel.status.clear();
        self.panel.streaming.clear();
        self.panel.failed_send = None;
        self.panel.renaming = false;
        self.panel.pending_user = Some(text.clone());
        let chat = Arc::clone(&self.chat);
        let tx = self.task_tx.clone();
        let conversation_id = conversation.id.clone();
        let provider_for_thread = provider.clone();
        std::thread::spawn(move || {
            let result = {
                let mut on_delta = |delta: &str| {
                    let _ = tx.send(TaskMessage::ChatDelta {
                        conversation_id: conversation_id.clone(),
                        delta: delta.to_owned(),
                    });
                };
                chat.send_streaming(&conversation_id, &provider_for_thread, &text, &mut on_delta)
            }
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::ChatDone {
                conversation_id,
                provider: provider_for_thread,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_panel_send(
        &mut self,
        conversation_id: &str,
        provider: &str,
        result: Result<SendOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        self.refresh_chat_lists();
        let current = self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == conversation_id);
        if current {
            self.panel.busy = false;
            self.panel.streaming.clear();
            self.panel.pending_user = None;
            match result {
                Ok(outcome) => {
                    if let Some(error) = outcome.error {
                        self.panel.status = error.clone();
                        self.panel.failed_send = Some(FailedSend {
                            conversation_id: conversation_id.to_owned(),
                            provider: provider.to_owned(),
                            error,
                        });
                    } else {
                        self.panel.failed_send = None;
                        self.panel.status.clear();
                        self.status = format!("Replied · {}", outcome.title);
                    }
                }
                Err(error) => {
                    self.panel.status = format!("Chat failed: {error}");
                    self.panel.failed_send = Some(FailedSend {
                        conversation_id: conversation_id.to_owned(),
                        provider: provider.to_owned(),
                        error,
                    });
                }
            }
            self.reload_panel_messages(conversation_id);
            if let Some(conversation) = self.panel.conversation.clone() {
                self.panel.provider = conversation.provider.clone();
                self.panel.rename_text = conversation.title.clone();
            }
        }
        cx.notify();
    }

    pub(super) fn retry_panel_send(&mut self, cx: &mut Context<Self>) {
        let Some(failed) = self.panel.failed_send.clone() else {
            return;
        };
        if self.panel.busy {
            return;
        }
        let current_id = self
            .panel
            .conversation
            .as_ref()
            .map(|conversation| conversation.id.clone());
        if current_id.as_deref() != Some(failed.conversation_id.as_str()) {
            self.panel.failed_send = None;
            cx.notify();
            return;
        }
        self.panel.busy = true;
        self.panel.status.clear();
        self.panel.streaming.clear();
        self.panel.pending_user = self
            .panel
            .messages
            .iter()
            .rev()
            .find(|message| {
                message.is_active()
                    && !message.is_summary
                    && message.role == lecturo_domain::MessageRole::User
            })
            .map(|message| message.text.clone());
        let chat = Arc::clone(&self.chat);
        let tx = self.task_tx.clone();
        let conversation_id = failed.conversation_id.clone();
        let provider = self.panel.provider.clone();
        std::thread::spawn(move || {
            let result = {
                let mut on_delta = |delta: &str| {
                    let _ = tx.send(TaskMessage::ChatDelta {
                        conversation_id: conversation_id.clone(),
                        delta: delta.to_owned(),
                    });
                };
                chat.retry_last_streaming(&conversation_id, &provider, &mut on_delta)
            }
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::ChatDone {
                conversation_id,
                provider,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn compact_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.busy {
            return;
        }
        let Some(conversation) = self.panel.conversation.clone() else {
            self.panel.status = "Open a conversation to compact.".to_owned();
            cx.notify();
            return;
        };
        let provider = self.panel.provider.clone();
        self.panel.busy = true;
        self.panel.status = "Compacting…".to_owned();
        self.panel.streaming.clear();
        let chat = Arc::clone(&self.chat);
        let tx = self.task_tx.clone();
        let conversation_id = conversation.id.clone();
        std::thread::spawn(move || {
            let result = chat
                .compact(&conversation_id, &provider)
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::CompactDone {
                conversation_id,
                provider,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_compact(
        &mut self,
        conversation_id: &str,
        _provider: &str,
        result: Result<CompactOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        self.refresh_chat_lists();
        let current = self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == conversation_id);
        if current {
            self.panel.busy = false;
            match result {
                Ok(outcome) => {
                    if outcome.nothing_to_compact() {
                        self.panel.status = "Nothing to compact yet.".to_owned();
                    } else if let Some(error) = outcome.error {
                        self.panel.status = error;
                    } else {
                        self.panel.status = "Conversation compacted.".to_owned();
                        self.reload_panel_messages(conversation_id);
                    }
                }
                Err(error) => {
                    self.panel.status = format!("Compact failed: {error}");
                }
            }
        }
        cx.notify();
    }

    // ---- Rename, discard, provider, prompts -------------------------------

    pub(super) fn commit_panel_rename(&mut self, cx: &mut Context<Self>) {
        let Some(conversation) = self.panel.conversation.clone() else {
            self.panel.renaming = false;
            return;
        };
        let name = self.panel.rename_text.clone();
        match self.chat.rename(&conversation.id, &name) {
            Ok(Some(updated)) => {
                self.panel.conversation = Some(updated.clone());
                self.panel.rename_text = updated.title.clone();
                self.panel.renaming = false;
                self.panel.status.clear();
                self.refresh_chat_lists();
            }
            Ok(None) => {
                self.panel.renaming = false;
                self.panel.status = "A title needs at least one letter or digit.".to_owned();
            }
            Err(error) => {
                self.panel.status = format!("Rename failed: {error:#}");
            }
        }
        self.active_field = Some(Field::ChatComposer);
        cx.notify();
    }

    pub(super) fn discard_panel_conversation(&mut self, cx: &mut Context<Self>) {
        let Some(conversation) = self.panel.conversation.clone() else {
            return;
        };
        if let Err(error) = self.chat.chats().delete_conversation(&conversation.id) {
            self.panel.status = format!("Could not discard: {error:#}");
            cx.notify();
            return;
        }
        self.clear_panel();
        self.refresh_chat_lists();
        self.status = format!("Discarded “{}”.", conversation.title);
        cx.notify();
    }

    pub(super) fn select_panel_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        let Some(info) = find_provider(&provider) else {
            return;
        };
        if !info.supported {
            self.panel.status = format!("{} has no public chat API.", info.label);
            cx.notify();
            return;
        }
        let model = self.provider_model(&provider);
        let _ = self.settings.set_active_provider(&provider);
        if let Ok(settings) = self.settings.load() {
            self.settings_data = settings;
        }
        self.panel.provider = provider.clone();
        if let Some(conversation) = self.panel.conversation.clone() {
            let _ =
                self.chat
                    .chats()
                    .set_conversation_provider(&conversation.id, &provider, &model);
            self.reload_panel_messages(&conversation.id);
        }
        self.panel.status.clear();
        cx.notify();
    }

    pub(super) fn apply_prompt_chip(&mut self, prompt: Prompt, cx: &mut Context<Self>) {
        if let Some(conversation) = self.panel.conversation.clone() {
            if conversation.is_draft() {
                match self.chat.apply_prompt(&conversation.id, Some(&prompt.id)) {
                    Ok(Some(updated)) => {
                        self.panel.conversation = Some(updated.clone());
                        self.panel.rename_text = updated.title.clone();
                        self.panel.status =
                            format!("Prompt “{}” applied to this draft.", prompt.title);
                        self.refresh_chat_lists();
                    }
                    Ok(None) => {
                        self.panel.status = "The draft no longer exists.".to_owned();
                        self.clear_panel();
                    }
                    Err(error) => {
                        self.panel.status = format!("Could not apply prompt: {error:#}");
                    }
                }
            } else {
                if !self.panel.input.trim().is_empty() && !self.panel.input.ends_with('\n') {
                    self.panel.input.push_str("\n\n");
                }
                self.panel.input.push_str(&prompt.body);
                self.active_field = Some(Field::ChatComposer);
                self.panel.status = format!("Prompt “{}” added to the composer.", prompt.title);
            }
            cx.notify();
            return;
        }
        let document_id = self
            .selected_doc
            .as_ref()
            .map(|document| document.id.clone());
        let provider = self.current_provider();
        match self.chat.create_draft_with_prompt(
            document_id.as_deref(),
            None,
            None,
            "",
            &provider,
            Some(&prompt.id),
        ) {
            Ok(conversation) => {
                self.panel_open = true;
                self.open_conversation_in_panel(conversation);
                self.panel.status = format!("New draft with prompt “{}”.", prompt.title);
            }
            Err(error) => {
                self.panel.status = format!("Could not create draft: {error:#}");
            }
        }
        cx.notify();
    }

    // ---- Rendering helpers ------------------------------------------------

    fn excerpt_meta(&self, conversation: &Conversation) -> String {
        let source = conversation
            .document_id
            .as_ref()
            .and_then(|id| self.doc_titles.get(id).cloned())
            .unwrap_or_else(|| "Unknown document".to_owned());
        if conversation.has_image() {
            return format!("{source} · screenshot");
        }
        if conversation.locator.trim().is_empty() {
            return source;
        }
        let is_pdf = conversation
            .document_id
            .as_ref()
            .and_then(|id| self.documents.iter().find(|document| &document.id == id))
            .is_some_and(|document| document.format == DocumentFormat::Pdf);
        if is_pdf {
            format!("{source} · page {}", conversation.locator)
        } else {
            format!("{source} · chapter {}", conversation.locator)
        }
    }

    fn prompt_chips(&self, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().flex_row().flex_wrap().gap_2();
        for prompt in &self.saved_prompts {
            let prompt = prompt.clone();
            row = row.child(
                widgets::chip(
                    SharedString::from(format!("prompt-chip-{}", prompt.id)),
                    prompt.title.clone(),
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_field = Some(Field::ChatComposer);
                    this.focus_handle.focus(window, cx);
                    this.apply_prompt_chip(prompt.clone(), cx);
                })),
            );
        }
        row
    }

    pub(super) fn render_chat_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div()
            .id("chat-panel")
            .w(px(400.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::SURFACE))
            .border_l_1()
            .border_color(rgb(theme::OUTLINE_VARIANT));

        let conversation = self.panel.conversation.clone();
        let mode_label = match &conversation {
            Some(conversation) if conversation.is_draft() => "DRAFT",
            Some(_) => "CONVERSATION",
            None => "CHAT",
        };

        let mut header_actions = div().flex().flex_row().items_center().gap_1();
        if conversation.is_some() {
            header_actions = header_actions
                .child(
                    widgets::ghost_button("panel-compact", "Compact").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.compact_panel(cx);
                        },
                    )),
                )
                .child(
                    widgets::ghost_button("panel-rename", "Rename").on_click(cx.listener(
                        |this, _, window, cx| {
                            if let Some(conversation) = this.panel.conversation.clone() {
                                this.panel.rename_text = conversation.title.clone();
                                this.panel.renaming = true;
                                this.active_field = Some(Field::PanelRename);
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }
                        },
                    )),
                );
            if conversation
                .as_ref()
                .is_some_and(|conversation| conversation.is_draft())
            {
                header_actions = header_actions.child(
                    widgets::ghost_button("panel-discard", "Discard").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.discard_panel_conversation(cx);
                        },
                    )),
                );
            }
        }
        header_actions = header_actions.child(
            widgets::ghost_button("panel-collapse", "✕").on_click(cx.listener(|this, _, _, cx| {
                this.panel_open = false;
                this.active_field = None;
                cx.notify();
            })),
        );

        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .border_b_1()
                .border_color(rgb(theme::OUTLINE_VARIANT))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(theme::ON_SURFACE_VARIANT))
                                .child(mode_label),
                        )
                        .child(header_actions),
                ),
        );

        if let Some(conversation) = &conversation {
            if self.panel.renaming {
                panel = panel.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .pb_2()
                        .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                            cx,
                            Field::PanelRename,
                            &self.panel.rename_text,
                            "Conversation title",
                            34.0,
                        )))
                        .child(
                            widgets::primary_button("panel-rename-save", "Save").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.commit_panel_rename(cx);
                                }),
                            ),
                        )
                        .child(
                            widgets::ghost_button("panel-rename-cancel", "Cancel").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.panel.renaming = false;
                                    this.panel.rename_text = this
                                        .panel
                                        .conversation
                                        .as_ref()
                                        .map(|conversation| conversation.title.clone())
                                        .unwrap_or_default();
                                    this.active_field = Some(Field::ChatComposer);
                                    this.focus_handle.focus(window, cx);
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            } else {
                panel = panel.child(
                    div()
                        .px_3()
                        .pb_2()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::ON_SURFACE))
                        .line_clamp(2)
                        .child(conversation.title.clone()),
                );
            }
            let usage = self.chat.context_usage(conversation, &self.panel.messages);
            panel = panel.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .pb_2()
                    .child(widgets::meta(self.excerpt_meta(conversation)))
                    .child(widgets::meta(format!(
                        "{} / {}",
                        util::format_tokens(usage.estimated_tokens),
                        util::format_tokens(usage.budget)
                    ))),
            );
        }

        // Provider switching + model label.
        let mut providers_row = div().flex().flex_row().flex_wrap().gap_2().px_3().pb_1();
        for provider in lecturo_domain::providers_in_order()
            .into_iter()
            .filter(|provider| provider.supported)
        {
            let selected = self.panel.provider == provider.id;
            let id = SharedString::from(format!("panel-provider-{}", provider.id));
            let provider_id = provider.id.to_owned();
            providers_row =
                providers_row.child(widgets::chip(id, provider.label, selected).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.select_panel_provider(provider_id.clone(), cx);
                    }),
                ));
        }
        let panel_provider = self.panel.provider.clone();
        panel = panel.child(providers_row).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_3()
                .pb_2()
                .child(widgets::meta(format!(
                    "Model · {}",
                    self.provider_model(&panel_provider)
                )))
                .child(
                    widgets::ghost_button("panel-open-settings", "Model settings").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.go_to(Screen::Settings, cx);
                        }),
                    ),
                ),
        );

        if conversation.is_none() {
            panel = panel.child(
                div()
                    .id("panel-empty-body")
                    .flex()
                    .flex_col()
                    .gap_3()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p_3()
                    .child(widgets::meta(
                        "Select text or crop a region to start a draft, or open a conversation from Chats.",
                    ))
                    .when(!self.saved_prompts.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(theme::ON_SURFACE_VARIANT))
                                        .child("START WITH A SAVED PROMPT"),
                                )
                                .child(self.prompt_chips(cx)),
                        )
                    })
                    .child(
                        widgets::ghost_button("panel-open-chats", "Open Chats").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.go_to(Screen::Chats, cx);
                            }),
                        ),
                    ),
            );
            return panel;
        }

        let conversation = conversation.expect("checked above");
        // Original excerpt / screenshot context card.
        let mut context_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .mx_3()
            .mb_2()
            .rounded(px(14.0))
            .bg(rgb(theme::SURFACE_LOW))
            .border_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::ON_SURFACE_VARIANT))
                    .child(if conversation.has_image() {
                        "ORIGINAL SCREENSHOT"
                    } else {
                        "ORIGINAL EXCERPT"
                    }),
            );
        if let Some(path) = &conversation.context_image_path {
            if std::path::Path::new(path).is_file() {
                context_card = context_card.child(
                    img(path.clone())
                        .max_h(px(160.0))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(theme::OUTLINE_VARIANT)),
                );
            }
        }
        if !conversation.excerpt_text.trim().is_empty() {
            context_card = context_card.child(
                div()
                    .font_family(theme::SERIF_FONT)
                    .text_size(px(14.0))
                    .line_height(relative(1.45))
                    .text_color(rgb(theme::INK))
                    .child(util::preview(&conversation.excerpt_text, 600)),
            );
        }
        panel = panel.child(context_card);

        let typeset = self.settings_data.typeset_formulas;
        let mut messages = div()
            .id("chat-history")
            .track_scroll(&self.panel_scroll)
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px_3()
            .pb_2();
        for message in &self.panel.messages {
            messages = messages.child(self.message_bubble(message, typeset));
        }
        if let Some(pending) = &self.panel.pending_user {
            messages = messages.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(14.0))
                    .bg(rgb(theme::SECONDARY_CONTAINER))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::MUTED))
                                    .child("YOU"),
                            )
                            .child(widgets::meta("Sending…")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(relative(1.5))
                            .text_color(rgb(theme::ON_SECONDARY_CONTAINER))
                            .child(pending.clone()),
                    ),
            );
        }
        if self.panel.busy {
            let mut bubble = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded(px(14.0))
                .bg(rgb(theme::WHITE))
                .border_1()
                .border_color(rgb(theme::OUTLINE_VARIANT))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::MUTED))
                        .child("ASSISTANT"),
                );
            if self.panel.streaming.trim().is_empty() {
                bubble = bubble.child(widgets::meta("…thinking"));
            } else {
                bubble = bubble.child(self.render_markdown_blocks(&self.panel.streaming, typeset));
            }
            messages = messages.child(bubble);
        }
        if self.panel.messages.is_empty() && self.panel.pending_user.is_none() && !self.panel.busy {
            messages = messages.child(widgets::meta(
                "Type a question below, or pick a saved prompt chip to send it.",
            ));
        }
        panel = panel.child(messages);

        if let Some(failed) = &self.panel.failed_send {
            if failed.conversation_id == conversation.id {
                panel = panel.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .pb_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(widgets::notice(&failed.error, true)),
                        )
                        .child(widgets::primary_button("panel-retry", "Retry").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.retry_panel_send(cx);
                            }),
                        )),
                );
            }
        }

        // Composer, prompt chips and send.
        let mut composer = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .bg(rgb(theme::SURFACE_LOW));
        if !self.saved_prompts.is_empty() {
            composer = composer.child(self.prompt_chips(cx));
        }
        composer = composer
            .child(self.field_view(
                cx,
                Field::ChatComposer,
                &self.panel.input,
                "Ask about the excerpt… (Enter to send)",
                72.0,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(widgets::meta("Enter sends · Shift+Enter adds a line"))
                    .child(
                        widgets::primary_button(
                            "panel-send",
                            if self.panel.busy {
                                "Sending…"
                            } else {
                                "Send"
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send_from_composer(cx);
                        })),
                    ),
            );
        if !self.panel.status.is_empty() {
            composer = composer.child(widgets::notice(
                &self.panel.status,
                util::looks_like_error(&self.panel.status),
            ));
        }
        panel.child(composer)
    }

    fn message_bubble(&self, message: &Message, typeset: bool) -> Div {
        let is_user = message.role == lecturo_domain::MessageRole::User;
        let is_summary = message.is_summary;
        let role = if is_summary {
            "SUMMARY"
        } else if is_user {
            "YOU"
        } else {
            "ASSISTANT"
        };
        let background = if is_summary {
            theme::PRIMARY_CONTAINER
        } else if is_user {
            theme::SECONDARY_CONTAINER
        } else {
            theme::WHITE
        };
        let mut bubble = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(14.0))
            .bg(rgb(background))
            .border_1()
            .border_color(rgb(if is_summary {
                theme::PRIMARY_CONTAINER
            } else {
                theme::OUTLINE_VARIANT
            }))
            .when(message.superseded, |this| this.opacity(0.45))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::MUTED))
                            .child(role),
                    )
                    .when(message.superseded, |this| {
                        this.child(widgets::badge(
                            "superseded",
                            theme::SURFACE_HIGH,
                            theme::ON_SURFACE_VARIANT,
                        ))
                    })
                    .child(div().flex_1())
                    .child(widgets::meta(util::time_label(message.created_at))),
            );
        if let Some(path) = &message.image_path {
            if std::path::Path::new(path).is_file() {
                bubble = bubble.child(
                    img(path.clone())
                        .max_h(px(180.0))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(theme::OUTLINE_VARIANT)),
                );
            }
        }
        if !message.text.trim().is_empty() {
            if is_user {
                bubble = bubble.child(
                    div()
                        .text_size(px(14.0))
                        .line_height(relative(1.5))
                        .text_color(rgb(theme::ON_SECONDARY_CONTAINER))
                        .child(message.text.clone()),
                );
            } else {
                let typeset_message = typeset && markdown::contains_math(&message.text);
                bubble = bubble.child(self.render_markdown_blocks(&message.text, typeset_message));
            }
        }
        bubble
    }

    // ---- Markdown / maths rendering ---------------------------------------

    fn render_markdown_blocks(&self, markdown_text: &str, typeset: bool) -> Div {
        let mut container = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .text_size(px(14.0))
            .line_height(relative(1.5))
            .text_color(rgb(theme::INK));
        for block in markdown::parse_markdown(markdown_text) {
            container = container.child(self.render_markdown_block(&block, typeset));
        }
        container
    }

    fn render_markdown_block(&self, block: &Block, typeset: bool) -> Div {
        match block {
            Block::Heading { level, content } => {
                let size = match level {
                    1 => 20.0,
                    2 => 17.5,
                    3 => 15.5,
                    _ => 14.5,
                };
                div()
                    .pt_1()
                    .text_size(px(size))
                    .line_height(relative(1.3))
                    .text_color(rgb(theme::INK))
                    .child(inline_styled(
                        content,
                        typeset,
                        theme::UI_FONT,
                        FontWeight::SEMIBOLD,
                    ))
            }
            Block::Paragraph(content) => div().child(inline_styled(
                content,
                typeset,
                theme::UI_FONT,
                FontWeight::NORMAL,
            )),
            Block::Bullets(items) => {
                let mut column = div().flex().flex_col().gap_1().pl_1();
                for item in items {
                    column = column.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_2()
                            .child(div().text_color(rgb(theme::PRIMARY)).child("•"))
                            .child(div().flex_1().min_w(px(0.0)).child(inline_styled(
                                item,
                                typeset,
                                theme::UI_FONT,
                                FontWeight::NORMAL,
                            ))),
                    );
                }
                column
            }
            Block::Ordered(items) => {
                let mut column = div().flex().flex_col().gap_1().pl_1();
                for (number, item) in items {
                    column = column.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .text_color(rgb(theme::PRIMARY))
                                    .child(format!("{number}.")),
                            )
                            .child(div().flex_1().min_w(px(0.0)).child(inline_styled(
                                item,
                                typeset,
                                theme::UI_FONT,
                                FontWeight::NORMAL,
                            ))),
                    );
                }
                column
            }
            Block::Quote(content) => div()
                .pl_3()
                .border_l_1()
                .border_color(rgb(theme::OUTLINE))
                .text_color(rgb(theme::ON_SURFACE_VARIANT))
                .child(inline_styled(
                    content,
                    typeset,
                    theme::UI_FONT,
                    FontWeight::NORMAL,
                )),
            Block::Code { lang, text } => {
                let mut column = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(theme::SURFACE_CONTAINER))
                    .border_1()
                    .border_color(rgb(theme::OUTLINE_VARIANT));
                if let Some(lang) = lang {
                    column = column.child(widgets::meta(lang.clone()));
                }
                column.child(
                    div()
                        .font_family(theme::MONO_FONT)
                        .text_size(px(12.0))
                        .line_height(relative(1.4))
                        .text_color(rgb(theme::INK))
                        .child(text.clone()),
                )
            }
            Block::Math(source) => {
                let shown = if typeset {
                    markdown::simplify_tex(source)
                } else {
                    format!("$${source}$$")
                };
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(theme::PRIMARY_CONTAINER))
                    .child(
                        div()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(14.0))
                            .text_color(rgb(theme::ON_PRIMARY_CONTAINER))
                            .child(shown),
                    )
            }
            Block::Rule => div().w_full().h(px(1.0)).bg(rgb(theme::OUTLINE_VARIANT)),
        }
    }
}

/// Builds GPUI styled text from parsed inline spans. Bold/italic map to font
/// weight/style, code and maths to monospace with a tinted background, links
/// to primary + underline (the URL is shown in parentheses because GPUI text
/// runs cannot open links themselves).
fn inline_styled(
    spans: &[Inline],
    typeset: bool,
    family: &'static str,
    base_weight: FontWeight,
) -> StyledText {
    let mut text = String::new();
    let mut runs: Vec<TextRun> = Vec::new();
    for span in spans {
        match span {
            Inline::Text {
                text: value,
                bold,
                italic,
            } => {
                text.push_str(value);
                let mut font = gpui::font(family);
                font.weight = if *bold { FontWeight::BOLD } else { base_weight };
                font.style = if *italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                };
                runs.push(TextRun {
                    len: value.len(),
                    font,
                    color: rgb(theme::INK).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::Code(value) => {
                text.push_str(value);
                runs.push(TextRun {
                    len: value.len(),
                    font: gpui::font(theme::MONO_FONT),
                    color: rgb(theme::INK).into(),
                    background_color: Some(rgb(theme::SURFACE_CONTAINER).into()),
                    underline: None,
                    strikethrough: None,
                });
            }
            Inline::Link { text: label, url } => {
                let shown = if label == url {
                    label.clone()
                } else {
                    format!("{label} ({url})")
                };
                text.push_str(&shown);
                runs.push(TextRun {
                    len: shown.len(),
                    font: gpui::font(family),
                    color: rgb(theme::PRIMARY).into(),
                    background_color: None,
                    underline: Some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(rgb(theme::PRIMARY).into()),
                        wavy: false,
                    }),
                    strikethrough: None,
                });
            }
            Inline::Math(source) => {
                let shown = if typeset {
                    markdown::simplify_tex(source)
                } else {
                    format!("${source}$")
                };
                text.push_str(&shown);
                runs.push(TextRun {
                    len: shown.len(),
                    font: gpui::font(theme::MONO_FONT),
                    color: rgb(theme::ON_PRIMARY_CONTAINER).into(),
                    background_color: Some(rgb(theme::PRIMARY_CONTAINER).into()),
                    underline: None,
                    strikethrough: None,
                });
            }
        }
    }
    if text.is_empty() {
        return StyledText::new(" ");
    }
    StyledText::new(text).with_runs(runs)
}
