//! Reader screen: PDFium pages with drag selection and crop, EPUB chapters
//! with a contents list, locator persistence, and capture-to-draft wiring.

use gpui::{canvas, fill, hsla, img, point, relative, size, FontWeight};

use super::util::PanelTarget;
use super::*;
use crate::reader::{crop_png, read_epub, selection_text};

impl DesktopApp {
    pub(super) fn ensure_pdf_engine(&mut self) -> Result<()> {
        if self.pdf_engine.is_none() {
            self.pdf_engine = Some(PdfEngine::load()?);
        }
        Ok(())
    }

    /// An empty reading surface (a conversation with no document).
    pub(super) fn clear_reader(&mut self) {
        self.selected_doc = None;
        self.reader = None;
        self.mode = ReaderMode::Select;
        self.drag_start = None;
        self.drag_rect = None;
        self.selected_text = None;
        self.chapters_open = false;
        self.reader_status.clear();
        self.image_bounds.borrow_mut().take();
    }

    /// Loads a document into the reader without touching the chat panel.
    /// Reading position comes from the stored locator; a missing file shows a
    /// message rather than taking the window down.
    pub(super) fn load_document_into_reader(&mut self, document: Document) {
        self.selected_doc = Some(document.clone());
        self.reader = None;
        self.mode = ReaderMode::Select;
        self.drag_start = None;
        self.drag_rect = None;
        self.selected_text = None;
        self.chapters_open = false;
        self.reader_status.clear();
        self.image_bounds.borrow_mut().take();
        if !self.library.document_exists(&document) {
            self.reader_status = "The document's file is missing from the library.".to_owned();
            return;
        }
        match document.format {
            DocumentFormat::Pdf => {
                let index = document
                    .last_locator
                    .as_deref()
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .and_then(|page| page.checked_sub(1))
                    .unwrap_or(0);
                if let Err(error) = self.render_pdf_page(&document, index) {
                    if index != 0 && self.render_pdf_page(&document, 0).is_ok() {
                        // The stored page was out of range; start at page one.
                    } else {
                        self.reader_status = format!("Could not open this PDF: {error:#}");
                    }
                }
            }
            DocumentFormat::Epub => match self.library.read_bytes(&document) {
                Ok(bytes) => match read_epub(&bytes) {
                    Ok(book) => {
                        let total = book.chapters.len();
                        let chapter = document
                            .last_locator
                            .as_deref()
                            .and_then(|value| value.trim().parse::<usize>().ok())
                            .and_then(|chapter| chapter.checked_sub(1))
                            .unwrap_or(0)
                            .min(total.saturating_sub(1));
                        self.reader = Some(ReaderContent::Epub { book, chapter });
                        if total > 0 {
                            self.save_locator((chapter + 1).to_string());
                        }
                    }
                    Err(error) => {
                        self.reader_status = format!("Could not read this EPUB: {error:#}");
                    }
                },
                Err(error) => {
                    self.reader_status = format!("Could not read this document: {error:#}");
                }
            },
        }
    }

    pub(super) fn render_pdf_page(&mut self, document: &Document, index: usize) -> Result<()> {
        self.ensure_pdf_engine()?;
        let bytes = self.library.read_bytes(document)?;
        let engine = self.pdf_engine.as_ref().expect("pdf engine loaded");
        let page = engine.render_page(&bytes, index, 1200)?;
        let png_path = self.paths.cache_dir().join(format!(
            "{}-page-{}.png",
            document.id,
            page.page_index + 1
        ));
        std::fs::create_dir_all(self.paths.cache_dir())?;
        std::fs::write(&png_path, &page.png)?;
        let locator = page.locator();
        self.reader = Some(ReaderContent::Pdf { page, png_path });
        self.selected_text = None;
        self.drag_rect = None;
        self.save_locator(locator);
        Ok(())
    }

    pub(super) fn save_locator(&mut self, locator: String) {
        if let Some(document_id) = self
            .selected_doc
            .as_ref()
            .map(|document| document.id.clone())
        {
            let _ = self.library.save_locator(&document_id, Some(&locator));
            if let Some(selected) = self.selected_doc.as_mut() {
                selected.last_locator = Some(locator.clone());
            }
            if let Some(stored) = self
                .documents
                .iter_mut()
                .find(|stored| stored.id == document_id)
            {
                stored.last_locator = Some(locator);
            }
        }
    }

