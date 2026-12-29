//! Chats screen: Drafts and Conversations lists with open, rename, discard
//! and delete, plus the new-conversation entry.

use gpui::{relative, FontWeight};

use super::widgets::FocusableControl;
use super::*;

impl DesktopApp {
    pub(super) fn refresh_chat_lists(&mut self) {
        self.drafts = self.chat.chats().list_drafts().unwrap_or_default();
        self.conversations = self.chat.chats().list_conversations().unwrap_or_default();
    }

    pub(super) fn open_conversation_from_list(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(conversation) = self.chat.chats().get_conversation(id).ok().flatten() else {
            self.chats_status = "That conversation no longer exists.".to_owned();
            cx.notify();
            return;
        };
        if let Some(document_id) = conversation.document_id.clone() {
            if let Some(document) = self.library.get(&document_id).ok().flatten() {
                self.load_document_into_reader(document);
            } else {
                self.clear_reader();
            }
        } else {
            self.clear_reader();
        }
        self.open_conversation_in_panel(conversation);
        self.screen = Screen::Reader;
        self.chats_status.clear();
        self.active_field = None;
        self.editor = None;
        self.focus_after_render(&Field::ChatComposer.focus_key());
        cx.notify();
    }

    pub(super) fn new_conversation(&mut self, cx: &mut Context<Self>) {
        let provider = self.current_provider();
        match self.chat.create_draft(None, None, None, "", &provider) {
            Ok(conversation) => {
                self.open_conversation_in_panel(conversation);
                self.chats_status.clear();
                self.refresh_chat_lists();
            }
            Err(error) => {
                self.chats_status = format!(
                    "Could not start a conversation: {}",
                    util::user_error(&format!("{error:#}"))
                );
            }
        }
        cx.notify();
    }

    pub(super) fn request_delete_conversation(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(conversation) = self
            .drafts
            .iter()
            .chain(self.conversations.iter())
            .find(|conversation| conversation.id == id)
            .cloned()
        else {
            return;
        };
        let is_draft = conversation.is_draft();
        self.ask_confirm(
            format!(
                "{} “{}”?",
                if is_draft { "Discard" } else { "Delete" },
                conversation.title
            ),
            if is_draft {
                "This draft and its unsent question will be removed. This can't be undone."
            } else {
                "This conversation and all its messages will be removed. This can't be undone."
            },
            if is_draft {
                "Discard draft"
            } else {
                "Delete conversation"
            },
            ConfirmAction::DeleteConversation {
                id: conversation.id.clone(),
                draft: is_draft,
            },
            cx,
        );
    }

