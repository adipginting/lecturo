//! Docked chat panel: drafts/conversations, streaming sends, compaction,
//! prompt chips, and Markdown/TeX rendering.

use std::sync::Arc;

use gpui::{img, relative, FontStyle, FontWeight, StyledText, TextRun, UnderlineStyle};

use super::markdown::{self, Block, Inline};
use super::widgets::FocusableControl;
use super::*;
use lecturo_domain::find_provider;

impl DesktopApp {
    pub(super) fn refresh_prompts(&mut self) {
        self.saved_prompts = self.prompts_service.list().unwrap_or_default();
    }

    // ---- Panel state ------------------------------------------------------

    pub(super) fn open_conversation_in_panel(&mut self, conversation: Conversation) {
        let previous_id = self
            .panel
            .conversation
            .as_ref()
            .filter(|previous| previous.id != conversation.id)
            .map(|previous| previous.id.clone());
        if let Some(previous_id) = previous_id {
            let text = self.panel.input.clone();
            self.save_composer_draft(&previous_id, &text);
        }
        if let Some(cancel) = self.panel.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let provider = conversation.provider.clone();
        self.panel_open = true;
        self.panel.conversation = Some(conversation.clone());
        self.panel.provider = provider.clone();
        self.panel.input = self.load_composer_draft(&conversation.id);
        self.panel.status.clear();
        self.panel.busy = false;
        self.panel.streaming.clear();
        self.panel.pending_user = None;
        self.panel.failed_send = None;
        self.panel.renaming = false;
        self.panel.rename_text = conversation.title.clone();
        self.panel.request_id += 1;
        self.panel.pinned = true;
        self.panel.unseen = false;
        self.panel_provider_menu_open = false;
        self.panel_prompt_menu_open = false;
        // Like the C# panel, opening a conversation selects its provider and
        // persists it as the active provider.
        let _ = self.settings.set_active_provider(&provider);
        if let Ok(settings) = self.settings.load() {
            self.settings_data = settings;
        }
        self.reload_panel_messages(&conversation.id);
        self.focus_after_render(&Field::ChatComposer.focus_key());
    }