    pub(super) fn change_pdf_page(&mut self, delta: isize) {
        let Some(document) = self.selected_doc.clone() else {
            return;
        };
        let Some(ReaderContent::Pdf { page, .. }) = self.reader.as_ref() else {
            return;
        };
        let target = (page.page_index as isize + delta)
            .clamp(0, page.page_count.saturating_sub(1) as isize) as usize;
        if let Err(error) = self.render_pdf_page(&document, target) {
            self.reader_status = format!("Could not render page: {error:#}");
        }
    }

    pub(super) fn change_epub_chapter(&mut self, delta: isize) {
        let Some(ReaderContent::Epub { chapter, .. }) = self.reader.clone() else {
            return;
        };
        let target = chapter as isize + delta;
        self.goto_epub_chapter(target.max(0) as usize);
    }

    pub(super) fn goto_epub_chapter(&mut self, target: usize) {
        let Some(ReaderContent::Epub { book, chapter }) = self.reader.clone() else {
            return;
        };
        let total = book.chapters.len();
        if total == 0 {
            return;
        }
        let target = target.min(total - 1);
        self.reader = Some(ReaderContent::Epub {
            book,
            chapter: target,
        });
        if target != chapter {
            self.selected_text = None;
        }
        self.chapters_open = false;
        self.save_locator((target + 1).to_string());
    }

    // ---- PDF mouse geometry ----------------------------------------------

    fn normalized_point(&self, position: gpui::Point<Pixels>) -> Option<(f32, f32)> {
        let bounds = *self.image_bounds.borrow();
        let bounds = bounds?;
        let width = bounds.size.width.as_f32();
        let height = bounds.size.height.as_f32();
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let x = (position.x.as_f32() - bounds.origin.x.as_f32()) / width;
        let y = (position.y.as_f32() - bounds.origin.y.as_f32()) / height;
        Some((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
    }

    pub(super) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left || self.reader.is_none() {
            return;
        }
        self.focus_handle.focus(window, cx);
        if let Some((x, y)) = self.normalized_point(event.position) {
            self.drag_start = Some((x, y));
            self.drag_rect = Some(NormalizedRect {
                x,
                y,
                width: 0.0,
                height: 0.0,
            });
            cx.notify();
        }
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !event.dragging() {
            return;
        }
        if let (Some((start_x, start_y)), Some((x, y))) =
            (self.drag_start, self.normalized_point(event.position))
        {
            self.drag_rect = Some(NormalizedRect::from_points(start_x, start_y, x, y));
            cx.notify();
        }
    }

    pub(super) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        let Some((start_x, start_y)) = self.drag_start.take() else {
            return;
        };
        let (end_x, end_y) = self
            .normalized_point(event.position)
            .unwrap_or((start_x, start_y));
        let rect = NormalizedRect::from_points(start_x, start_y, end_x, end_y).clamped();
        self.drag_rect = None;
        if rect.is_meaningful() {
            self.finish_drag(rect, cx);
        }
        cx.notify();
    }

    fn finish_drag(&mut self, rect: NormalizedRect, cx: &mut Context<Self>) {
        let Some(document) = self.selected_doc.clone() else {
            return;
        };
        let provider = self.current_provider();
        match (self.mode, self.reader.clone()) {
            (ReaderMode::Crop, Some(ReaderContent::Pdf { page, .. })) => {
                match crop_png(&page.png, &rect) {
                    Ok(png) => {
                        let _ = self.paths.ensure();
                        let path = self
                            .paths
                            .crop_path(&format!("crop-{}.png", lecturo_domain::new_uuid_v7()));
                        match std::fs::write(&path, png) {
                            Ok(()) => {
                                self.create_draft(
                                    Some(&document),
                                    None,
                                    Some(path.to_string_lossy().into_owned()),
                                    &page.locator(),
                                    &provider,
                                    cx,
                                );
                                self.reader_status =
                                    "Cropped screenshot attached to a new draft.".to_owned();
                            }
                            Err(error) => {
                                self.reader_status = format!("Could not save crop: {error}");
                            }
                        }
                    }
                    Err(error) => self.reader_status = format!("Could not crop page: {error:#}"),
                }
            }
            (ReaderMode::Select, Some(ReaderContent::Pdf { page, .. })) => {
                let text = selection_text(&page.words, &rect);
                if text.trim().is_empty() {
                    self.reader_status = "No selectable words in that rectangle.".to_owned();
                } else {
                    self.selected_text = Some(text.clone());
                    let locator = page.locator();
                    if self.try_append_to_open_conversation(&document, &text, cx) {
                        self.reader_status =
                            "Excerpt appended to the open conversation.".to_owned();
                    } else {
                        self.create_draft(
                            Some(&document),
                            Some(text),
                            None,
                            &locator,
                            &provider,
                            cx,
                        );
                        self.reader_status =
                            "Excerpt captured as a draft; type a question and press Enter."
                                .to_owned();
                    }
                }
            }
            _ => {
                self.reader_status =
                    "Drag selection and crop work on PDF pages; use “Ask about this chapter” for EPUB."
                        .to_owned();
            }
        }
    }

