//! Reader screen: PDFium pages with drag selection and crop, EPUB chapters
//! with a contents list, locator persistence, and capture-to-draft wiring.

use gpui::{canvas, fill, hsla, img, point, relative, rgba, size, BoxShadow};

use super::util::PanelTarget;
use super::widgets::FocusableControl;
use super::*;
use crate::reader::{chapter_paragraphs, crop_png, read_epub, search_word_indices, selection_text};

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
        self.reader_page_jump.clear();
        self.reader_search.clear();
        self.reader_zoom = 1.0;
        self.epub_selection.clear();
        self.epub_selection_anchor = None;
        self.epub_selected_chapter = None;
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
        self.reader_page_jump.clear();
        self.reader_search.clear();
        self.reader_zoom = 1.0;
        self.epub_selection.clear();
        self.epub_selection_anchor = None;
        self.epub_selected_chapter = None;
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
                        self.reader_status = format!(
                            "Could not open this PDF: {}",
                            util::user_error(&format!("{error:#}"))
                        );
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
                        self.reader_status = format!(
                            "Could not read this EPUB: {}",
                            util::user_error(&format!("{error:#}"))
                        );
                    }
                },
                Err(error) => {
                    self.reader_status = format!(
                        "Could not read this document: {}",
                        util::user_error(&format!("{error:#}"))
                    );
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
        if let Some(ReaderContent::Pdf { page, .. }) = self.reader.as_ref() {
            self.reader_page_jump = (page.page_index + 1).to_string();
        }
        self.reload_editor_from_field();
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
            self.reader_status = format!(
                "Could not render page: {}",
                util::user_error(&format!("{error:#}"))
            );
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
            self.epub_selection.clear();
            self.epub_selection_anchor = None;
            self.epub_selected_chapter = None;
        }
        self.chapters_open = false;
        self.save_locator((target + 1).to_string());
    }

    // ---- PDF zoom, page jump and in-document search ----------------------

    pub(super) fn zoom_reader(&mut self, delta: f32, cx: &mut Context<Self>) {
        if !matches!(self.reader, Some(ReaderContent::Pdf { .. })) {
            return;
        }
        self.reader_zoom = (self.reader_zoom + delta).clamp(0.5, 2.5);
        self.reader_status = format!(
            "Zoom {}% of fit-width.",
            (self.reader_zoom * 100.0).round() as i32
        );
        cx.notify();
    }

    pub(super) fn reset_reader_zoom(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.reader, Some(ReaderContent::Pdf { .. })) {
            return;
        }
        self.reader_zoom = 1.0;
        self.reader_status = "Page fits the reading column.".to_owned();
        cx.notify();
    }

    pub(super) fn jump_to_reader_page(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.selected_doc.clone() else {
            return;
        };
        let Some(ReaderContent::Pdf { page, .. }) = self.reader.as_ref() else {
            return;
        };
        let page_count = page.page_count;
        let raw = self.reader_page_jump.trim().to_owned();
        match raw.parse::<usize>() {
            Ok(number) if (1..=page_count).contains(&number) => {
                if let Err(error) = self.render_pdf_page(&document, number - 1) {
                    self.reader_status = format!(
                        "Could not render page: {}",
                        util::user_error(&format!("{error:#}"))
                    );
                } else {
                    self.reader_status = format!("Jumped to page {number}.");
                }
                self.focus_after_render("reader-page");
            }
            _ => {
                self.reader_status = format!("Enter a page number from 1 to {page_count}.");
            }
        }
        cx.notify();
    }

    /// Current search match count and a sentence for the status line.
    pub(super) fn reader_search_status(&self) -> String {
        let query = self.reader_search.trim();
        if query.is_empty() {
            return "Type words to find in this page or chapter.".to_owned();
        }
        match &self.reader {
            Some(ReaderContent::Pdf { page, .. }) => {
                let matches = search_word_indices(&page.words, query).len();
                if matches == 0 {
                    format!("No matches for “{query}” on this page.")
                } else {
                    format!(
                        "{matches} matching word{} for “{query}” on this page.",
                        if matches == 1 { "" } else { "s" }
                    )
                }
            }
            Some(ReaderContent::Epub { book, chapter }) => {
                let count = book
                    .chapters
                    .get(*chapter)
                    .map(|item| {
                        item.text
                            .to_lowercase()
                            .matches(&query.to_lowercase())
                            .count()
                    })
                    .unwrap_or(0);
                if count == 0 {
                    format!("No matches for “{query}” in this chapter.")
                } else {
                    format!(
                        "{count} match{} for “{query}” in this chapter.",
                        if count == 1 { "" } else { "es" }
                    )
                }
            }
            None => String::new(),
        }
    }

    // ---- EPUB paragraph selection ----------------------------------------

    fn epub_selected_text(&self) -> String {
        let Some(ReaderContent::Epub { book, chapter }) = self.reader.as_ref() else {
            return String::new();
        };
        if self.epub_selected_chapter != Some(*chapter) {
            return String::new();
        }
        let Some(item) = book.chapters.get(*chapter) else {
            return String::new();
        };
        let paragraphs = chapter_paragraphs(item.text.trim());
        let mut indices = self.epub_selection.clone();
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .filter_map(|index| paragraphs.get(index).cloned())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub(super) fn toggle_epub_paragraph(
        &mut self,
        index: usize,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(ReaderContent::Epub { book, chapter }) = self.reader.as_ref() else {
            return;
        };
        let chapter_index = *chapter;
        let count = book
            .chapters
            .get(chapter_index)
            .map(|item| chapter_paragraphs(item.text.trim()).len())
            .unwrap_or(0);
        if index >= count {
            return;
        }
        if self.epub_selected_chapter != Some(chapter_index) {
            self.epub_selection.clear();
            self.epub_selection_anchor = None;
            self.epub_selected_chapter = Some(chapter_index);
        }
        if extend {
            if let Some(anchor) = self.epub_selection_anchor {
                let (start, end) = if anchor <= index {
                    (anchor, index)
                } else {
                    (index, anchor)
                };
                self.epub_selection = (start..=end).collect();
            } else {
                self.epub_selection = vec![index];
                self.epub_selection_anchor = Some(index);
            }
        } else if self.epub_selection == vec![index] {
            self.epub_selection.clear();
            self.epub_selection_anchor = None;
            self.epub_selected_chapter = None;
        } else {
            self.epub_selection = vec![index];
            self.epub_selection_anchor = Some(index);
        }
        let text = self.epub_selected_text();
        self.selected_text = if text.is_empty() { None } else { Some(text) };
        if !self.epub_selection.is_empty() {
            let chars = self
                .selected_text
                .as_ref()
                .map(|t| t.chars().count())
                .unwrap_or(0);
            self.reader_status = format!(
                "Passage selected ({chars} characters, ≈ {} tokens). Ask about this passage, or Shift+click to extend.",
                util::format_tokens(util::estimate_tokens(&self.selected_text.clone().unwrap_or_default()))
            );
        } else {
            self.reader_status = "Passage selection cleared.".to_owned();
        }
        cx.notify();
    }

    pub(super) fn ask_about_epub_selection(&mut self, cx: &mut Context<Self>) {
        let text = self.epub_selected_text();
        if text.trim().is_empty() {
            self.reader_status = "Select a paragraph first.".to_owned();
            cx.notify();
            return;
        }
        let chapter = match self.reader.as_ref() {
            Some(ReaderContent::Epub { chapter, .. }) => *chapter,
            _ => return,
        };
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
        self.reader_status = "Passage captured as a draft; ask a question.".to_owned();
        self.focus_after_render(&Field::ChatComposer.focus_key());
        cx.notify();
    }

    pub(super) fn ask_about_chapter_action(&mut self, cx: &mut Context<Self>) {
        let Some(ReaderContent::Epub { book, chapter }) = self.reader.as_ref() else {
            return;
        };
        let Some(item) = book.chapters.get(*chapter) else {
            return;
        };
        let text = item.text.trim().to_owned();
        if text.is_empty() {
            self.reader_status = "This chapter has no extractable text.".to_owned();
            cx.notify();
            return;
        }
        let chapter = *chapter;
        self.ask_about_chapter(text, chapter, cx);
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
        let page_handle = self.focus_handle_for("reader-page", cx);
        page_handle.focus(window, cx);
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
                                self.reader_status = format!(
                                    "Could not save crop: {}",
                                    util::user_error(&error.to_string())
                                );
                            }
                        }
                    }
                    Err(error) => {
                        self.reader_status = format!(
                            "Could not crop page: {}",
                            util::user_error(&format!("{error:#}"))
                        )
                    }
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
                    "Drag selection and crop work on PDF pages; in EPUB, click a paragraph to select a passage."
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
            if let Some(conversation) = self.panel.conversation.as_ref() {
                let id = conversation.id.clone();
                self.save_composer_draft(&id, text);
            }
            self.focus_after_render(&Field::ChatComposer.focus_key());
            self.reader_status =
                "The conversation is busy; your excerpt is waiting in the composer.".to_owned();
            cx.notify();
            return true;
        }
        self.panel.provider = conversation.provider.clone();
        self.focus_after_render(&Field::ChatComposer.focus_key());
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
                self.reader_status = format!(
                    "Could not create draft: {}",
                    util::user_error(&format!("{error:#}"))
                );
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

    /// The reader's chat button always keeps the chat docked: it opens the
    /// newest draft or active conversation for this document, or an empty dock
    /// with New conversation and saved prompts. It never leaves the reader.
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
                    self.panel_open = true;
                    if self.panel.conversation.is_none() {
                        let provider = self.current_provider();
                        self.panel = ChatPanelState::empty(provider);
                        self.panel_provider_menu_open = false;
                        self.panel_prompt_menu_open = false;
                    }
                    self.focus_after_render("panel-new-conversation");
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
        let chars = self
            .reader
            .as_ref()
            .and_then(|content| match content {
                ReaderContent::Epub { book, chapter } => book.chapters.get(*chapter),
                _ => None,
            })
            .map(|item| item.text.chars().count())
            .unwrap_or(0);
        self.reader_status =
            format!("Whole chapter captured ({chars} characters) as a draft; ask a question.");
        self.focus_after_render(&Field::ChatComposer.focus_key());
        cx.notify();
    }

    pub(super) fn leave_reader_to_library(&mut self, cx: &mut Context<Self>) {
        self.panel_open = false;
        self.active_field = None;
        self.editor = None;
        self.go_to_inner(Screen::Library, cx);
    }

    pub(super) fn set_reader_mode(&mut self, mode: ReaderMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.reader_status = match mode {
            ReaderMode::Select => {
                if matches!(self.reader, Some(ReaderContent::Epub { .. })) {
                    "Click a paragraph to select a passage; Shift+click extends the selection."
                        .to_owned()
                } else {
                    "Selection mode: drag over the page to capture words.".to_owned()
                }
            }
            ReaderMode::Crop => "Crop mode: drag over the page to capture a screenshot.".to_owned(),
        };
        cx.notify();
    }

    pub(super) fn toggle_camera_mode(&mut self, cx: &mut Context<Self>) {
        let mode = if self.mode == ReaderMode::Crop {
            ReaderMode::Select
        } else {
            ReaderMode::Crop
        };
        self.set_reader_mode(mode, cx);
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
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::CREAM))
                        .child("No document open"),
                )
                .child(widgets::chrome_meta(
                    "Open a document from the Library, or a conversation from Chats.",
                ));
        };

        let look = self.look();
        let has_pdf = matches!(self.reader, Some(ReaderContent::Pdf { .. }));
        let has_chat = self.has_chat_in_reach(&document.id);
        let back_handle = self.focus_handle_for("reader-back", cx);
        let mut top_bar = widgets::top_bar(look)
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py(px(10.0))
            .child(
                widgets::chrome_button("reader-back", "← Library", look)
                    .control_focus(&back_handle, "Back to the Library", Role::Button)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.leave_reader_to_library(cx);
                    })),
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
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::CREAM))
                            .line_clamp(1)
                            .child(document.title.clone()),
                    )
                    .child(widgets::chrome_meta(self.active_model_label())),
            );

        if has_pdf {
            let select_handle = self.focus_handle_for("reader-mode-select", cx);
            let crop_handle = self.focus_handle_for("reader-mode-crop", cx);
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
                        .control_focus(&select_handle, "Text selection mode", Role::Tab)
                        .aria_selected(self.mode == ReaderMode::Select)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_reader_mode(ReaderMode::Select, cx);
                        })),
                    )
                    .child(
                        widgets::chip("reader-mode-crop", "Crop", self.mode == ReaderMode::Crop)
                            .control_focus(&crop_handle, "Screenshot crop mode", Role::Tab)
                            .aria_selected(self.mode == ReaderMode::Crop)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_reader_mode(ReaderMode::Crop, cx);
                            })),
                    ),
            );
        }

        let chat_handle = self.focus_handle_for("reader-chat", cx);
        let chat_button = if has_chat {
            widgets::primary_button("reader-chat", "Chat ●")
        } else {
            widgets::chrome_button("reader-chat", "Chat", look)
        };
        top_bar = top_bar.child(
            chat_button
                .control_focus(
                    &chat_handle,
                    "Open the document chat dock (Ctrl+B)",
                    Role::Button,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_reader_chat(cx);
                })),
        );

        if has_pdf {
            let camera_handle = self.focus_handle_for("reader-camera", cx);
            let crop_label = if self.mode == ReaderMode::Crop {
                "Camera ●"
            } else {
                "Camera"
            };
            top_bar = top_bar.child(
                widgets::chrome_button("reader-camera", crop_label, look)
                    .control_focus(&camera_handle, "Toggle screenshot crop mode", Role::Button)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_camera_mode(cx);
                    })),
            );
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
                look,
            )));
        }
        screen = screen.child(self.render_reader_body(cx));
        screen
    }

    /// The document reading surface: an opaque parchment sheet (Q22) with a
    /// tooled inner rule and page-stack shadows resting on the leather desk.
    fn render_reader_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look();
        let page_handle = self.focus_handle_for("reader-page", cx);
        let viewport_store = self.reader_viewport.clone();
        let measure = canvas(
            move |bounds, _window, _cx| {
                if bounds.size.width.as_f32() > 0.0 {
                    *viewport_store.borrow_mut() = Some(bounds.size.width.as_f32());
                }
            },
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let scroll = div()
            .id("reader-scroll")
            .track_focus(&page_handle)
            .role(Role::Document)
            .aria_label("Reading surface. Page keys turn pages; Ctrl+Plus and Minus zoom.")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .overflow_x_scroll()
            .px(px(24.0))
            .py(px(20.0));
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(measure)
            .child(scroll);

        let scroll_content = match self.reader.clone() {
            Some(ReaderContent::Pdf { page, png_path }) => {
                let viewport = if self.reader_last_viewport > 0.0 {
                    self.reader_last_viewport
                } else {
                    760.0
                };
                let base_width = (viewport - 48.0).max(280.0);
                let display_width = (base_width * self.reader_zoom).max(220.0);
                let display_height =
                    (page.height as f32 / page.width.max(1) as f32) * display_width;
                let search_rects: Vec<(f32, f32, f32, f32)> =
                    search_word_indices(&page.words, self.reader_search.trim())
                        .into_iter()
                        .filter_map(|index| page.words.get(index))
                        .map(|word| (word.x, word.y, word.width, word.height))
                        .collect();

                let prev_handle = self.focus_handle_for("reader-prev-page", cx);
                let next_handle = self.focus_handle_for("reader-next-page", cx);
                let jump_handle = self.focus_handle_for("reader-page-go", cx);
                let zoom_out_handle = self.focus_handle_for("reader-zoom-out", cx);
                let zoom_in_handle = self.focus_handle_for("reader-zoom-in", cx);
                let fit_handle = self.focus_handle_for("reader-zoom-fit", cx);
                let prev_button = if page.page_index > 0 {
                    widgets::ghost_button("reader-prev-page", "Prev")
                        .control_focus(&prev_handle, "Previous page (PageUp)", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_pdf_page(-1);
                            cx.notify();
                        }))
                } else {
                    widgets::disabled_button("reader-prev-page", "Prev").control_focus(
                        &prev_handle,
                        "Already on the first page",
                        Role::Button,
                    )
                };
                let next_button = if page.page_index + 1 < page.page_count {
                    widgets::ghost_button("reader-next-page", "Next")
                        .control_focus(&next_handle, "Next page (PageDown)", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_pdf_page(1);
                            cx.notify();
                        }))
                } else {
                    widgets::disabled_button("reader-next-page", "Next").control_focus(
                        &next_handle,
                        "Already on the last page",
                        Role::Button,
                    )
                };
                let toolbar = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(prev_button)
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(theme::INK))
                            .child(format!(
                                "Page {} of {}",
                                page.page_index + 1,
                                page.page_count
                            )),
                    )
                    .child(next_button)
                    .child(widgets::meta("Go to"))
                    .child(div().w(px(72.0)).child(self.field_view(
                        cx,
                        Field::ReaderPageJump,
                        &self.reader_page_jump,
                        "Page",
                        32.0,
                    )))
                    .child(
                        widgets::ghost_button("reader-page-go", "Go")
                            .control_focus(
                                &jump_handle,
                                "Jump to the typed page number",
                                Role::Button,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.jump_to_reader_page(cx);
                            })),
                    )
                    .child(widgets::meta("Zoom"))
                    .child(
                        widgets::ghost_button("reader-zoom-out", "−")
                            .control_focus(&zoom_out_handle, "Zoom out (Ctrl+Minus)", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom_reader(-0.1, cx);
                            })),
                    )
                    .child(widgets::meta(format!(
                        "{}%",
                        (self.reader_zoom * 100.0).round() as i32
                    )))
                    .child(
                        widgets::ghost_button("reader-zoom-in", "+")
                            .control_focus(&zoom_in_handle, "Zoom in (Ctrl+Plus)", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom_reader(0.1, cx);
                            })),
                    )
                    .child(
                        widgets::ghost_button("reader-zoom-fit", "Fit width")
                            .control_focus(
                                &fit_handle,
                                "Fit the page to the column (Ctrl+0)",
                                Role::Button,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reset_reader_zoom(cx);
                            })),
                    );
                let search_row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().w(px(240.0)).child(self.field_view(
                        cx,
                        Field::ReaderSearch,
                        &self.reader_search,
                        "Find on this page (Ctrl+F)…",
                        32.0,
                    )))
                    .child(widgets::meta(if self.reader_search.trim().is_empty() {
                        "Ctrl+F".to_owned()
                    } else {
                        self.reader_search_status()
                    }));
                let paint_rect = self.drag_rect;
                let bounds_store = self.image_bounds.clone();
                let paint_matches = search_rects.clone();
                let page_div = div()
                    .id("pdf-page")
                    .relative()
                    .w(px(display_width))
                    .h(px(display_height))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme::PAPER_LINE))
                    .bg(rgb(theme::WHITE))
                    .shadow(vec![BoxShadow::new(
                        px(0.0),
                        px(10.0),
                        rgba(0x160C_0740).into(),
                    )
                    .blur_radius(px(26.0))])
                    .child(img(png_path).w_full().h_full())
                    .child(
                        canvas(
                            move |bounds, _window, _cx| {
                                *bounds_store.borrow_mut() = Some(bounds);
                            },
                            move |bounds, _state, window, _cx| {
                                if !paint_matches.is_empty() {
                                    for (x, y, width, height) in &paint_matches {
                                        let highlight = Bounds::new(
                                            point(
                                                bounds.origin.x
                                                    + px(*x * bounds.size.width.as_f32()),
                                                bounds.origin.y
                                                    + px(*y * bounds.size.height.as_f32()),
                                            ),
                                            size(
                                                px((*width * bounds.size.width.as_f32()).max(2.0)),
                                                px((*height * bounds.size.height.as_f32())
                                                    .max(2.0)),
                                            ),
                                        );
                                        window.paint_quad(fill(
                                            highlight,
                                            hsla(0.13, 0.85, 0.55, 0.38),
                                        ));
                                    }
                                }
                                if let Some(rect) = paint_rect {
                                    let x = px(rect.x * bounds.size.width.as_f32());
                                    let y = px(rect.y * bounds.size.height.as_f32());
                                    let width = px(rect.width * bounds.size.width.as_f32());
                                    let height = px(rect.height * bounds.size.height.as_f32());
                                    let overlay = Bounds::new(
                                        point(bounds.origin.x + x, bounds.origin.y + y),
                                        size(width, height),
                                    );
                                    window.paint_quad(fill(overlay, hsla(0.72, 0.42, 0.55, 0.26)));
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
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up));

                let mut column = div()
                    .w_full()
                    .min_w(px(display_width + 48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(toolbar)
                    .child(search_row)
                    .child(page_div);
                if let Some(text) = &self.selected_text {
                    let copy_handle = self.focus_handle_for("reader-copy-excerpt", cx);
                    column = column.child(
                        widgets::inset_card(look)
                            .w(px(display_width.min(760.0)))
                            .max_w_full()
                            .gap_1()
                            .p_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(widgets::eyebrow("SELECTED EXCERPT"))
                                    .child(
                                        widgets::ghost_button("reader-copy-excerpt", "Copy")
                                            .control_focus(
                                                &copy_handle,
                                                "Copy the selected excerpt",
                                                Role::Button,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(text) = this.selected_text.clone() {
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(text),
                                                    );
                                                    this.notify_info("Copied excerpt.");
                                                }
                                            })),
                                    ),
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
                column
            }
            Some(ReaderContent::Epub { book, chapter }) => {
                let total = book.chapters.len();
                let Some(item) = book.chapters.get(chapter).cloned() else {
                    return Self::reading_sheet(
                        look,
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .p_4()
                            .child(widgets::meta("This EPUB has no readable chapters.")),
                    );
                };
                let paragraphs = chapter_paragraphs(item.text.trim());
                let paragraphs = if paragraphs.is_empty() {
                    vec!["This chapter has no extractable text.".to_owned()]
                } else {
                    paragraphs
                };
                let selected_here = self.epub_selected_chapter == Some(chapter);
                let selected_text = if selected_here {
                    self.epub_selected_text()
                } else {
                    String::new()
                };
                let whole_chars = item.text.trim().chars().count();
                let whole_tokens = util::estimate_tokens(item.text.trim());
                let contents_handle = self.focus_handle_for("reader-contents-toggle", cx);
                let prev_handle = self.focus_handle_for("reader-prev-chapter", cx);
                let next_handle = self.focus_handle_for("reader-next-chapter", cx);
                let ask_handle = self.focus_handle_for("reader-ask-chapter", cx);
                let prev_button = if chapter > 0 {
                    widgets::ghost_button("reader-prev-chapter", "Prev")
                        .control_focus(&prev_handle, "Previous chapter (PageUp)", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_epub_chapter(-1);
                            cx.notify();
                        }))
                } else {
                    widgets::disabled_button("reader-prev-chapter", "Prev").control_focus(
                        &prev_handle,
                        "Already on the first chapter",
                        Role::Button,
                    )
                };
                let next_button = if chapter + 1 < total {
                    widgets::ghost_button("reader-next-chapter", "Next")
                        .control_focus(&next_handle, "Next chapter (PageDown)", Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_epub_chapter(1);
                            cx.notify();
                        }))
                } else {
                    widgets::disabled_button("reader-next-chapter", "Next").control_focus(
                        &next_handle,
                        "Already on the last chapter",
                        Role::Button,
                    )
                };
                let whole_button = if selected_text.trim().is_empty() {
                    widgets::primary_button("reader-ask-chapter", "Ask about whole chapter")
                } else {
                    widgets::ghost_button("reader-ask-chapter", "Ask about whole chapter")
                }
                .control_focus(
                    &ask_handle,
                    format!(
                        "Ask about the whole chapter ({whole_chars} characters, about {whole_tokens} tokens)"
                    ),
                    Role::Button,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ask_about_chapter_action(cx);
                }));
                let toolbar = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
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
                        .control_focus(&contents_handle, "Show the table of contents", Role::Button)
                        .aria_expanded(self.chapters_open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chapters_open = !this.chapters_open;
                            cx.notify();
                        })),
                    )
                    .child(prev_button)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::INK))
                                    .child(item.title.clone()),
                            )
                            .child(widgets::meta(format!(
                                "Chapter {} of {}",
                                chapter + 1,
                                total
                            ))),
                    )
                    .child(next_button)
                    .child(whole_button)
                    .child(widgets::meta(format!(
                        "Whole chapter: {whole_chars} chars ≈ ~{whole_tokens} tokens"
                    )));
                let search_row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().w(px(240.0)).child(self.field_view(
                        cx,
                        Field::ReaderSearch,
                        &self.reader_search,
                        "Find in this chapter (Ctrl+F)…",
                        32.0,
                    )))
                    .child(widgets::meta(if self.reader_search.trim().is_empty() {
                        "Ctrl+F".to_owned()
                    } else {
                        self.reader_search_status()
                    }));
                let mut column = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(toolbar)
                    .child(search_row);

                if self.chapters_open {
                    let mut list = widgets::inset_card(look)
                        .id("chapters-list")
                        .w(px(720.0))
                        .max_w_full()
                        .max_h(px(260.0))
                        .overflow_y_scroll()
                        .gap_1()
                        .p_2();
                    for (index, entry) in book.chapters.iter().enumerate() {
                        let selected = index == chapter;
                        let handle = self.focus_handle_for(&format!("chapter-row:{index}"), cx);
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("chapter-row-{index}")))
                                .track_focus(&handle)
                                .tab_stop(true)
                                .role(Role::Button)
                                .aria_label(format!("Chapter {}: {}", index + 1, entry.title))
                                .aria_selected(selected)
                                .focus_visible(|style: StyleRefinement| {
                                    style
                                        .border_color(theme::focus_border())
                                        .shadow(theme::focus_ring())
                                })
                                .px_3()
                                .py(px(6.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(if selected {
                                    rgb(theme::BRASS)
                                } else {
                                    rgba(0xFBF3_E200)
                                })
                                .cursor_pointer()
                                .bg(if selected {
                                    rgb(theme::PARCHMENT_LIGHT)
                                } else {
                                    rgba(0xFBF3_E200)
                                })
                                .hover(|style| {
                                    style
                                        .bg(rgba(0xFFF9_ED80))
                                        .border_color(theme::ghost_border())
                                })
                                .text_size(px(13.0))
                                .text_color(if selected {
                                    rgb(theme::INK)
                                } else {
                                    rgb(theme::ON_SURFACE)
                                })
                                .font_weight(if selected {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .child(format!("{} · {}", index + 1, entry.title))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.goto_epub_chapter(index);
                                    cx.notify();
                                })),
                        );
                    }
                    column = column.child(list);
                }

                if !selected_text.trim().is_empty() {
                    let ask_selection_handle = self.focus_handle_for("reader-ask-selection", cx);
                    let clear_handle = self.focus_handle_for("reader-clear-selection", cx);
                    let copy_handle = self.focus_handle_for("reader-copy-excerpt", cx);
                    let tokens = util::estimate_tokens(&selected_text);
                    let chars = selected_text.chars().count();
                    column = column.child(
                        widgets::inset_card(look)
                            .w(px(720.0))
                            .max_w_full()
                            .gap_2()
                            .p_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(widgets::eyebrow("SELECTED PASSAGE"))
                                    .child(widgets::meta(format!(
                                        "{chars} chars ≈ ~{tokens} tokens"
                                    ))),
                            )
                            .child(
                                div()
                                    .font_family(theme::SERIF_FONT)
                                    .text_size(px(14.5))
                                    .line_height(relative(1.45))
                                    .text_color(rgb(theme::INK))
                                    .child(util::preview(&selected_text, 500)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        widgets::primary_button(
                                            "reader-ask-selection",
                                            "Ask about this passage",
                                        )
                                        .control_focus(
                                            &ask_selection_handle,
                                            "Ask about the selected passage",
                                            Role::Button,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.ask_about_epub_selection(cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        widgets::ghost_button("reader-copy-excerpt", "Copy")
                                            .control_focus(
                                                &copy_handle,
                                                "Copy the selected passage",
                                                Role::Button,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(text) = this.selected_text.clone() {
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(text),
                                                    );
                                                    this.notify_info("Copied passage.");
                                                }
                                            })),
                                    )
                                    .child(
                                        widgets::ghost_button("reader-clear-selection", "Clear")
                                            .control_focus(
                                                &clear_handle,
                                                "Clear the passage selection",
                                                Role::Button,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.epub_selection.clear();
                                                this.epub_selection_anchor = None;
                                                this.epub_selected_chapter = None;
                                                this.selected_text = None;
                                                this.reader_status =
                                                    "Passage selection cleared.".to_owned();
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    );
                }

                let mut text_column = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w(px(720.0))
                    .max_w_full()
                    .p(px(32.0))
                    .rounded(px(16.0))
                    .bg(rgb(theme::PARCHMENT_LIGHT))
                    .border_1()
                    .border_color(theme::ghost_border())
                    .shadow(look.vellum_shadow_sm())
                    .font_family(theme::SERIF_FONT)
                    .text_size(px(19.0))
                    .line_height(relative(1.55))
                    .text_color(rgb(theme::INK));
                for (index, paragraph) in paragraphs.iter().enumerate() {
                    let selected = selected_here && self.epub_selection.contains(&index);
                    let handle = self.focus_handle_for(&format!("epub-para:{index}"), cx);
                    text_column = text_column.child(
                        div()
                            .id(SharedString::from(format!("epub-para-{index}")))
                            .track_focus(&handle)
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label(format!(
                                "Paragraph {}. {}",
                                index + 1,
                                util::preview(paragraph, 80)
                            ))
                            .aria_selected(selected)
                            .focus_visible(|style: StyleRefinement| {
                                style
                                    .border_color(theme::focus_border())
                                    .shadow(theme::focus_ring())
                            })
                            .cursor_pointer()
                            .px_2()
                            .py_1()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if selected {
                                rgb(theme::BRASS)
                            } else {
                                rgba(0xFBF3_E200)
                            })
                            .bg(if selected {
                                rgb(theme::PARCHMENT_AGED)
                            } else {
                                rgba(0xFBF3_E200)
                            })
                            .hover(|style| style.bg(rgba(0xF1E3_C780)))
                            .child(paragraph.clone())
                            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                this.toggle_epub_paragraph(index, event.modifiers().shift, cx);
                            })),
                    );
                }
                column = column.child(text_column);
                column
            }
            None => {
                let message = if self.reader_status.is_empty() {
                    "Could not load this document.".to_owned()
                } else {
                    self.reader_status.clone()
                };
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(widgets::meta(message))
            }
        };

        body = body.child(scroll_content);
        Self::reading_sheet(look, body)
    }

    /// Mounts the reading scroll inside an opaque parchment sheet resting on
    /// the leather desk: warm paper, tooled inner rule, and page-stack edge
    /// shadows.
    fn reading_sheet(look: theme::Look, body: impl IntoElement) -> Div {
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .mx(px(18.0))
            .mt(px(14.0))
            .mb(px(18.0))
            .rounded(px(20.0))
            .border_1()
            .border_color(look.vellum_border())
            .bg(look.paper_sheet_fill())
            .shadow(look.paper_shadow())
            .overflow_hidden()
            .child(body)
            .child(backdrop::paper_grain())
            .child(widgets::tooling_frame(look, 20.0))
    }
}
