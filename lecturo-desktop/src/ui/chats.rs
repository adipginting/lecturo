//! Chats screen: Drafts and Conversations lists with open, rename, discard
//! and delete, plus the new-conversation entry.

use gpui::{relative, FontWeight};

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
                self.chats_status = format!("Could not start a conversation: {error:#}");
            }
        }
        cx.notify();
    }

    pub(super) fn delete_conversation(&mut self, id: &str, cx: &mut Context<Self>) {
        let was_draft = self
            .panel
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == id && conversation.is_draft());
        if let Err(error) = self.chat.chats().delete_conversation(id) {
            self.chats_status = format!("Could not delete: {error:#}");
            cx.notify();
            return;
        }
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
        self.active_field = Some(Field::ChatsRename);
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
                self.chats_status = format!("Rename failed: {error:#}");
            }
        }
        self.active_field = None;
        cx.notify();
    }

    pub(super) fn render_chats(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                .on_click(cx.listener(|this, _, _, cx| {
                    this.chats_tab = ChatsTab::Drafts;
                    this.active_field = None;
                    cx.notify();
                })),
            )
            .child(
                widgets::chip(
                    "chats-tab-conversations",
                    format!("Conversations · {}", self.conversations.len()),
                    self.chats_tab == ChatsTab::Conversations,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.chats_tab = ChatsTab::Conversations;
                    this.active_field = None;
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(
                widgets::primary_button("chats-new", "New conversation").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.new_conversation(cx);
                    },
                )),
            );
        screen = screen.child(tab_row);
        if !self.chats_status.is_empty() {
            screen = screen.child(div().px(px(28.0)).pb(px(10.0)).child(widgets::notice(
                &self.chats_status,
                util::looks_like_error(&self.chats_status),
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
        if items.is_empty() {
            let (title, hint) = match self.chats_tab {
                ChatsTab::Drafts => (
                    "No drafts yet",
                    "Select a passage or crop in the reader, or start from a saved prompt in the chat panel.",
                ),
                ChatsTab::Conversations => (
                    "No conversations yet",
                    "Send the first message of a draft and it becomes a conversation here.",
                ),
            };
            content = content.child(
                widgets::panel_card()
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
            for conversation in items {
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

        let title_area = if self.chats_rename_id.as_deref() == Some(id.as_str()) {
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
                    widgets::primary_button("chats-rename-save", "Save").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.commit_chats_rename(cx);
                        },
                    )),
                )
                .child(
                    widgets::ghost_button("chats-rename-cancel", "Cancel").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.chats_rename_id = None;
                            this.chats_rename_text.clear();
                            this.active_field = None;
                            cx.notify();
                        },
                    )),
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

        div()
            .id(SharedString::from(format!("chat-row-{id}")))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .p_4()
            .rounded(px(14.0))
            .bg(rgb(theme::WHITE))
            .border_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_conversation_from_list(&open_id, cx);
                        })),
                    )
                    .child(
                        widgets::ghost_button(
                            SharedString::from(format!("chat-rename-{id}")),
                            "Rename",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_chats_rename(&rename_id, cx);
                        })),
                    )
                    .child(
                        widgets::ghost_button(
                            SharedString::from(format!("chat-delete-{id}")),
                            if is_draft { "Discard" } else { "Delete" },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.delete_conversation(&delete_id, cx);
                        })),
                    ),
            )
    }
}