    /// ADR 0005: if a sent conversation for this document is open and visible
    /// in the panel, the excerpt joins it instead of creating a draft.
    fn try_append_to_open_conversation(
        &mut self,
        document: &Document,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(conversation) = self.panel.conversation.clone() else {
            return false;
        };
        if !util::should_append_to_open_conversation(
            self.panel_open,
            !conversation.is_draft(),
            conversation.document_id.as_deref(),
            &document.id,
        ) {
            return false;
        }
        if self.panel.busy {
            self.panel.input = text.to_owned();
            self.active_field = Some(Field::ChatComposer);
            self.reader_status =
                "The conversation is busy; your excerpt is waiting in the composer.".to_owned();
            cx.notify();
            return true;
        }
        self.panel.provider = conversation.provider.clone();
        self.active_field = Some(Field::ChatComposer);
        self.start_panel_send(text.to_owned(), cx);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_draft(
        &mut self,
        document: Option<&Document>,
        excerpt: Option<String>,
        image_path: Option<String>,
        locator: &str,
        provider: &str,
        cx: &mut Context<Self>,
    ) {
        match self.chat.create_draft(
            document.map(|document| document.id.as_str()),
            excerpt.as_deref(),
            image_path.as_deref(),
            locator,
            provider,
        ) {
            Ok(conversation) => {
                self.panel_open = true;
                self.open_conversation_in_panel(conversation);
            }
            Err(error) => {
                self.reader_status = format!("Could not create draft: {error:#}");
            }
        }
        cx.notify();
    }

    pub(super) fn has_chat_in_reach(&self, document_id: &str) -> bool {
        self.chat
            .draft_for_document(document_id)
            .ok()
            .flatten()
            .is_some()
            || self
                .chat
                .active_for_document(document_id)
                .ok()
                .flatten()
                .is_some()
    }

    /// The reader's chat icon: newest draft, else the active conversation,
    /// else the Chats list (C# `MainViewModel.OpenReaderChat`).
    pub(super) fn open_reader_chat(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.selected_doc.clone() {
            let draft = self
                .chat
                .draft_for_document(&document.id)
                .ok()
                .flatten()
                .map(|conversation| conversation.id);
            let active = self
                .chat
                .active_for_document(&document.id)
                .ok()
                .flatten()
                .map(|conversation| conversation.id);
            match util::choose_panel_target(draft, active) {
                PanelTarget::Draft(id) | PanelTarget::ActiveConversation(id) => {
                    if let Some(conversation) =
                        self.chat.chats().get_conversation(&id).ok().flatten()
                    {
                        self.panel_open = true;
                        self.open_conversation_in_panel(conversation);
                    }
                }
                PanelTarget::ChatsList => {
                    self.screen = Screen::Chats;
                    self.chats_tab = ChatsTab::Conversations;
                    self.refresh_chat_lists();
                    self.active_field = None;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn ask_about_chapter(
        &mut self,
        text: String,
        chapter: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.selected_doc.clone() else {
            return;
        };
        let provider = self.current_provider();
        self.create_draft(
            Some(&document),
            Some(text),
            None,
            &(chapter + 1).to_string(),
            &provider,
            cx,
        );
        self.reader_status = "Chapter captured as a draft; ask a question.".to_owned();
        cx.notify();
    }

    // ---- Rendering --------------------------------------------------------

    pub(super) fn render_reader(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(document) = self.selected_doc.clone() else {
            return div()
                .id("reader-empty-screen")
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("No document open"),
                )
                .child(widgets::meta(
                    "Open a document from the Library, or a conversation from Chats.",
                ));
        };

        let has_pdf = matches!(self.reader, Some(ReaderContent::Pdf { .. }));
        let has_chat = self.has_chat_in_reach(&document.id);
        let mut top_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py(px(10.0))
            .bg(rgb(theme::SURFACE))
            .border_b_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .child(
                widgets::ghost_button("reader-back", "← Library").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.panel_open = false;
                        this.screen = Screen::Library;
                        this.active_field = None;
                        this.refresh_library();
                        cx.notify();
                    },
                )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ON_SURFACE))
                            .line_clamp(1)
                            .child(document.title.clone()),
                    )
                    .child(widgets::meta(self.active_model_label())),
            );

