//! Library screen: Local documents with covers, import from disk / URL, and
//! the Calibre and Zotero remote-library tabs.

use std::sync::Arc;

use gpui::{img, FontWeight, ObjectFit};

use super::*;
use crate::covers;
use crate::fetch;
use crate::models::provenance_key;

fn config_hint(tab: LibraryTab) -> &'static str {
    match tab {
        LibraryTab::Calibre => "Set the Calibre Content Server URL in Settings.",
        LibraryTab::Zotero => "Add your Zotero user ID and API key in Settings.",
        LibraryTab::Local => "",
    }
}

impl DesktopApp {
    pub(super) fn refresh_library(&mut self) {
        self.documents = self.library.list().unwrap_or_default();
        self.doc_titles = self
            .documents
            .iter()
            .map(|document| (document.id.clone(), document.title.clone()))
            .collect();
        self.missing_docs = self
            .documents
            .iter()
            .filter(|document| self.library.is_missing(document))
            .map(|document| document.id.clone())
            .collect();
        self.cover_paths.clear();
        let _ = std::fs::create_dir_all(&self.covers_dir);
        let documents = self.documents.clone();
        for document in &documents {
            if self.missing_docs.contains(&document.id) {
                continue;
            }
            let path = covers::cover_path(&self.covers_dir, &document.id);
            if covers::load_cached_cover(&path).is_none() {
                let Ok(bytes) = self.library.read_bytes(document) else {
                    continue;
                };
                if document.format == DocumentFormat::Pdf && self.ensure_pdf_engine().is_err() {
                    continue;
                }
                let engine = if document.format == DocumentFormat::Pdf {
                    self.pdf_engine.as_ref()
                } else {
                    None
                };
                if covers::ensure_cover(
                    &self.covers_dir,
                    &document.id,
                    &bytes,
                    document.format,
                    engine,
                )
                .is_err()
                {
                    continue;
                }
            }
            if path.is_file() {
                self.cover_paths.insert(document.id.clone(), path);
            }
        }
        self.downloaded_keys = self.catalog.downloaded_keys().unwrap_or_default();
    }

    /// Opens a library document in the reader, clearing and collapsing the
    /// panel like the C# `MainViewModel.OpenDocument`.
    pub(super) fn open_document_from_library(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(document) = self.library.get(id).ok().flatten() else {
            self.library_status = "That document is no longer in the library.".to_owned();
            cx.notify();
            return;
        };
        self.clear_panel();
        self.panel_open = false;
        self.load_document_into_reader(document);
        self.screen = Screen::Reader;
        self.active_field = None;
        self.refresh_library();
        cx.notify();
    }

    // ---- Local import -----------------------------------------------------

    pub(super) fn spawn_import_paths(&mut self, paths: Vec<PathBuf>, _cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if self.library_busy {
            self.library_status = "An import is already running.".to_owned();
            return;
        }
        self.library_busy = true;
        self.library_status = format!("Importing {} file(s)…", paths.len());
        let library = Arc::clone(&self.library);
        let tx = self.task_tx.clone();
        std::thread::spawn(move || {
            let mut imported = Vec::new();
            let mut error = None;
            for path in paths {
                match library.import_file(&path) {
                    Ok(document) => imported.push(document),
                    Err(failure) => {
                        error = Some(format!("Could not import {}: {failure:#}", path.display()));
                        break;
                    }
                }
            }
            let result = match error {
                Some(error) => Err(error),
                None => Ok(imported),
            };
            let _ = tx.send(TaskMessage::ImportPathsDone { result });
        });
    }

    pub(super) fn finish_import_paths(
        &mut self,
        result: Result<Vec<Document>, String>,
        cx: &mut Context<Self>,
    ) {
        self.library_busy = false;
        match result {
            Ok(documents) => {
                let count = documents.len();
                self.library_status = format!("Imported {count} document(s).");
                self.refresh_library();
            }
            Err(error) => {
                self.library_status = format!("Import failed: {error}");
                self.status = format!("Import failed: {error}");
            }
        }
        cx.notify();
    }