    pub(super) fn clear_panel(&mut self) {
        if let Some(cancel) = self.panel.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let conversation_id = self
            .panel
            .conversation
            .as_ref()
            .map(|conversation| conversation.id.clone());
        if let Some(conversation_id) = conversation_id {
            let text = self.panel.input.clone();
            self.save_composer_draft(&conversation_id, &text);
        }
        let provider = self.current_provider();
        self.panel = ChatPanelState::empty(provider);
        self.panel_provider_menu_open = false;
        self.panel_prompt_menu_open = false;
        self.active_field = None;
        self.editor = None;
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
        let provider = self.panel.provider.clone();
        let has_key = self.settings.has_api_key(&provider).unwrap_or(false);
        match util::provider_readiness(&provider, has_key) {
            util::ProviderReadiness::Ready => {}
            util::ProviderReadiness::NeedsKey => {
                self.panel.status = format!(
                    "Add an API key for {} in Settings to send.",
                    util::provider_label(&provider)
                );
                cx.notify();
                return;
            }
            util::ProviderReadiness::Unsupported => {
                self.panel.status = format!(
                    "{} can't answer chats in Lecturo.",
                    util::provider_label(&provider)
                );
                cx.notify();
                return;
            }
        }
        let conversation_id = self
            .panel
            .conversation
            .as_ref()
            .map(|conversation| conversation.id.clone());
        self.panel.input.clear();
        if let Some(id) = conversation_id {
            self.forget_composer_draft(&id);
        }
        self.reload_editor_from_field();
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
            self.reload_editor_from_field();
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
            self.panel.status = format!("{} isn't available for chat in Lecturo.", info.label);
            cx.notify();
            return;
        }
        let has_key = self.settings.has_api_key(&provider).unwrap_or(false);
        match util::provider_readiness(&provider, has_key) {
            util::ProviderReadiness::Ready => {}
            util::ProviderReadiness::NeedsKey => {
                self.panel.status = format!(
                    "Add an API key for {} in Settings to send.",
                    util::provider_label(&provider)
                );
                self.panel.input = text;
                cx.notify();
                return;
            }
            util::ProviderReadiness::Unsupported => {
                self.panel.status = format!(
                    "{} can't answer chats in Lecturo.",
                    util::provider_label(&provider)
                );
                self.panel.input = text;
                cx.notify();
                return;
            }
        }
        self.panel.request_id += 1;
        let request_id = self.panel.request_id;
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.panel.cancel = Some(Arc::clone(&cancel));
        self.panel.busy = true;
        self.panel.status.clear();
        self.panel.streaming.clear();
        self.panel.failed_send = None;
        self.panel.renaming = false;
        self.panel.pending_user = Some(text.clone());
        self.panel.pinned = true;
        self.panel.unseen = false;
        let chat = Arc::clone(&self.chat);
        let tx = self.task_tx.clone();
        let conversation_id = conversation.id.clone();
        let provider_for_thread = provider.clone();
        std::thread::spawn(move || {
            let result = {
                let mut on_delta = |delta: &str| {
                    let _ = tx.send(TaskMessage::ChatDelta {
                        conversation_id: conversation_id.clone(),
                        request_id,
                        delta: delta.to_owned(),
                    });
                };
                chat.send_streaming_cancellable(
                    &conversation_id,
                    &provider_for_thread,
                    &text,
                    &mut on_delta,
                    &cancel,
                )
            }
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::ChatDone {
                conversation_id,
                provider: provider_for_thread,
                request_id,
                result,
            });
        });
        cx.notify();
    }

    /// Cancels the in-flight streaming reply. Chunks already queued are ignored
    /// by request id; the network stream stops at its next chunk boundary.
    pub(super) fn stop_streaming(&mut self, cx: &mut Context<Self>) {
        if !self.panel.busy {
            return;
        }
        if let Some(cancel) = self.panel.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.panel.request_id += 1;
        self.panel.busy = false;
        self.panel.streaming.clear();
        self.panel.pending_user = None;
        self.panel.status =
            "Stopped. Your question stays in the thread; Retry appears once the request settles."
                .to_owned();
        cx.notify();
    }

    pub(super) fn finish_panel_send(
        &mut self,
        conversation_id: &str,
        provider: &str,
        request_id: u64,
        result: Result<SendOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        self.refresh_chat_lists();
        let current = self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == conversation_id);
        if current && self.panel.request_id != request_id {
            // A stopped/stale request finished in the background: keep the
            // stored turn visible without reviving the busy/error UI.
            self.reload_panel_messages(conversation_id);
            if self.panel.messages.last().is_some_and(|message| {
                message.role == lecturo_domain::MessageRole::User && message.is_active()
            }) {
                self.panel.failed_send = Some(FailedSend {
                    conversation_id: conversation_id.to_owned(),
                    provider: provider.to_owned(),
                    error: "Stopped. Press Retry to ask again.".to_owned(),
                });
            }
            cx.notify();
            return;
        }
        if current {
            self.panel.busy = false;
            self.panel.cancel = None;
            self.panel.streaming.clear();
            self.panel.pending_user = None;
            match result {
                Ok(outcome) => {
                    if let Some(error) = outcome.error {
                        let plain = util::user_error(&error);
                        self.panel.status = format!("Chat failed: {plain}");
                        self.panel.failed_send = Some(FailedSend {
                            conversation_id: conversation_id.to_owned(),
                            provider: provider.to_owned(),
                            error: plain,
                        });
                    } else {
                        self.panel.failed_send = None;
                        self.panel.status.clear();
                        self.notify_success(format!("Replied · {}", outcome.title));
                    }
                }
                Err(error) => {
                    let plain = util::user_error(&error);
                    self.panel.status = format!("Chat failed: {plain}");
                    self.panel.failed_send = Some(FailedSend {
                        conversation_id: conversation_id.to_owned(),
                        provider: provider.to_owned(),
                        error: plain,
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
        self.panel.request_id += 1;
        let request_id = self.panel.request_id;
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
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.panel.cancel = Some(Arc::clone(&cancel));
        std::thread::spawn(move || {
            let result = {
                let mut on_delta = |delta: &str| {
                    let _ = tx.send(TaskMessage::ChatDelta {
                        conversation_id: conversation_id.clone(),
                        request_id,
                        delta: delta.to_owned(),
                    });
                };
                chat.retry_last_streaming_cancellable(
                    &conversation_id,
                    &provider,
                    &mut on_delta,
                    &cancel,
                )
            }
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::ChatDone {
                conversation_id,
                provider,
                request_id,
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
        self.panel.request_id += 1;
        let request_id = self.panel.request_id;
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
                request_id,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_compact(
        &mut self,
        conversation_id: &str,
        _provider: &str,
        request_id: u64,
        result: Result<CompactOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        self.refresh_chat_lists();
        let current = self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == conversation_id);
        if current && self.panel.request_id != request_id {
            cx.notify();
            return;
        }
        if current {
            self.panel.busy = false;
            self.panel.cancel = None;
            match result {
                Ok(outcome) => {
                    if outcome.nothing_to_compact() {
                        self.panel.status = "Nothing to compact yet.".to_owned();
                    } else if let Some(error) = outcome.error {
                        self.panel.status = util::user_error(&error);
                    } else {
                        self.panel.status = "Conversation compacted.".to_owned();
                        self.reload_panel_messages(conversation_id);
                    }
                }
                Err(error) => {
                    self.panel.status = format!("Compact failed: {}", util::user_error(&error));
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
                self.panel.status =
                    format!("Rename failed: {}", util::user_error(&format!("{error:#}")));
            }
        }
        self.active_field = None;
        self.editor = None;
        if self.panel.renaming {
            self.focus_after_render(&Field::PanelRename.focus_key());
        } else {
            self.focus_after_render(&Field::ChatComposer.focus_key());
        }
        cx.notify();
    }

    pub(super) fn request_discard_panel_conversation(&mut self, cx: &mut Context<Self>) {
        let Some(conversation) = self.panel.conversation.clone() else {
            return;
        };
        if conversation.is_draft() {
            self.ask_confirm(
                format!("Discard “{}”?", conversation.title),
                "This draft and its unsent question will be removed. Sent conversations are not affected.",
                "Discard draft",
                ConfirmAction::DiscardPanelDraft {
                    id: conversation.id.clone(),
                },
                cx,
            );
        } else {
            self.ask_confirm(
                format!("Delete “{}”?", conversation.title),
                "This conversation and all its messages will be removed. This can't be undone.",
                "Delete conversation",
                ConfirmAction::DiscardPanelDraft {
                    id: conversation.id.clone(),
                },
                cx,
            );
        }
    }

    pub(super) fn perform_discard_panel_conversation(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(cancel) = self.panel.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Err(error) = self.chat.chats().delete_conversation(id) {
            self.panel.status = format!(
                "Could not discard: {}",
                util::user_error(&format!("{error:#}"))
            );
            cx.notify();
            return;
        }
        self.forget_composer_draft(id);
        let provider = self.current_provider();
        self.panel = ChatPanelState::empty(provider);
        self.panel_provider_menu_open = false;
        self.panel_prompt_menu_open = false;
        self.active_field = None;
        self.editor = None;
        self.refresh_chat_lists();
        self.notify_success("Removed the conversation.");
        cx.notify();
    }

    pub(super) fn select_panel_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        let Some(info) = find_provider(&provider) else {
            return;
        };
        if !info.supported {
            self.panel.status = format!("{} isn't available for chat in Lecturo.", info.label);
            cx.notify();
            return;
        }
        let model = self.provider_model(&provider);
        let _ = self.settings.set_active_provider(&provider);
        if let Ok(settings) = self.settings.load() {
            self.settings_data = settings;
        }
        self.panel.provider = provider.clone();
        self.panel_provider_menu_open = false;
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
                        self.panel.status = format!(
                            "Could not apply prompt: {}",
                            util::user_error(&format!("{error:#}"))
                        );
                    }
                }
            } else {
                if !self.panel.input.trim().is_empty() && !self.panel.input.ends_with('\n') {
                    self.panel.input.push_str("\n\n");
                }
                self.panel.input.push_str(&prompt.body);
                self.reload_editor_from_field();
                self.focus_after_render(&Field::ChatComposer.focus_key());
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
                self.panel.status = format!(
                    "Could not create draft: {}",
                    util::user_error(&format!("{error:#}"))
                );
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

    fn prompt_chips(&self, cx: &mut Context<Self>, collapsed: bool) -> Div {
        let mut row = div().flex().flex_row().flex_wrap().gap_2();
        let total = self.saved_prompts.len();
        let shown = if collapsed { total.min(3) } else { total };
        for prompt in self.saved_prompts.iter().take(shown) {
            let prompt = prompt.clone();
            let control_key = format!("prompt-chip:{}", prompt.id);
            let handle = self.focus_handle_for(&control_key, cx);
            row = row.child(
                widgets::chip(
                    SharedString::from(format!("prompt-chip-{}", prompt.id)),
                    prompt.title.clone(),
                    false,
                )
                .control_focus(
                    &handle,
                    format!("Use saved prompt: {}", prompt.title),
                    Role::Button,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_prompt_chip(prompt.clone(), cx);
                })),
            );
        }
        if collapsed && total > 3 {
            let handle = self.focus_handle_for("panel-prompt-more", cx);
            row = row.child(
                widgets::chip(
                    "panel-prompt-more",
                    format!("More prompts · {}", total - 3),
                    false,
                )
                .control_focus(&handle, "Show all saved prompts", Role::Button)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_prompt_menu_open = !this.panel_prompt_menu_open;
                    cx.notify();
                })),
            );
        }
        if !collapsed && total > 3 {
            let handle = self.focus_handle_for("panel-prompt-less", cx);
            row = row.child(
                widgets::chip("panel-prompt-less", "Fewer prompts", false)
                    .control_focus(&handle, "Show fewer prompts", Role::Button)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.panel_prompt_menu_open = false;
                        cx.notify();
                    })),
            );
        }
        row
    }

    pub(super) fn render_chat_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look();
        let mut panel = div()
            .id("chat-panel")
            .role(Role::Complementary)
            .aria_label("Chat")
            .w(px(400.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(look.vellum_fill())
            .border_l_1()
            .border_color(look.vellum_border())
            .shadow(look.dock_shadow())
            .text_color(rgb(theme::ON_SURFACE));

        let conversation = self.panel.conversation.clone();
        let mode_label = match &conversation {
            Some(conversation) if conversation.is_draft() => "DRAFT",
            Some(_) => "CONVERSATION",
            None => "CHAT",
        };

        let mut header_actions = div().flex().flex_row().items_center().gap_1();
        if conversation.is_some() {
            let compact_handle = self.focus_handle_for("panel-compact", cx);
            header_actions = header_actions.child(
                widgets::ghost_button("panel-compact", "Compact")
                    .control_focus(
                        &compact_handle,
                        "Compact earlier turns into one summary to free context budget",
                        Role::Button,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compact_panel(cx);
                    })),
            );
            let rename_handle = self.focus_handle_for("panel-rename", cx);
            header_actions = header_actions.child(
                widgets::ghost_button("panel-rename", "Rename")
                    .control_focus(&rename_handle, "Rename conversation", Role::Button)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(conversation) = this.panel.conversation.clone() {
                            this.panel.rename_text = conversation.title.clone();
                            this.panel.renaming = true;
                            this.focus_after_render(&Field::PanelRename.focus_key());
                            cx.notify();
                        }
                    })),
            );
            if conversation
                .as_ref()
                .is_some_and(|conversation| conversation.is_draft())
            {
                let discard_handle = self.focus_handle_for("panel-discard", cx);
                header_actions = header_actions.child(
                    widgets::ghost_danger_button("panel-discard", "Discard")
                        .control_focus(&discard_handle, "Discard draft", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_discard_panel_conversation(cx);
                        })),
                );
            }
        }
        let collapse_handle = self.focus_handle_for("panel-collapse", cx);
        header_actions = header_actions.child(
            widgets::ghost_button("panel-collapse", "✕")
                .control_focus(&collapse_handle, "Hide chat panel (Ctrl+B)", Role::Button)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_open = false;
                    this.active_field = None;
                    this.editor = None;
                    this.focus_after_render(this.default_focus_key());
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
                .border_color(look.vellum_border_soft())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(widgets::eyebrow(mode_label))
                        .child(header_actions),
                ),
        );

        if let Some(conversation) = &conversation {
            if self.panel.renaming {
                let save_handle = self.focus_handle_for("panel-rename-save", cx);
                let cancel_handle = self.focus_handle_for("panel-rename-cancel", cx);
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
                            widgets::primary_button("panel-rename-save", "Save")
                                .control_focus(&save_handle, "Save title", Role::Button)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.commit_panel_rename(cx);
                                })),
                        )
                        .child(
                            widgets::ghost_button("panel-rename-cancel", "Cancel")
                                .control_focus(&cancel_handle, "Cancel rename", Role::Button)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.panel.renaming = false;
                                    this.panel.rename_text = this
                                        .panel
                                        .conversation
                                        .as_ref()
                                        .map(|conversation| conversation.title.clone())
                                        .unwrap_or_default();
                                    this.focus_after_render(&Field::ChatComposer.focus_key());
                                    cx.notify();
                                })),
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
                        "{} / {} tokens used",
                        util::format_tokens(usage.estimated_tokens),
                        util::format_tokens(usage.budget)
                    ))),
            );
        }

        // Provider dropdown: one button with the current provider, opening a
        // short list instead of a row of seven chips.
        let provider_label = util::provider_label(&self.panel.provider);
        let provider_menu_handle = self.focus_handle_for("panel-provider-menu", cx);
        let panel_settings_handle = self.focus_handle_for("panel-open-settings", cx);
        let provider_has_key = self
            .settings
            .has_api_key(&self.panel.provider)
            .unwrap_or(false);
        let readiness = util::provider_readiness(&self.panel.provider, provider_has_key);
        let ready = readiness == util::ProviderReadiness::Ready;
        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .pb_2()
                .child(
                    widgets::ghost_button("panel-provider-menu", format!("{provider_label} ▾"))
                        .control_focus(
                            &provider_menu_handle,
                            format!("Chat provider: {provider_label}. Open provider list"),
                            Role::Button,
                        )
                        .aria_expanded(self.panel_provider_menu_open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.panel_provider_menu_open = !this.panel_provider_menu_open;
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(
                    widgets::ghost_button(
                        "panel-open-settings",
                        if ready { "Model settings" } else { "Set up" },
                    )
                    .control_focus(
                        &panel_settings_handle,
                        if ready {
                            "Open model settings"
                        } else {
                            "Open provider settings to finish setup"
                        },
                        Role::Button,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_to(Screen::Settings, cx);
                    })),
                ),
        );
        if self.panel_provider_menu_open {
            let mut menu = widgets::overlay_card(look).mx_3().mb_2().p_2().gap_1();
            for provider in lecturo_domain::providers_in_order()
                .into_iter()
                .filter(|provider| provider.supported)
            {
                let selected = self.panel.provider == provider.id;
                let control_key = format!("panel-provider-option:{}", provider.id);
                let handle = self.focus_handle_for(&control_key, cx);
                let provider_id = provider.id.to_owned();
                menu = menu.child(
                    widgets::ghost_button(
                        SharedString::from(format!("panel-provider-option-{}", provider.id)),
                        format!("{} {}", if selected { "●" } else { "○" }, provider.label),
                    )
                    .control_focus(&handle, format!("Use {}", provider.label), Role::Button)
                    .aria_selected(selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_panel_provider(provider_id.clone(), cx);
                    })),
                );
            }
            panel = panel.child(menu);
        }
        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_3()
                .pb_2()
                .child(widgets::meta(format!(
                    "Model · {}",
                    self.provider_model(&self.panel.provider)
                ))),
        );
        if !ready {
            let reason = match readiness {
                util::ProviderReadiness::NeedsKey => {
                    format!("Add an API key for {provider_label} in Settings to send messages.")
                }
                _ => format!("{provider_label} can't answer chats in Lecturo."),
            };
            panel = panel.child(
                div()
                    .px_3()
                    .pb_2()
                    .child(widgets::notice(&reason, true, look)),
            );
        }

        if conversation.is_none() {
            let new_handle = self.focus_handle_for("panel-new-conversation", cx);
            let chats_handle = self.focus_handle_for("panel-open-chats", cx);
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
                        "Start a new conversation here, or capture a passage from the reader. Saved prompts can start a draft too.",
                    ))
                    .child(
                        widgets::primary_button("panel-new-conversation", "New conversation")
                            .control_focus(
                                &new_handle,
                                "Start a new conversation in the docked panel",
                                Role::Button,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.new_conversation_for_panel(cx);
                            })),
                    )
                    .when(!self.saved_prompts.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(widgets::eyebrow("START WITH A SAVED PROMPT"))
                                .child(self.prompt_chips(cx, true)),
                        )
                    })
                    .child(
                        widgets::ghost_button("panel-open-chats", "Open Chats")
                            .control_focus(&chats_handle, "Open the Chats screen", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go_to(Screen::Chats, cx);
                            })),
                    ),
            );
            return panel;
        }

        let conversation = conversation.expect("checked above");
        // Original excerpt / screenshot context card, with its own Copy action.
        let mut context_card = widgets::inset_card(look).p_3().mx_3().mb_2().child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(widgets::eyebrow(if conversation.has_image() {
                    "ORIGINAL SCREENSHOT"
                } else {
                    "ORIGINAL EXCERPT"
                }))
                .when(!conversation.excerpt_text.trim().is_empty(), |this| {
                    let handle = self.focus_handle_for("copy-excerpt", cx);
                    this.child(
                        widgets::ghost_button("copy-excerpt", "Copy excerpt")
                            .control_focus(&handle, "Copy the captured excerpt", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let excerpt = this
                                    .panel
                                    .conversation
                                    .as_ref()
                                    .map(|c| c.excerpt_text.clone())
                                    .unwrap_or_default();
                                if !excerpt.trim().is_empty() {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(excerpt));
                                    this.notify_info("Copied excerpt.");
                                }
                            })),
                    )
                }),
        );
        if let Some(path) = &conversation.context_image_path {
            if std::path::Path::new(path).is_file() {
                context_card = context_card.child(
                    img(path.clone())
                        .max_h(px(160.0))
                        .rounded_md()
                        .border_1()
                        .border_color(theme::ghost_border()),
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
            messages = messages.child(self.message_bubble(message, typeset, cx));
        }
        if let Some(pending) = &self.panel.pending_user {
            messages = messages.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(14.0))
                    .bg(look.user_bubble())
                    .border_1()
                    .border_color(look.vellum_border_strong())
                    .shadow(look.vellum_shadow_sm())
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
                                    .text_color(rgb(theme::SEPIA_MUTED))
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
                .bg(look.assistant_bubble())
                .border_1()
                .border_color(look.vellum_border())
                .shadow(look.vellum_shadow_sm())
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
                                .text_color(rgb(theme::SEPIA_MUTED))
                                .child("ASSISTANT"),
                        )
                        .when(!self.panel.streaming.trim().is_empty(), |this| {
                            let handle = self.focus_handle_for("copy-streaming", cx);
                            this.child(
                                widgets::ghost_button("copy-streaming", "Copy so far")
                                    .control_focus(
                                        &handle,
                                        "Copy the reply received so far",
                                        Role::Button,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.panel.streaming.trim().is_empty() {
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                this.panel.streaming.clone(),
                                            ));
                                            this.notify_info("Copied reply so far.");
                                        }
                                    })),
                            )
                        }),
                );
            if self.panel.streaming.trim().is_empty() {
                bubble = bubble.child(widgets::meta("…thinking"));
            } else {
                bubble = bubble.child(self.render_markdown_blocks(
                    &self.panel.streaming,
                    typeset,
                    cx,
                    theme::INK,
                ));
            }
            messages = messages.child(bubble);
        }
        if self.panel.messages.is_empty() && self.panel.pending_user.is_none() && !self.panel.busy {
            messages = messages.child(widgets::meta(
                "Type a question below, or pick a saved prompt chip to send it.",
            ));
        }
        panel = panel.child(messages);

        if self.panel.unseen {
            let handle = self.focus_handle_for("panel-jump-latest", cx);
            panel = panel.child(
                div().flex().justify_center().px_3().pb_2().child(
                    widgets::primary_button("panel-jump-latest", "New reply below ↓")
                        .control_focus(&handle, "Jump to the newest reply", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.panel_scroll.scroll_to_bottom();
                            this.panel.pinned = true;
                            this.panel.unseen = false;
                            cx.notify();
                        })),
                ),
            );
        }

        if let Some(failed) = &self.panel.failed_send {
            if failed.conversation_id == conversation.id {
                let handle = self.focus_handle_for("panel-retry", cx);
                panel = panel.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .pb_2()
                        .child(div().flex_1().min_w(px(0.0)).child(widgets::notice(
                            &failed.error,
                            true,
                            look,
                        )))
                        .child(
                            widgets::primary_button("panel-retry", "Retry")
                                .control_focus(&handle, "Retry the failed message", Role::Button)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.retry_panel_send(cx);
                                })),
                        ),
                );
            }
        }

        // Composer, prompt chips and send/stop.
        let mut composer = widgets::footer_strip(look).flex().flex_col().gap_2().p_3();
        if !self.saved_prompts.is_empty() {
            composer = composer.child(self.prompt_chips(cx, !self.panel_prompt_menu_open));
        }
        let composer_handle = self.focus_handle_for("panel-send", cx);
        let empty = self.panel.input.trim().is_empty();
        let (meta_line, disabled_reason) = if self.panel.busy {
            (
                "The reply is streaming — press Stop to cancel.".to_owned(),
                "",
            )
        } else if !ready {
            (
                "Choose a provider with an API key in Settings.".to_owned(),
                "Provider needs setup",
            )
        } else if empty {
            (
                "Type a question to enable Send.".to_owned(),
                "Type a question to send",
            )
        } else {
            ("Enter sends · Shift+Enter adds a line".to_owned(), "")
        };
        let send_button = if self.panel.busy {
            widgets::danger_button("panel-send", "Stop")
                .control_focus(&composer_handle, "Stop streaming the reply", Role::Button)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop_streaming(cx);
                }))
        } else if !empty && ready {
            widgets::primary_button("panel-send", "Send")
                .control_focus(&composer_handle, "Send message (Enter)", Role::Button)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send_from_composer(cx);
                }))
        } else {
            widgets::disabled_button("panel-send", "Send")
                .control_focus(&composer_handle, disabled_reason, Role::Button)
                .aria_description(disabled_reason)
        };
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
                    .gap_2()
                    .child(widgets::meta(meta_line))
                    .child(send_button),
            );
        if !self.panel.status.is_empty() {
            composer = composer.child(widgets::notice(
                &self.panel.status,
                util::looks_like_error(&self.panel.status),
                look,
            ));
        }
        panel.child(composer)
    }

    /// Creates a new conversation and opens it in the docked panel without
    /// leaving the current screen.
    pub(super) fn new_conversation_for_panel(&mut self, cx: &mut Context<Self>) {
        let provider = self.current_provider();
        let document_id = self
            .selected_doc
            .as_ref()
            .map(|document| document.id.clone());
        match self
            .chat
            .create_draft(document_id.as_deref(), None, None, "", &provider)
        {
            Ok(conversation) => {
                self.open_conversation_in_panel(conversation);
                self.panel.status.clear();
                self.refresh_chat_lists();
            }
            Err(error) => {
                self.panel.status = format!(
                    "Could not start a conversation: {}",
                    util::user_error(&format!("{error:#}"))
                );
            }
        }
        cx.notify();
    }

    fn message_bubble(&self, message: &Message, typeset: bool, cx: &mut Context<Self>) -> Div {
        let look = self.look();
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
            look.summary_bubble()
        } else if is_user {
            look.user_bubble()
        } else {
            look.assistant_bubble()
        };
        let border = if is_summary {
            theme::ghost_border()
        } else if is_user {
            look.vellum_border_strong()
        } else {
            look.vellum_border()
        };
        let ink = if message.superseded {
            theme::SEPIA_MUTED
        } else {
            theme::INK
        };
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::SEPIA_MUTED))
                    .child(role),
            )
            .when(message.superseded, |this| {
                this.child(widgets::badge(
                    "superseded · kept for reference",
                    theme::SURFACE_HIGH,
                    theme::ON_SURFACE_VARIANT,
                ))
            })
            .child(div().flex_1())
            .child(widgets::meta(util::time_label(message.created_at)));
        if !message.text.trim().is_empty() {
            let control_key = format!("copy-message:{}", message.id);
            let handle = self.focus_handle_for(&control_key, cx);
            let text = message.text.clone();
            header = header.child(
                widgets::ghost_button(
                    SharedString::from(format!("copy-message-{}", message.id)),
                    "Copy",
                )
                .control_focus(&handle, "Copy message text", Role::Button)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                    this.notify_info("Copied message.");
                })),
            );
        }
        let mut bubble = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(14.0))
            .bg(background)
            .border_1()
            .border_color(border)
            .shadow(look.vellum_shadow_sm())
            .child(header);
        if let Some(path) = &message.image_path {
            if std::path::Path::new(path).is_file() {
                bubble = bubble.child(
                    img(path.clone())
                        .max_h(px(180.0))
                        .rounded_md()
                        .border_1()
                        .border_color(theme::ghost_border()),
                );
            }
        }
        if !message.text.trim().is_empty() {
            if is_user {
                bubble = bubble.child(
                    div()
                        .text_size(px(14.0))
                        .line_height(relative(1.5))
                        .text_color(rgb(if message.superseded {
                            theme::SEPIA_MUTED
                        } else {
                            theme::ON_SECONDARY_CONTAINER
                        }))
                        .child(message.text.clone()),
                );
            } else {
                let typeset_message = typeset && markdown::contains_math(&message.text);
                bubble = bubble.child(self.render_markdown_blocks(
                    &message.text,
                    typeset_message,
                    cx,
                    ink,
                ));
            }
        }
        bubble
    }

    // ---- Markdown / maths rendering ---------------------------------------

    fn render_markdown_blocks(
        &self,
        markdown_text: &str,
        typeset: bool,
        cx: &mut Context<Self>,
        ink: u32,
    ) -> Div {
        let mut container = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .text_size(px(14.0))
            .line_height(relative(1.5))
            .text_color(rgb(ink));
        for block in markdown::parse_markdown(markdown_text) {
            container = container.child(self.render_markdown_block(&block, typeset, cx, ink));
        }
        container
    }

    fn render_markdown_block(
        &self,
        block: &Block,
        typeset: bool,
        cx: &mut Context<Self>,
        ink: u32,
    ) -> Div {
        let mut container = match block {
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
                    .text_color(rgb(ink))
                    .child(inline_styled(
                        content,
                        typeset,
                        theme::UI_FONT,
                        FontWeight::SEMIBOLD,
                        ink,
                    ))
            }
            Block::Paragraph(content) => div().child(inline_styled(
                content,
                typeset,
                theme::UI_FONT,
                FontWeight::NORMAL,
                ink,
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
                                ink,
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
                                ink,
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
                    ink,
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
        };
        // Links inside a block get focusable buttons that open in the OS
        // browser; StyledText runs alone cannot receive clicks.
        let links = block_links(block);
        if !links.is_empty() {
            let mut row = div().flex().flex_row().flex_wrap().gap_2().pt_1();
            for (label, url) in links {
                let control_key = format!("open-link:{url}");
                let handle = self.focus_handle_for(&control_key, cx);
                let open_url = url.clone();
                row = row.child(
                    widgets::ghost_button(
                        SharedString::from(format!("open-link-{}", url)),
                        format!("Open {label} ↗"),
                    )
                    .control_focus(&handle, format!("Open {url} in your browser"), Role::Link)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_url(&open_url);
                    })),
                );
            }
            container = container.child(row);
        }
        container
    }
}

fn block_links(block: &Block) -> Vec<(String, String)> {
    let mut links = Vec::new();
    let mut collect = |spans: &[Inline]| {
        for span in spans {
            if let Inline::Link { text, url } = span {
                if url.starts_with("http://") || url.starts_with("https://") {
                    links.push((text.clone(), url.clone()));
                }
            }
        }
    };
    match block {
        Block::Heading { content, .. } | Block::Paragraph(content) | Block::Quote(content) => {
            collect(content)
        }
        Block::Bullets(items) => {
            for item in items {
                collect(item);
            }
        }
        Block::Ordered(items) => {
            for (_, item) in items {
                collect(item);
            }
        }
        _ => {}
    }
    links
}

/// Builds GPUI styled text from parsed inline spans. Bold/italic map to font
/// weight/style, code and maths to monospace with a tinted background, links
/// to primary + underline (a separate link button opens the URL).
fn inline_styled(
    spans: &[Inline],
    typeset: bool,
    family: &'static str,
    base_weight: FontWeight,
    ink: u32,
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
                    color: rgb(ink).into(),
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