    pub(super) fn perform_delete_conversation(
        &mut self,
        id: &str,
        was_draft: bool,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = self.chat.chats().delete_conversation(id) {
            let text = format!(
                "Could not delete: {}",
                util::user_error(&format!("{error:#}"))
            );
            self.chats_status = text.clone();
            self.notify_error(text, Some(format!("{error:#}")));
            cx.notify();
            return;
        }
        self.forget_composer_draft(id);
        if self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == id)
        {
            self.clear_panel();
        }
        if self.chats_rename_id.as_deref() == Some(id) {
            self.chats_rename_id = None;
            self.chats_rename_text.clear();
            self.active_field = None;
        }
        self.chats_status = if was_draft {
            "Draft discarded.".to_owned()
        } else {
            "Conversation deleted.".to_owned()
        };
        self.notify_success(self.chats_status.clone());
        self.refresh_chat_lists();
        cx.notify();
    }

    pub(super) fn start_chats_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let title = self
            .drafts
            .iter()
            .chain(self.conversations.iter())
            .find(|conversation| conversation.id == id)
            .map(|conversation| conversation.title.clone())
            .unwrap_or_default();
        self.chats_rename_id = Some(id.to_owned());
        self.chats_rename_text = title;
        self.focus_after_render(&Field::ChatsRename.focus_key());
        cx.notify();
    }

    pub(super) fn commit_chats_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.chats_rename_id.clone() else {
            return;
        };
        let name = self.chats_rename_text.clone();
        match self.chat.rename(&id, &name) {
            Ok(Some(_)) => {
                self.chats_status.clear();
                self.chats_rename_id = None;
                self.chats_rename_text.clear();
                self.refresh_chat_lists();
                if self
                    .panel
                    .conversation
                    .as_ref()
                    .is_some_and(|conversation| conversation.id == id)
                {
                    self.reload_panel_messages(&id);
                }
            }
            Ok(None) => {
                self.chats_status = "A title needs at least one letter or digit.".to_owned();
                self.chats_rename_id = None;
                self.chats_rename_text.clear();
            }
            Err(error) => {
                self.chats_status =
                    format!("Rename failed: {}", util::user_error(&format!("{error:#}")));
            }
        }
        self.active_field = None;
        self.editor = None;
        self.focus_after_render("field/chats-search");
        cx.notify();
    }

    /// Whether a draft/conversation matches the chat-history search, including
    /// the text of its messages.
    fn conversation_matches(&self, conversation: &Conversation, query: &str) -> bool {
        let document_title = conversation
            .document_id
            .as_ref()
            .and_then(|id| self.doc_titles.get(id).map(String::as_str))
            .unwrap_or("");
        let provider = util::provider_label(&conversation.provider);
        let mut haystacks: Vec<&str> = vec![
            conversation.title.as_str(),
            conversation.excerpt_text.as_str(),
            conversation.locator.as_str(),
            document_title,
            provider.as_str(),
        ];
        if util::text_matches(query, &haystacks) {
            return true;
        }
        let messages = self
            .chat
            .chats()
            .list_messages(&conversation.id)
            .unwrap_or_default();
        for message in &messages {
            haystacks.push(message.text.as_str());
        }
        util::text_matches(query, &haystacks)
    }

    pub(super) fn render_chats(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look();
        let mut screen = div()
            .id("chats-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(self.screen_header(
                "Chats",
                "Drafts wait to be asked about; conversations keep the excerpt they were started from.",
                "chats-chat-toggle",
                cx,
            ));

        let drafts_handle = self.focus_handle_for("chats-tab-drafts", cx);
        let conversations_handle = self.focus_handle_for("chats-tab-conversations", cx);
        let new_handle = self.focus_handle_for("chats-new", cx);
        let tab_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px(px(28.0))
            .pb(px(12.0))
            .child(
                widgets::chip(
                    "chats-tab-drafts",
                    format!("Drafts · {}", self.drafts.len()),
                    self.chats_tab == ChatsTab::Drafts,
                )
                .control_focus(&drafts_handle, "Show drafts", Role::Tab)
                .aria_selected(self.chats_tab == ChatsTab::Drafts)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.chats_tab = ChatsTab::Drafts;
                    this.active_field = None;
                    this.editor = None;
                    cx.notify();
                })),
            )
            .child(
                widgets::chip(
                    "chats-tab-conversations",
                    format!("Conversations · {}", self.conversations.len()),
                    self.chats_tab == ChatsTab::Conversations,
                )
                .control_focus(&conversations_handle, "Show sent conversations", Role::Tab)
                .aria_selected(self.chats_tab == ChatsTab::Conversations)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.chats_tab = ChatsTab::Conversations;
                    this.active_field = None;
                    this.editor = None;
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(
                widgets::primary_button("chats-new", "New conversation")
                    .control_focus(
                        &new_handle,
                        "Start a new conversation in the chat panel",
                        Role::Button,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.new_conversation(cx);
                    })),
            );
        screen = screen.child(tab_row);

        let clear_handle = self.focus_handle_for("chats-clear-search", cx);
        let mut search_row = div()
            .px(px(28.0))
            .pb(px(10.0))
            .flex()
            .flex_row()
            .gap_2()
            .items_center();
        search_row = search_row.child(div().flex_1().min_w(px(0.0)).child(self.field_view(
            cx,
            Field::ChatsSearch,
            &self.chats_search,
            "Search drafts and conversations by title, excerpt or message…",
            36.0,
        )));
        if !self.chats_search.trim().is_empty() {
            search_row = search_row.child(
                widgets::ghost_button("chats-clear-search", "Clear")
                    .control_focus(&clear_handle, "Clear chat search", Role::Button)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.chats_search.clear();
                        this.reload_editor_from_field();
                        this.focus_after_render("field/chats-search");
                        cx.notify();
                    })),
            );
        }
        screen = screen.child(search_row);

        if !self.chats_status.is_empty() {
            screen = screen.child(div().px(px(28.0)).pb(px(10.0)).child(widgets::notice(
                &self.chats_status,
                util::looks_like_error(&self.chats_status),
                look,
            )));
        }

        let mut content = div()
            .id("chats-scroll")
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(28.0))
            .pb(px(24.0));
        let items: &[Conversation] = match self.chats_tab {
            ChatsTab::Drafts => &self.drafts,
            ChatsTab::Conversations => &self.conversations,
        };
        let query = self.chats_search.trim();
        let visible: Vec<&Conversation> = if query.is_empty() {
            items.iter().collect()
        } else {
            items
                .iter()
                .filter(|conversation| self.conversation_matches(conversation, query))
                .collect()
        };
        if visible.is_empty() {
            let (title, hint) = if !query.is_empty() {
                (
                    format!("No matches for “{query}”"),
                    "Try a different word, or clear the search to see everything.".to_owned(),
                )
            } else {
                match self.chats_tab {
                    ChatsTab::Drafts => (
                        "No drafts yet".to_owned(),
                        "Select a passage or crop in the reader, or start from a saved prompt in the chat panel."
                            .to_owned(),
                    ),
                    ChatsTab::Conversations => (
                        "No conversations yet".to_owned(),
                        "Send the first message of a draft and it becomes a conversation here."
                            .to_owned(),
                    ),
                }
            };
            content = content.child(
                widgets::panel_card(look)
                    .py(px(36.0))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(widgets::meta(hint)),
            );
        } else {
            for conversation in visible {
                content = content.child(self.render_conversation_row(conversation, cx));
            }
        }
        screen.child(content)
    }

    fn render_conversation_row(
        &self,
        conversation: &Conversation,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = self.look();
        let id = conversation.id.clone();
        let open_id = id.clone();
        let rename_id = id.clone();
        let delete_id = id.clone();
        let is_draft = conversation.is_draft();
        let document_title = conversation
            .document_id
            .as_ref()
            .and_then(|document_id| self.doc_titles.get(document_id).cloned())
            .unwrap_or_else(|| "Unknown document".to_owned());
        let preview = if conversation.has_image() {
            "Screenshot attached".to_owned()
        } else if conversation.excerpt_text.trim().is_empty() {
            "No excerpt".to_owned()
        } else {
            util::preview(&conversation.excerpt_text, 160)
        };
        let initial = conversation
            .title
            .trim()
            .chars()
            .next()
            .map(|character| character.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "•".to_owned());
        let tint = theme::cover_tint(&id);
        let open_handle = self.focus_handle_for(&format!("chat-open:{id}"), cx);
        let rename_handle = self.focus_handle_for(&format!("chat-rename:{id}"), cx);
        let delete_handle = self.focus_handle_for(&format!("chat-delete:{id}"), cx);

        let title_area = if self.chats_rename_id.as_deref() == Some(id.as_str()) {
            let save_handle = self.focus_handle_for("chats-rename-save", cx);
            let cancel_handle = self.focus_handle_for("chats-rename-cancel", cx);
            let mut row = div().flex().flex_row().items_center().gap_2().child(
                div().flex_1().min_w(px(0.0)).child(self.field_view(
                    cx,
                    Field::ChatsRename,
                    &self.chats_rename_text,
                    "Conversation title",
                    34.0,
                )),
            );
            row = row
                .child(
                    widgets::primary_button("chats-rename-save", "Save")
                        .control_focus(&save_handle, "Save conversation title", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.commit_chats_rename(cx);
                        })),
                )
                .child(
                    widgets::ghost_button("chats-rename-cancel", "Cancel")
                        .control_focus(&cancel_handle, "Cancel rename", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chats_rename_id = None;
                            this.chats_rename_text.clear();
                            this.active_field = None;
                            this.editor = None;
                            this.focus_after_render("field/chats-search");
                            cx.notify();
                        })),
                );
            row
        } else {
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::ON_SURFACE))
                .line_clamp(1)
                .child(conversation.title.clone())
        };

        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_w(px(0.0))
            .child(title_area)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(widgets::meta(format!(
                        "{document_title} · {}",
                        util::time_label(conversation.created_at)
                    )))
                    .child(widgets::badge(
                        util::provider_label(&conversation.provider),
                        theme::SURFACE_HIGH,
                        theme::ON_SURFACE_VARIANT,
                    ))
                    .when(is_draft, |this| {
                        this.child(widgets::badge(
                            "Draft",
                            theme::SECONDARY_CONTAINER,
                            theme::ON_SECONDARY_CONTAINER,
                        ))
                    })
                    .child(widgets::meta(util::date_label(conversation.updated_at))),
            )
            .child(
                div()
                    .font_family(theme::SERIF_FONT)
                    .text_size(px(13.5))
                    .line_height(relative(1.4))
                    .text_color(rgb(theme::ON_SURFACE_VARIANT))
                    .line_clamp(2)
                    .child(preview),
            );

        widgets::vellum_row(look)
            .id(SharedString::from(format!("chat-row-{id}")))
            .p_4()
            .hover(move |style| {
                style
                    .bg(look.row_fill_hover())
                    .border_color(look.vellum_border())
            })
            .child(
                div()
                    .w(px(40.0))
                    .h(px(40.0))
                    .rounded_full()
                    .bg(rgb(tint))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ON_PRIMARY_CONTAINER))
                    .child(initial),
            )
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        widgets::primary_button(
                            SharedString::from(format!("chat-open-{id}")),
                            "Open",
                        )
                        .control_focus(
                            &open_handle,
                            format!("Open conversation {}", conversation.title),
                            Role::Button,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_conversation_from_list(&open_id, cx);
                        })),
                    )
                    .child(
                        widgets::ghost_button(
                            SharedString::from(format!("chat-rename-{id}")),
                            "Rename",
                        )
                        .control_focus(&rename_handle, "Rename conversation", Role::Button)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_chats_rename(&rename_id, cx);
                        })),
                    )
                    .child(
                        widgets::ghost_danger_button(
                            SharedString::from(format!("chat-delete-{id}")),
                            if is_draft { "Discard" } else { "Delete" },
                        )
                        .control_focus(
                            &delete_handle,
                            if is_draft {
                                "Discard draft"
                            } else {
                                "Delete conversation"
                            },
                            Role::Button,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_delete_conversation(&delete_id, cx);
                        })),
                    ),
            )
    }
}