    pub(super) fn import_path_from_field(&mut self, cx: &mut Context<Self>) {
        let path = self.library_path.trim().to_owned();
        if path.is_empty() {
            self.library_status = "Paste a PDF or EPUB path to import.".to_owned();
            cx.notify();
            return;
        }
        self.library_path.clear();
        self.spawn_import_paths(vec![PathBuf::from(path)], cx);
        cx.notify();
    }

    pub(super) fn pick_import_files(&mut self, cx: &mut Context<Self>) {
        let picked = rfd::FileDialog::new()
            .add_filter("Documents (PDF, EPUB)", &["pdf", "epub"])
            .pick_files();
        if let Some(paths) = picked {
            if paths.is_empty() {
                self.library_status = "No files were chosen.".to_owned();
            } else {
                self.spawn_import_paths(paths, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn spawn_url_import(&mut self, url: String, _cx: &mut Context<Self>) {
        if self.library_busy {
            self.library_status = "An import is already running.".to_owned();
            return;
        }
        self.library_busy = true;
        self.library_status = format!("Downloading {url}…");
        let library = Arc::clone(&self.library);
        let tx = self.task_tx.clone();
        let download_url = url.clone();
        std::thread::spawn(move || {
            let result = fetch::fetch_document(&download_url)
                .and_then(|fetched| library.import_bytes(&fetched.title, &fetched.bytes))
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(TaskMessage::UrlImportDone {
                url: download_url,
                result,
            });
        });
    }

    pub(super) fn import_url_from_field(&mut self, cx: &mut Context<Self>) {
        let url = match util::validate_http_url(&self.library_url) {
            Ok(url) => url,
            Err(error) => {
                self.library_status = error;
                cx.notify();
                return;
            }
        };
        self.library_url.clear();
        self.spawn_url_import(url, cx);
        cx.notify();
    }

    pub(super) fn finish_url_import(
        &mut self,
        _url: &str,
        result: Result<Document, String>,
        cx: &mut Context<Self>,
    ) {
        self.library_busy = false;
        match result {
            Ok(document) => {
                let title = document.title.clone();
                self.library_status = format!("Downloaded “{title}”.");
                self.refresh_library();
            }
            Err(error) => {
                self.library_status = format!("Download failed: {error}");
                self.status = format!("Download failed: {error}");
            }
        }
        cx.notify();
    }

    // ---- Delete -----------------------------------------------------------

    pub(super) fn confirm_delete_document(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.confirm_delete.take() else {
            return;
        };
        match self.library.delete(&document) {
            Ok(()) => {
                self.library_status = format!("Removed “{}”.", document.title);
                if self
                    .selected_doc
                    .as_ref()
                    .is_some_and(|doc| doc.id == document.id)
                {
                    self.clear_reader();
                }
                self.refresh_library();
                self.refresh_chat_lists();
            }
            Err(error) => {
                self.library_status = format!("Could not delete “{}”: {error:#}", document.title);
            }
        }
        cx.notify();
    }

    pub(super) fn cancel_delete_document(&mut self, cx: &mut Context<Self>) {
        self.confirm_delete = None;
        cx.notify();
    }

    pub(super) fn request_delete_document(&mut self, document: Document, cx: &mut Context<Self>) {
        self.confirm_delete = Some(document);
        cx.notify();
    }

    // ---- Remote libraries -------------------------------------------------

    pub(super) fn remote_source(&self, tab: LibraryTab) -> Option<Arc<dyn RemoteLibrarySource>> {
        match tab {
            LibraryTab::Calibre => {
                let url = self.settings_data.calibre_url.clone().unwrap_or_default();
                if url.trim().is_empty() {
                    return None;
                }
                let username = self.settings_data.calibre_username.clone();
                let password = self.settings.secret("calibre-password").ok().flatten();
                Some(Arc::new(CalibreSource::new(
                    url,
                    username.as_deref(),
                    password.as_deref(),
                )))
            }
            LibraryTab::Zotero => {
                let user_id = self
                    .settings_data
                    .zotero_user_id
                    .clone()
                    .unwrap_or_default();
                let api_key = self
                    .settings
                    .secret("zotero-api-key")
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                if user_id.trim().is_empty() || api_key.trim().is_empty() {
                    return None;
                }
                Some(Arc::new(ZoteroSource::with_base_url(
                    self.settings_data.zotero_base_url.clone(),
                    user_id,
                    api_key,
                )))
            }
            LibraryTab::Local => None,
        }
    }

    pub(super) fn select_library_tab(&mut self, tab: LibraryTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.active_field = None;
        self.remote_items.clear();
        self.remote_stack.clear();
        self.remote_catalog_url = None;
        self.remote_title = tab.title().to_owned();
        self.remote_status.clear();
        self.remote_downloading = None;
        self.remote_busy = false;
        if tab.is_remote() {
            if self.remote_source(tab).is_some() {
                self.start_remote_browse(cx);
            } else {
                self.remote_status = config_hint(tab).to_owned();
            }
        }
        cx.notify();
    }

    pub(super) fn start_remote_browse(&mut self, cx: &mut Context<Self>) {
        if !self.tab.is_remote() {
            return;
        }
        let tab = self.tab;
        let Some(source) = self.remote_source(tab) else {
            self.remote_busy = false;
            self.remote_status = config_hint(tab).to_owned();
            cx.notify();
            return;
        };
        self.remote_busy = true;
        self.remote_status = format!("Loading {}…", tab.title());
        let catalog_url = self.remote_catalog_url.clone();
        let title = self.remote_title.clone();
        let tx = self.task_tx.clone();
        std::thread::spawn(move || {
            let result = source
                .browse(catalog_url.as_deref())
                .map_err(|error| error.to_string());
            let _ = tx.send(TaskMessage::RemoteBrowse {
                tab,
                catalog_url,
                title,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn start_remote_search(&mut self, cx: &mut Context<Self>) {
        if !self.tab.is_remote() {
            return;
        }
        let tab = self.tab;
        let query = self.remote_query.trim().to_owned();
        if query.is_empty() {
            self.start_remote_browse(cx);
            return;
        }
        let Some(source) = self.remote_source(tab) else {
            self.remote_status = config_hint(tab).to_owned();
            cx.notify();
            return;
        };
        self.remote_busy = true;
        self.remote_status = format!("Searching {}…", tab.title());
        let catalog_url = self.remote_catalog_url.clone();
        let title = format!("Search: {query}");
        let tx = self.task_tx.clone();
        std::thread::spawn(move || {
            let result = source.search(&query).map_err(|error| error.to_string());
            let _ = tx.send(TaskMessage::RemoteBrowse {
                tab,
                catalog_url,
                title,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn remote_back(&mut self, cx: &mut Context<Self>) {
        let Some((catalog_url, title)) = self.remote_stack.pop() else {
            return;
        };
        self.remote_catalog_url = catalog_url;
        self.remote_title = title;
        self.start_remote_browse(cx);
    }

    pub(super) fn finish_remote_browse(
        &mut self,
        tab: LibraryTab,
        catalog_url: Option<String>,
        title: String,
        result: Result<Vec<RemoteItem>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.tab != tab {
            return;
        }
        let _ = catalog_url;
        self.remote_busy = false;
        if !title.is_empty() {
            self.remote_title = title;
        }
        match result {
            Ok(items) => {
                self.remote_items = items;
                if self.remote_items.is_empty() {
                    self.remote_status = "Nothing found.".to_owned();
                } else {
                    self.remote_status.clear();
                }
                self.downloaded_keys = self.catalog.downloaded_keys().unwrap_or_default();
            }
            Err(error) => {
                self.remote_items.clear();
                self.remote_status = format!("Could not reach {}: {error}", tab.title());
            }
        }
        cx.notify();
    }

    pub(super) fn open_remote_item(&mut self, item: RemoteItem, cx: &mut Context<Self>) {
        if item.is_catalog() {
            self.remote_stack
                .push((self.remote_catalog_url.clone(), self.remote_title.clone()));
            self.remote_catalog_url = item.catalog_url.clone();
            self.remote_title = item.title.clone();
            self.start_remote_browse(cx);
            return;
        }
        let key = provenance_key(&item.source, &item.remote_id);
        if self.downloaded_keys.contains(&key) {
            if let Some(local_id) = self
                .catalog
                .find_document_id(&item.source, &item.remote_id)
                .ok()
                .flatten()
            {
                if self.library.get(&local_id).ok().flatten().is_some() {
                    self.open_document_from_library(&local_id, cx);
                    return;
                }
            }
        }
        let tab = self.tab;
        let Some(source) = self.remote_source(tab) else {
            self.remote_status = config_hint(tab).to_owned();
            cx.notify();
            return;
        };
        self.remote_downloading = Some(key.clone());
        self.remote_status = format!("Downloading “{}”…", item.title);
        let catalog = Arc::clone(&self.catalog);
        let tx = self.task_tx.clone();
        let item_for_thread = item.clone();
        let key_for_thread = key.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Document, String> {
                let download = source
                    .download(&item_for_thread)
                    .map_err(|error| error.to_string())?;
                let url = item_for_thread.download_url.clone().unwrap_or_default();
                let title = if download.title.trim().is_empty() {
                    item_for_thread.title.clone()
                } else {
                    download.title.clone()
                };
                catalog
                    .import_downloaded(
                        &item_for_thread.source,
                        &item_for_thread.remote_id,
                        &url,
                        &title,
                        &download.bytes,
                        Some(download.format),
                    )
                    .map_err(|error| format!("{error:#}"))
            })();
            let _ = tx.send(TaskMessage::RemoteDownloadDone {
                tab,
                key: key_for_thread,
                result,
            });
        });
        cx.notify();
    }

    pub(super) fn finish_remote_download(
        &mut self,
        tab: LibraryTab,
        key: String,
        result: Result<Document, String>,
        cx: &mut Context<Self>,
    ) {
        if self.remote_downloading.as_deref() == Some(key.as_str()) {
            self.remote_downloading = None;
        }
        if self.tab != tab {
            return;
        }
        match result {
            Ok(document) => {
                self.remote_status = format!("Downloaded “{}”.", document.title);
                self.refresh_library();
                self.open_document_from_library(&document.id, cx);
            }
            Err(error) => {
                self.remote_status = format!("Download failed: {error}");
            }
        }
        cx.notify();
    }

    // ---- Rendering --------------------------------------------------------

    pub(super) fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut screen = div()
            .id("library-screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(self.screen_header(
                "Library",
                "Your documents, plus Calibre and Zotero libraries to fetch more from.",
                "library-chat-toggle",
                cx,
            ))
            .child(self.render_library_tabs(cx));
        if self.tab == LibraryTab::Local {
            screen = screen.child(self.render_local_library(cx));
        } else {
            screen = screen.child(self.render_remote_library(cx));
        }
        screen
    }

    fn render_library_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            (LibraryTab::Local, "local"),
            (LibraryTab::Calibre, "calibre"),
            (LibraryTab::Zotero, "zotero"),
        ];
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px(px(28.0))
            .pb(px(14.0));
        for (tab, key) in tabs {
            let selected = self.tab == tab;
            row = row.child(
                widgets::chip(
                    SharedString::from(format!("library-tab-{key}")),
                    tab.title(),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_library_tab(tab, cx);
                })),
            );
        }
        row
    }

    fn render_local_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .id("library-local-scroll")
            .flex()
            .flex_col()
            .gap_4()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(28.0))
            .pb(px(24.0));

        if let Some(document) = &self.confirm_delete {
            let title = document.title.clone();
            content = content.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p_4()
                    .rounded(px(14.0))
                    .bg(rgb(theme::ERROR_CONTAINER))
                    .text_color(rgb(theme::ON_ERROR_CONTAINER))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("Delete “{title}”?")),
                            )
                            .child(div().text_size(px(12.0)).child(
                                "The app-owned copy is removed. Its conversations stay in Chats.",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(widgets::ghost_button("delete-cancel", "Cancel").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.cancel_delete_document(cx);
                                }),
                            ))
                            .child(
                                widgets::primary_button("delete-confirm", "Delete").on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.confirm_delete_document(cx);
                                    }),
                                ),
                            ),
                    ),
            );
        }

        let mut import_card = widgets::panel_card()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::ON_SURFACE_VARIANT))
                    .child("ADD DOCUMENTS"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        widgets::primary_button("library-import-files", "Import files…").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pick_import_files(cx);
                            }),
                        ),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                        cx,
                        Field::LibraryPath,
                        &self.library_path,
                        "…or paste a PDF/EPUB path",
                        36.0,
                    )))
                    .child(
                        widgets::ghost_button("library-import-path", "Import path").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.import_path_from_field(cx);
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                        cx,
                        Field::LibraryUrl,
                        &self.library_url,
                        "Paste a document URL (PDF or EPUB)…",
                        36.0,
                    )))
                    .child(
                        widgets::primary_button("library-download-url", "Download").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.import_url_from_field(cx);
                            }),
                        ),
                    ),
            );
        if !self.library_status.is_empty() {
            let error = util::looks_like_error(&self.library_status)
                || self
                    .library_status
                    .starts_with("An import is already running.");
            import_card = import_card.child(widgets::notice(&self.library_status, error));
        }
        content = content.child(import_card);

        let documents_header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(theme::ON_SURFACE_VARIANT))
                            .child("DOCUMENTS"),
                    )
                    .child(widgets::meta(format!(
                        "{} in the library",
                        self.documents.len()
                    ))),
            )
            .child(
                widgets::ghost_button("library-refresh", "Refresh").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.refresh_library();
                        this.library_status.clear();
                        cx.notify();
                    },
                )),
            );
        content = content.child(documents_header);

        if self.documents.is_empty() {
            content = content.child(
                widgets::panel_card()
                    .py(px(36.0))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No documents yet"),
                    )
                    .child(widgets::meta(
                        "Import files, paste a path or URL, or drop PDF/EPUB files on the window.",
                    )),
            );
        } else {
            content = content.child(self.render_document_grid(cx));
        }
        content
    }

    fn render_document_grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut grid = div().flex().flex_row().flex_wrap().gap_4().items_start();
        for document in &self.documents {
            let id = document.id.clone();
            let missing = self.missing_docs.contains(&id);
            let cover = self.cover_paths.get(&id).cloned();
            let title = document.title.clone();
            let initial = title
                .trim()
                .chars()
                .next()
                .map(|character| character.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_owned());
            let tint = theme::cover_tint(&id);
            let open_id = id.clone();
            let open_button_id = id.clone();
            let delete_document = document.clone();
            let cover_id = id.clone();
            let cover_area = div()
                .w_full()
                .h(px(148.0))
                .bg(rgb(tint))
                .flex()
                .items_center()
                .justify_center();
            let cover_area = if let Some(path) = cover {
                cover_area.child(img(path).w_full().h_full().object_fit(ObjectFit::Cover))
            } else {
                cover_area.child(
                    div()
                        .text_size(px(44.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::ON_PRIMARY_CONTAINER))
                        .child(initial),
                )
            };
            let mut meta_row =
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(widgets::badge(
                        document.format.label(),
                        theme::PRIMARY_CONTAINER,
                        theme::ON_PRIMARY_CONTAINER,
                    ));
            if missing {
                meta_row = meta_row.child(widgets::badge(
                    "Missing file",
                    theme::ERROR_CONTAINER,
                    theme::ON_ERROR_CONTAINER,
                ));
            } else {
                meta_row = meta_row.child(widgets::meta(util::date_label(document.updated_at)));
            }
            let card = div()
                .id(SharedString::from(format!("doc-card-{id}")))
                .flex()
                .flex_col()
                .w(px(280.0))
                .rounded(px(16.0))
                .bg(rgb(theme::WHITE))
                .border_1()
                .border_color(rgb(theme::OUTLINE_VARIANT))
                .overflow_hidden()
                .child(
                    div()
                        .id(SharedString::from(format!("doc-cover-{cover_id}")))
                        .cursor_pointer()
                        .child(cover_area)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_document_from_library(&open_id, cx);
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_4()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_clamp(2)
                                .child(title),
                        )
                        .child(meta_row)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .pt_1()
                                .child(
                                    widgets::primary_button(
                                        SharedString::from(format!("doc-open-{id}")),
                                        "Open",
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.open_document_from_library(&open_button_id, cx);
                                        },
                                    )),
                                )
                                .child(
                                    widgets::ghost_button(
                                        SharedString::from(format!("doc-delete-{id}")),
                                        "Delete",
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.request_delete_document(
                                                delete_document.clone(),
                                                cx,
                                            );
                                        },
                                    )),
                                ),
                        ),
                );
            grid = grid.child(card);
        }
        grid
    }

    fn render_remote_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .id("library-remote-scroll")
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(28.0))
            .pb(px(24.0));
        if self.remote_source(self.tab).is_none() {
            return content.child(
                widgets::panel_card()
                    .py(px(28.0))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Connect {}", self.tab.title())),
                    )
                    .child(widgets::meta(config_hint(self.tab)))
                    .child(
                        widgets::primary_button("remote-open-settings", "Open Settings").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.go_to(Screen::Settings, cx);
                            }),
                        ),
                    ),
            );
        }

        let mut toolbar = div().flex().flex_row().items_center().gap_2();
        if !self.remote_stack.is_empty() {
            toolbar = toolbar.child(widgets::ghost_button("remote-back", "‹ Back").on_click(
                cx.listener(|this, _, _, cx| {
                    this.remote_back(cx);
                }),
            ));
        }
        toolbar = toolbar
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if self.remote_title.is_empty() {
                        self.tab.title().to_owned()
                    } else {
                        self.remote_title.clone()
                    }),
            )
            .child(div().flex_1())
            .child(
                widgets::ghost_button("remote-browse", "Browse").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.start_remote_browse(cx);
                    },
                )),
            );
        content = content.child(toolbar);

        content =
            content.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.0)).child(self.field_view(
                        cx,
                        Field::RemoteSearch,
                        &self.remote_query,
                        "Search titles and authors…",
                        36.0,
                    )))
                    .child(widgets::primary_button("remote-search", "Search").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.start_remote_search(cx);
                        }),
                    )),
            );

        if self.remote_busy || !self.remote_status.is_empty() {
            let message = if self.remote_status.is_empty() {
                "Loading…".to_owned()
            } else {
                self.remote_status.clone()
            };
            let error = util::looks_like_error(&message)
                || message.starts_with("Could not")
                || message.starts_with("Search failed")
                || message.starts_with("Download failed");
            content = content.child(widgets::notice(&message, error));
        }

        if self.remote_items.is_empty() {
            if !self.remote_busy {
                content = content.child(widgets::meta(
                    "Nothing loaded yet — press Browse or search.",
                ));
            }
        } else {
            let mut rows = div().flex().flex_col().gap_2();
            for (index, item) in self.remote_items.iter().enumerate() {
                rows = rows.child(self.render_remote_row(index, item, cx));
            }
            content = content.child(rows);
        }
        content
    }

    fn render_remote_row(
        &self,
        index: usize,
        item: &RemoteItem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let key = provenance_key(&item.source, &item.remote_id);
        let downloaded = self.downloaded_keys.contains(&key);
        let downloading = self.remote_downloading.as_deref() == Some(key.as_str());
        let item_clone = item.clone();
        let initial = item.initial();
        let tint = theme::cover_tint(&item.remote_id);
        div()
            .id(SharedString::from(format!(
                "remote-row-{index}-{}-{}",
                item.source, item.remote_id
            )))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .rounded(px(14.0))
            .bg(rgb(theme::WHITE))
            .border_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme::SURFACE_LOW)))
            .child(
                div()
                    .w(px(44.0))
                    .h(px(56.0))
                    .rounded_md()
                    .bg(rgb(tint))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::ON_PRIMARY_CONTAINER))
                    .child(initial),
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
                            .text_size(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(item.title.clone()),
                    )
                    .child(widgets::meta(item.meta())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .when(downloaded, |this| {
                        this.child(widgets::badge(
                            "Downloaded",
                            theme::PRIMARY_CONTAINER,
                            theme::ON_PRIMARY_CONTAINER,
                        ))
                    })
                    .when(downloading, |this| {
                        this.child(widgets::badge(
                            "Downloading…",
                            theme::SECONDARY_CONTAINER,
                            theme::ON_SECONDARY_CONTAINER,
                        ))
                    })
                    .child(widgets::badge(
                        item.format_label(),
                        theme::SURFACE_HIGH,
                        theme::ON_SURFACE_VARIANT,
                    )),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_remote_item(item_clone.clone(), cx);
            }))
    }
}