        if has_pdf {
            top_bar = top_bar.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        widgets::chip(
                            "reader-mode-select",
                            "Select",
                            self.mode == ReaderMode::Select,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mode = ReaderMode::Select;
                            this.reader_status =
                                "Selection mode: drag over the page to capture words.".to_owned();
                            cx.notify();
                        })),
                    )
                    .child(
                        widgets::chip("reader-mode-crop", "Crop", self.mode == ReaderMode::Crop)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mode = ReaderMode::Crop;
                                this.reader_status =
                                    "Crop mode: drag to capture a screenshot.".to_owned();
                                cx.notify();
                            })),
                    ),
            );
        }

        let chat_button = if has_chat {
            widgets::primary_button("reader-chat", "Chat ●")
        } else {
            widgets::ghost_button("reader-chat", "Chat")
        };
        top_bar = top_bar.child(chat_button.on_click(cx.listener(|this, _, _, cx| {
            this.open_reader_chat(cx);
        })));

        if has_pdf {
            let crop_label = if self.mode == ReaderMode::Crop {
                "Camera ●"
            } else {
                "Camera"
            };
            top_bar = top_bar.child(widgets::ghost_button("reader-camera", crop_label).on_click(
                cx.listener(|this, _, _, cx| {
                    this.mode = if this.mode == ReaderMode::Crop {
                        ReaderMode::Select
                    } else {
                        ReaderMode::Crop
                    };
                    this.reader_status = if this.mode == ReaderMode::Crop {
                        "Crop mode: drag to capture a screenshot.".to_owned()
                    } else {
                        "Selection mode: drag over the page to capture words.".to_owned()
                    };
                    cx.notify();
                }),
            ));
        }

        let mut screen = div()
            .id("reader-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(top_bar);
        if !self.reader_status.is_empty() {
            screen = screen.child(div().px(px(20.0)).pt(px(8.0)).child(widgets::notice(
                &self.reader_status,
                util::looks_like_error(&self.reader_status),
            )));
        }
        screen = screen.child(self.render_reader_body(cx));
        screen
    }

    fn render_reader_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div()
            .id("reader-scroll")
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(24.0))
            .py(px(20.0))
            .bg(rgb(theme::PAPER));
        match self.reader.clone() {
            Some(ReaderContent::Pdf { page, png_path }) => {
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(widgets::ghost_button("reader-prev-page", "Prev").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.change_pdf_page(-1);
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(theme::INK))
                                .child(format!(
                                    "Page {} of {}",
                                    page.page_index + 1,
                                    page.page_count
                                )),
                        )
                        .child(widgets::ghost_button("reader-next-page", "Next").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.change_pdf_page(1);
                                cx.notify();
                            }),
                        )),
                );
                let display_width = 640.0_f32;
                let display_height =
                    (page.height as f32 / page.width.max(1) as f32) * display_width;
                let paint_rect = self.drag_rect;
                let bounds_store = self.image_bounds.clone();
                body = body.child(
                    div()
                        .id("pdf-page")
                        .relative()
                        .w(px(display_width))
                        .h(px(display_height))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(theme::PAPER_LINE))
                        .bg(rgb(theme::WHITE))
                        .child(img(png_path).w_full().h_full())
                        .child(
                            canvas(
                                move |bounds, _window, _cx| {
                                    *bounds_store.borrow_mut() = Some(bounds);
                                },
                                move |bounds, _state, window, _cx| {
                                    if let Some(rect) = paint_rect {
                                        let x = px(rect.x * bounds.size.width.as_f32());
                                        let y = px(rect.y * bounds.size.height.as_f32());
                                        let width = px(rect.width * bounds.size.width.as_f32());
                                        let height = px(rect.height * bounds.size.height.as_f32());
                                        let overlay = Bounds::new(
                                            point(bounds.origin.x + x, bounds.origin.y + y),
                                            size(width, height),
                                        );
                                        window.paint_quad(fill(
                                            overlay,
                                            hsla(0.72, 0.42, 0.55, 0.26),
                                        ));
                                    }
                                },
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                        .on_mouse_move(cx.listener(Self::on_mouse_move))
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up)),
                );
                if let Some(text) = &self.selected_text {
                    body = body.child(
                        div()
                            .w(px(display_width))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_3()
                            .rounded_md()
                            .bg(rgb(theme::WHITE))
                            .border_1()
                            .border_color(rgb(theme::PAPER_LINE))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::ON_SURFACE_VARIANT))
                                    .child("SELECTED EXCERPT"),
                            )
                            .child(
                                div()
                                    .font_family(theme::SERIF_FONT)
                                    .text_size(px(15.0))
                                    .text_color(rgb(theme::INK))
                                    .child(util::preview(text, 500)),
                            ),
                    );
                }
            }
            Some(ReaderContent::Epub { book, chapter }) => {
                let total = book.chapters.len();
                let Some(item) = book.chapters.get(chapter).cloned() else {
                    body = body.child(widgets::meta("This EPUB has no readable chapters."));
                    return body;
                };
                let toolbar = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        widgets::ghost_button(
                            "reader-contents-toggle",
                            if self.chapters_open {
                                "Contents ▴"
                            } else {
                                "Contents ▾"
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chapters_open = !this.chapters_open;
                            cx.notify();
                        })),
                    )
                    .child(
                        widgets::ghost_button("reader-prev-chapter", "Prev").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.change_epub_chapter(-1);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::INK))
                                    .child(item.title.clone()),
                            )
                            .child(widgets::meta(format!(
                                "Chapter {} of {}",
                                chapter + 1,
                                total
                            ))),
                    )
                    .child(
                        widgets::ghost_button("reader-next-chapter", "Next").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.change_epub_chapter(1);
                                cx.notify();
                            },
                        )),
                    )
                    .child(div().flex_1())
                    .child(
                        widgets::primary_button("reader-ask-chapter", "Ask about this chapter")
                            .on_click(cx.listener({
                                let text = item.text.clone();
                                move |this, _, _, cx| {
                                    this.ask_about_chapter(text.clone(), chapter, cx);
                                }
                            })),
                    );
                body = body.child(toolbar);
                if self.chapters_open {
                    let mut list = div()
                        .id("chapters-list")
                        .w(px(720.0))
                        .max_h(px(260.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded(px(14.0))
                        .bg(rgb(theme::WHITE))
                        .border_1()
                        .border_color(rgb(theme::PAPER_LINE));
                    for (index, entry) in book.chapters.iter().enumerate() {
                        let selected = index == chapter;
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("chapter-row-{index}")))
                                .px_3()
                                .py(px(6.0))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if selected {
                                    rgb(theme::SECONDARY_CONTAINER)
                                } else {
                                    rgb(theme::WHITE)
                                })
                                .hover(|style| style.bg(rgb(theme::SURFACE_LOW)))
                                .text_size(px(13.0))
                                .text_color(if selected {
                                    rgb(theme::ON_SECONDARY_CONTAINER)
                                } else {
                                    rgb(theme::ON_SURFACE)
                                })
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .child(format!("{} · {}", index + 1, entry.title))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.goto_epub_chapter(index);
                                    cx.notify();
                                })),
                        );
                    }
                    body = body.child(list);
                }
                let mut text_column = div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .w(px(720.0))
                    .max_w_full()
                    .p(px(32.0))
                    .rounded(px(16.0))
                    .bg(rgb(theme::WHITE))
                    .border_1()
                    .border_color(rgb(theme::PAPER_LINE))
                    .font_family(theme::SERIF_FONT)
                    .text_size(px(19.0))
                    .line_height(relative(1.55))
                    .text_color(rgb(theme::INK));
                let mut body_text = item.text.trim().to_owned();
                if body_text.is_empty() {
                    body_text = "This chapter has no extractable text.".to_owned();
                }
                for paragraph in body_text.split("\n\n") {
                    let cleaned = paragraph
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    if cleaned.is_empty() {
                        continue;
                    }
                    text_column = text_column.child(div().child(cleaned));
                }
                body = body.child(text_column);
            }
            None => {
                let message = if self.reader_status.is_empty() {
                    "Could not load this document.".to_owned()
                } else {
                    self.reader_status.clone()
                };
                body = body.child(widgets::meta(message));
            }
        }
        body
    }
}
