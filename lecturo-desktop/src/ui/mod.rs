//! GPUI desktop shell: navigation rail, screens, docked chat panel and the
//! background task pump that keeps network/LLM calls off the UI thread.
//!
//! The backend use cases live in [`crate::application`]; this module owns
//! presentation state and wiring only. Screens live in child modules and add
//! their `render_*`/event methods to [`DesktopApp`].

mod chat;
mod chats;
mod library;
mod markdown;
mod reader;
mod settings;
mod skills;
mod theme;
mod util;
mod widgets;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    div, px, rgb, size, App, Bounds, Context, Div, ExternalPaths, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render,
    ScrollHandle, SharedString, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;

use crate::application::{
    CatalogService, ChatService, CompactOutcome, LibraryService, PromptsService, SendOutcome,
    SettingsService, SkillService,
};
use crate::chat_client::HttpChatClient;
use crate::models::{
    AppSettings, Conversation, Document, DocumentFormat, Message, Prompt, RemoteSkill, Skill,
    SkillRun,
};
use crate::paths::AppPaths;
use crate::ports::{
    Chats, Documents, PromptRepository, ProvenanceRepository, SecretStore, SettingsStore,
    SkillCatalog, SkillRepository,
};
use crate::reader::{EpubBook, NormalizedRect, PdfEngine, RenderedPage};
use crate::remote::{CalibreSource, RemoteItem, RemoteLibrarySource, ZoteroSource};
use crate::secrets::create_secret_store;
use crate::storage::SqliteStore;

/// The shell's top-level destinations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Library,
    Reader,
    Chats,
    Settings,
    Skills,
}

/// The focused editable text field. GPUI 0.3 has no built-in text input, so
/// the shell owns one active field and routes key events to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    ChatComposer,
    LibraryUrl,
    LibraryPath,
    RemoteSearch,
    PanelRename,
    ChatsRename,
    SettingsBaseUrl,
    SettingsModel,
    SettingsApiKey,
    SettingsThreshold,
    SettingsCalibreUrl,
    SettingsCalibreUsername,
    SettingsCalibrePassword,
    SettingsZoteroUserId,
    SettingsZoteroApiKey,
    SettingsZoteroBaseUrl,
    SettingsMarketplaceUrl,
    SettingsDeviceId,
    PromptTitle,
    PromptBody,
}

impl Field {
    fn allows_newline(self) -> bool {
        matches!(self, Field::ChatComposer | Field::PromptBody)
    }

    fn is_password(self) -> bool {
        matches!(
            self,
            Field::SettingsApiKey | Field::SettingsCalibrePassword | Field::SettingsZoteroApiKey
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibraryTab {
    Local,
    Calibre,
    Zotero,
}

impl LibraryTab {
    fn is_remote(self) -> bool {
        matches!(self, LibraryTab::Calibre | LibraryTab::Zotero)
    }

    fn title(self) -> &'static str {
        match self {
            LibraryTab::Local => "Local",
            LibraryTab::Calibre => "Calibre",
            LibraryTab::Zotero => "Zotero",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatsTab {
    Drafts,
    Conversations,
}

/// What the reader's chat button did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReaderMode {
    Select,
    Crop,
}

/// One rendered page or chapter in the reader.
#[derive(Clone)]
pub enum ReaderContent {
    Pdf {
        page: RenderedPage,
        png_path: PathBuf,
    },
    Epub {
        book: EpubBook,
        chapter: usize,
    },
}

/// A send failure the reader can retry in place.
#[derive(Clone, Debug)]
pub struct FailedSend {
    pub conversation_id: String,
    pub provider: String,
    pub error: String,
}

/// State of the docked chat panel: the open draft/conversation, its messages,
/// composer and in-flight request.
pub struct ChatPanelState {
    pub conversation: Option<Conversation>,
    pub messages: Vec<Message>,
    pub input: String,
    /// The provider chosen for this conversation (switching persists it).
    pub provider: String,
    pub status: String,
    pub busy: bool,
    /// Partial assistant reply while streaming.
    pub streaming: String,
    /// Optimistic user bubble shown while the request is in flight.
    pub pending_user: Option<String>,
    pub rename_text: String,
    pub renaming: bool,
    pub failed_send: Option<FailedSend>,
}

impl ChatPanelState {
    fn empty(provider: String) -> Self {
        Self {
            conversation: None,
            messages: Vec::new(),
            input: String::new(),
            provider,
            status: String::new(),
            busy: false,
            streaming: String::new(),
            pending_user: None,
            rename_text: String::new(),
            renaming: false,
            failed_send: None,
        }
    }
}

/// State of the Settings screen's editable copy of the stored settings.
pub struct SettingsState {
    pub selected_provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub threshold_text: String,
    pub calibre_url: String,
    pub calibre_username: String,
    pub calibre_password: String,
    pub zotero_user_id: String,
    pub zotero_api_key: String,
    pub zotero_base_url: String,
    pub marketplace_url: String,
    pub device_id: String,
    pub prompt_title: String,
    pub prompt_body: String,
    pub editing_prompt: Option<String>,
    pub available_models: Vec<String>,
    pub models_provider: Option<String>,
    pub models_busy: bool,
    pub status: String,
}

/// Results of background work, delivered to the UI thread by the pump.
pub enum TaskMessage {
    ChatDelta {
        conversation_id: String,
        delta: String,
    },
    ChatDone {
        conversation_id: String,
        provider: String,
        result: Result<SendOutcome, String>,
    },
    CompactDone {
        conversation_id: String,
        provider: String,
        result: Result<CompactOutcome, String>,
    },
    ImportPathsDone {
        result: Result<Vec<Document>, String>,
    },
    UrlImportDone {
        url: String,
        result: Result<Document, String>,
    },
    RemoteBrowse {
        tab: LibraryTab,
        catalog_url: Option<String>,
        title: String,
        result: Result<Vec<RemoteItem>, String>,
    },
    RemoteDownloadDone {
        tab: LibraryTab,
        key: String,
        result: Result<Document, String>,
    },
    ModelsDone {
        provider: String,
        result: Result<Vec<String>, String>,
    },
    SkillsCatalogDone {
        result: Result<Vec<RemoteSkill>, String>,
    },
    SkillRunDone {
        document_id: String,
        skill_id: String,
        skill_name: String,
        result: Result<String, String>,
    },
}

pub struct Services {
    pub store: Arc<SqliteStore>,
    pub library: Arc<LibraryService>,
    pub chat: Arc<ChatService>,
    pub settings: Arc<SettingsService>,
    pub prompts: Arc<PromptsService>,
    pub skills: Arc<SkillService>,
    pub catalog: Arc<CatalogService>,
    pub secrets: Arc<dyn SecretStore>,
    pub paths: AppPaths,
    pub startup_urls: Vec<String>,
}

/// Wires the application services together and imports startup documents.
pub fn init_services() -> Result<Services> {
    let paths = AppPaths::from_env();
    paths.ensure()?;
    let store = Arc::new(SqliteStore::open(&paths.db_path())?);
    let secrets: Arc<dyn SecretStore> = Arc::from(create_secret_store());

    let settings_store: Arc<dyn SettingsStore> = store.clone();
    let settings =
        Arc::new(SettingsService::new(settings_store).with_secrets(Arc::clone(&secrets)));

    // Environment configuration is applied only when present, so a provider
    // (or base URL/model) picked in Settings survives a restart.
    if let Ok(provider) = std::env::var("LECTURO_PROVIDER") {
        let provider = provider.trim();
        if !provider.is_empty() {
            settings.set_active_provider(provider)?;
        }
    }
    let active_provider = settings.load()?.active_provider;
    let mut config = settings.provider_config(&active_provider)?;
    let mut changed = false;
    if let Ok(base_url) = std::env::var("LECTURO_BASE_URL") {
        if !base_url.trim().is_empty() {
            config.base_url = base_url;
            changed = true;
        }
    }
    if let Ok(model) = std::env::var("LECTURO_MODEL") {
        if !model.trim().is_empty() {
            config.model = model;
            changed = true;
        }
    }
    if changed {
        settings.save_provider_config(&config, None)?;
    }
    if let Ok(api_key) = std::env::var("LECTURO_API_KEY") {
        if !api_key.trim().is_empty() {
            settings.set_api_key(&active_provider, api_key.trim())?;
        }
    }

    let documents: Arc<dyn Documents> = store.clone();
    let library = Arc::new(LibraryService::new(documents, paths.clone()));
    let prompt_repo: Arc<dyn PromptRepository> = store.clone();
    let prompts = Arc::new(PromptsService::new(prompt_repo.clone()));
    let chats: Arc<dyn Chats> = store.clone();
    let settings_port: Arc<dyn SettingsStore> = store.clone();
    let chat = Arc::new(
        ChatService::new(
            chats,
            settings_port,
            Arc::clone(&secrets),
            Arc::new(HttpChatClient::new()?),
        )
        .with_prompts(prompt_repo)
        .with_provider_routing(),
    );
    let skill_repo: Arc<dyn SkillRepository> = store.clone();
    let catalog: Arc<dyn SkillCatalog> = Arc::new(crate::application::HttpSkillCatalog::new());
    let skills = Arc::new(SkillService::with_catalog(
        skill_repo,
        Arc::clone(&chat),
        catalog,
    ));
    let provenance: Arc<dyn ProvenanceRepository> = store.clone();
    let catalog_service = Arc::new(CatalogService::new(provenance, Arc::clone(&library)));

    let mut startup_urls = Vec::new();
    for arg in std::env::args().skip(1).filter(|arg| !arg.starts_with('-')) {
        if arg.starts_with("http://") || arg.starts_with("https://") {
            startup_urls.push(arg);
            continue;
        }
        if let Err(error) = library.import_file(std::path::Path::new(&arg)) {
            eprintln!("Could not import {arg}: {error:#}");
        }
    }
    if let Ok(raw) = std::env::var("LECTURO_IMPORT") {
        for path in std::env::split_paths(&raw) {
            if let Err(error) = library.import_file(&path) {
                eprintln!("Could not import {}: {error:#}", path.display());
            }
        }
    }
    if library.list()?.is_empty() && cfg!(debug_assertions) {
        let sample =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdf");
        if sample.is_file() {
            let _ = library.import_file(&sample);
        }
    }

    Ok(Services {
        store,
        library,
        chat,
        settings,
        prompts,
        skills,
        catalog: catalog_service,
        secrets,
        paths,
        startup_urls,
    })
}

pub struct DesktopApp {
    pub(super) library: Arc<LibraryService>,
    pub(super) chat: Arc<ChatService>,
    pub(super) settings: Arc<SettingsService>,
    pub(super) prompts_service: Arc<PromptsService>,
    pub(super) skills_service: Arc<SkillService>,
    pub(super) catalog: Arc<CatalogService>,
    pub(super) secrets: Arc<dyn SecretStore>,
    pub(super) paths: AppPaths,
    pub(super) settings_data: AppSettings,
    pub(super) saved_prompts: Vec<Prompt>,

    // Shell.
    pub(super) screen: Screen,
    pub(super) panel_open: bool,
    pub(super) focus_handle: FocusHandle,
    pub(super) active_field: Option<Field>,
    pub(super) status: String,
    pub(super) task_tx: Sender<TaskMessage>,
    pub(super) task_rx: Receiver<TaskMessage>,

    // Library.
    pub(super) tab: LibraryTab,
    pub(super) documents: Vec<Document>,
    pub(super) cover_paths: HashMap<String, PathBuf>,
    pub(super) missing_docs: HashSet<String>,
    pub(super) doc_titles: HashMap<String, String>,
    pub(super) library_url: String,
    pub(super) library_path: String,
    pub(super) confirm_delete: Option<Document>,
    pub(super) library_status: String,
    pub(super) library_busy: bool,
    pub(super) covers_dir: PathBuf,
    pub(super) remote_items: Vec<RemoteItem>,
    pub(super) remote_stack: Vec<(Option<String>, String)>,
    pub(super) remote_catalog_url: Option<String>,
    pub(super) remote_title: String,
    pub(super) remote_query: String,
    pub(super) remote_status: String,
    pub(super) remote_busy: bool,
    pub(super) remote_downloading: Option<String>,
    pub(super) downloaded_keys: HashSet<String>,

    // Reader.
    pub(super) selected_doc: Option<Document>,
    pub(super) pdf_engine: Option<PdfEngine>,
    pub(super) reader: Option<ReaderContent>,
    pub(super) mode: ReaderMode,
    pub(super) image_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub(super) drag_start: Option<(f32, f32)>,
    pub(super) drag_rect: Option<NormalizedRect>,
    pub(super) selected_text: Option<String>,
    pub(super) chapters_open: bool,
    pub(super) reader_status: String,

    // Chat panel.
    pub(super) panel: ChatPanelState,
    pub(super) panel_scroll: ScrollHandle,

    // Chats screen.
    pub(super) chats_tab: ChatsTab,
    pub(super) drafts: Vec<Conversation>,
    pub(super) conversations: Vec<Conversation>,
    pub(super) chats_status: String,
    pub(super) chats_rename_id: Option<String>,
    pub(super) chats_rename_text: String,

    // Settings.
    pub(super) settings_state: SettingsState,

    // Skills.
    pub(super) skills_catalog: Vec<RemoteSkill>,
    pub(super) installed_skills: Vec<Skill>,
    pub(super) skill_runs: Vec<SkillRun>,
    pub(super) skills_status: String,
    pub(super) skills_busy: bool,
    pub(super) skills_browsing: bool,
    pub(super) skills_running: Option<String>,
    pub(super) skills_catalog_loaded: bool,
}

impl Focusable for DesktopApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DesktopApp {
    pub fn new(cx: &mut Context<Self>, services: Services) -> Self {
        let Services {
            store: _,
            library,
            chat,
            settings,
            prompts: prompts_service,
            skills: skills_service,
            catalog,
            secrets,
            paths,
            startup_urls,
        } = services;
        let settings_data = settings.load().unwrap_or_else(|_| AppSettings::empty());
        let provider = settings_data.active_provider.clone();
        let settings_state = SettingsState::from_settings(&settings_data);
        let (task_tx, task_rx) = mpsc::channel();
        let covers_dir = paths.covers_dir();
        let mut app = Self {
            library,
            chat,
            settings,
            prompts_service,
            skills_service,
            catalog,
            secrets,
            paths,
            settings_data,
            saved_prompts: Vec::new(),
            screen: Screen::Library,
            panel_open: false,
            focus_handle: cx.focus_handle(),
            active_field: None,
            status: String::new(),
            task_tx,
            task_rx,
            tab: LibraryTab::Local,
            documents: Vec::new(),
            cover_paths: HashMap::new(),
            missing_docs: HashSet::new(),
            doc_titles: HashMap::new(),
            library_url: String::new(),
            library_path: String::new(),
            confirm_delete: None,
            library_status: String::new(),
            library_busy: false,
            covers_dir,
            remote_items: Vec::new(),
            remote_stack: Vec::new(),
            remote_catalog_url: None,
            remote_title: String::new(),
            remote_query: String::new(),
            remote_status: String::new(),
            remote_busy: false,
            remote_downloading: None,
            downloaded_keys: HashSet::new(),
            selected_doc: None,
            pdf_engine: None,
            reader: None,
            mode: ReaderMode::Select,
            image_bounds: Rc::new(RefCell::new(None)),
            drag_start: None,
            drag_rect: None,
            selected_text: None,
            chapters_open: false,
            reader_status: String::new(),
            panel: ChatPanelState::empty(provider),
            panel_scroll: ScrollHandle::new(),
            chats_tab: ChatsTab::Drafts,
            drafts: Vec::new(),
            conversations: Vec::new(),
            chats_status: String::new(),
            chats_rename_id: None,
            chats_rename_text: String::new(),
            settings_state,
            skills_catalog: Vec::new(),
            installed_skills: Vec::new(),
            skill_runs: Vec::new(),
            skills_status: String::new(),
            skills_busy: false,
            skills_browsing: false,
            skills_running: None,
            skills_catalog_loaded: false,
        };
        app.refresh_library();
        app.refresh_prompts();
        app.refresh_chat_lists();
        app.refresh_skills_installed();
        app.refresh_skill_runs();

        // Background results are polled by a foreground task so network and
        // provider work never blocks rendering.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
            let alive = this.update(cx, |this, cx| this.poll_tasks(cx));
            if alive.is_err() {
                break;
            }
        })
        .detach();

        for url in startup_urls {
            app.spawn_url_import(url, cx);
        }
        app.apply_start_hint(cx);
        app
    }

    /// Development aid (matching the C# `LECTURO_START`): jump straight to a
    /// screen/state on launch for screenshots and smoke tests.
    fn apply_start_hint(&mut self, cx: &mut Context<Self>) {
        let Ok(hint) = std::env::var("LECTURO_START") else {
            return;
        };
        match hint.trim() {
            "settings" => self.go_to(Screen::Settings, cx),
            "drafts" => {
                self.chats_tab = ChatsTab::Drafts;
                self.go_to(Screen::Chats, cx);
            }
            "chats" => {
                self.chats_tab = ChatsTab::Conversations;
                self.go_to(Screen::Chats, cx);
            }
            "skills" => self.go_to(Screen::Skills, cx),
            "calibre" => {
                self.go_to(Screen::Library, cx);
                self.select_library_tab(LibraryTab::Calibre, cx);
            }
            "zotero" => {
                self.go_to(Screen::Library, cx);
                self.select_library_tab(LibraryTab::Zotero, cx);
            }
            "panel" => self.panel_open = true,
            "reader" => {
                if let Some(first) = self.documents.first().cloned() {
                    self.open_document_from_library(&first.id, cx);
                }
            }
            "reader-chat" => {
                if let Some(first) = self.documents.first().cloned() {
                    self.open_document_from_library(&first.id, cx);
                    self.open_reader_chat(cx);
                }
            }
            "draft-chat" => {
                if let Some(first) = self.drafts.first().cloned() {
                    self.open_conversation_from_list(&first.id, cx);
                }
            }
            "conversation" => {
                if let Some(first) = self.conversations.first().cloned() {
                    self.open_conversation_from_list(&first.id, cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn current_provider(&self) -> String {
        self.settings_data.active_provider.clone()
    }

    pub(super) fn provider_model(&self, provider: &str) -> String {
        self.settings_data
            .provider(provider)
            .map(|config| config.effective_model())
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| {
                lecturo_domain::find_provider(provider)
                    .map(|info| info.default_model.to_owned())
                    .unwrap_or_default()
            })
    }

    pub(super) fn active_model_label(&self) -> String {
        let provider = self.current_provider();
        format!(
            "{} · {}",
            util::provider_label(&provider),
            self.provider_model(&provider)
        )
    }

    fn poll_tasks(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Ok(message) = self.task_rx.try_recv() {
            if self.handle_task(message, cx) {
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    fn handle_task(&mut self, message: TaskMessage, cx: &mut Context<Self>) -> bool {
        match message {
            TaskMessage::ChatDelta {
                conversation_id,
                delta,
            } => {
                let current = self
                    .panel
                    .conversation
                    .as_ref()
                    .is_some_and(|conversation| conversation.id == conversation_id);
                if current {
                    self.panel.streaming.push_str(&delta);
                    self.panel_scroll.scroll_to_bottom();
                    true
                } else {
                    false
                }
            }
            TaskMessage::ChatDone {
                conversation_id,
                provider,
                result,
            } => {
                self.finish_panel_send(&conversation_id, &provider, result, cx);
                true
            }
            TaskMessage::CompactDone {
                conversation_id,
                provider,
                result,
            } => {
                self.finish_compact(&conversation_id, &provider, result, cx);
                true
            }
            TaskMessage::ImportPathsDone { result } => {
                self.finish_import_paths(result, cx);
                true
            }
            TaskMessage::UrlImportDone { url, result } => {
                self.finish_url_import(&url, result, cx);
                true
            }
            TaskMessage::RemoteBrowse {
                tab,
                catalog_url,
                title,
                result,
            } => {
                self.finish_remote_browse(tab, catalog_url, title, result, cx);
                true
            }
            TaskMessage::RemoteDownloadDone { tab, key, result } => {
                self.finish_remote_download(tab, key, result, cx);
                true
            }
            TaskMessage::ModelsDone { provider, result } => {
                self.finish_models(provider, result, cx);
                true
            }
            TaskMessage::SkillsCatalogDone { result } => {
                self.finish_skill_catalog(result, cx);
                true
            }
            TaskMessage::SkillRunDone {
                document_id,
                skill_id,
                skill_name,
                result,
            } => {
                self.finish_skill_run(&document_id, &skill_id, &skill_name, result, cx);
                true
            }
        }
    }

    // ---- Navigation -------------------------------------------------------

    pub(super) fn go_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == Screen::Reader && self.selected_doc.is_none() {
            self.status = "Open a document from the Library first.".to_owned();
            self.screen = Screen::Library;
            self.refresh_library();
            self.active_field = None;
            cx.notify();
            return;
        }
        self.screen = screen;
        self.active_field = None;
        match screen {
            Screen::Library => self.refresh_library(),
            Screen::Chats => self.refresh_chat_lists(),
            Screen::Settings => self.load_settings_state(),
            Screen::Skills => self.refresh_skills_screen(),
            Screen::Reader => {}
        }
        cx.notify();
    }

    /// The C# `TryGoBack` back stack: overlays, then the panel, then the
    /// reader, then a top-level screen.
    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.active_field.is_some() {
            match self.active_field {
                Some(Field::PanelRename) => {
                    self.panel.renaming = false;
                    self.panel.rename_text = self
                        .panel
                        .conversation
                        .as_ref()
                        .map(|conversation| conversation.title.clone())
                        .unwrap_or_default();
                }
                Some(Field::ChatsRename) => {
                    self.chats_rename_id = None;
                    self.chats_rename_text.clear();
                }
                _ => {}
            }
            self.active_field = None;
            cx.notify();
            return;
        }
        if self.screen == Screen::Reader {
            if self.selected_text.is_some() || self.drag_start.is_some() {
                self.selected_text = None;
                self.drag_start = None;
                self.drag_rect = None;
                cx.notify();
                return;
            }
            if self.mode == ReaderMode::Crop {
                self.mode = ReaderMode::Select;
                cx.notify();
                return;
            }
            if self.chapters_open {
                self.chapters_open = false;
                cx.notify();
                return;
            }
            if self.panel_open {
                self.panel_open = false;
                cx.notify();
                return;
            }
            self.screen = Screen::Library;
            self.refresh_library();
            cx.notify();
            return;
        }
        if self.screen != Screen::Library {
            self.screen = Screen::Library;
            self.refresh_library();
            cx.notify();
        }
    }

    // ---- Text-field editing ------------------------------------------------

    pub(super) fn active_field_mut(&mut self) -> Option<&mut String> {
        let field = self.active_field?;
        Some(match field {
            Field::ChatComposer => &mut self.panel.input,
            Field::LibraryUrl => &mut self.library_url,
            Field::LibraryPath => &mut self.library_path,
            Field::RemoteSearch => &mut self.remote_query,
            Field::PanelRename => &mut self.panel.rename_text,
            Field::ChatsRename => &mut self.chats_rename_text,
            Field::SettingsBaseUrl => &mut self.settings_state.base_url,
            Field::SettingsModel => &mut self.settings_state.model,
            Field::SettingsApiKey => &mut self.settings_state.api_key,
            Field::SettingsThreshold => &mut self.settings_state.threshold_text,
            Field::SettingsCalibreUrl => &mut self.settings_state.calibre_url,
            Field::SettingsCalibreUsername => &mut self.settings_state.calibre_username,
            Field::SettingsCalibrePassword => &mut self.settings_state.calibre_password,
            Field::SettingsZoteroUserId => &mut self.settings_state.zotero_user_id,
            Field::SettingsZoteroApiKey => &mut self.settings_state.zotero_api_key,
            Field::SettingsZoteroBaseUrl => &mut self.settings_state.zotero_base_url,
            Field::SettingsMarketplaceUrl => &mut self.settings_state.marketplace_url,
            Field::SettingsDeviceId => &mut self.settings_state.device_id,
            Field::PromptTitle => &mut self.settings_state.prompt_title,
            Field::PromptBody => &mut self.settings_state.prompt_body,
        })
    }

    pub(super) fn insert_into_active(&mut self, text: &str) {
        let Some(field) = self.active_field else {
            return;
        };
        let allowed_newline = field.allows_newline();
        let cleaned: String = text
            .chars()
            .filter(|character| {
                *character != '\r'
                    && (*character != '\n' || allowed_newline)
                    && !character.is_control()
            })
            .collect();
        if let Some(value) = self.active_field_mut() {
            value.push_str(&cleaned);
        }
    }

    pub(super) fn backspace_active(&mut self) {
        if let Some(value) = self.active_field_mut() {
            value.pop();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let command_modifier = modifiers.control || modifiers.platform;

        if key == "escape" {
            self.go_back(cx);
            return;
        }
        if command_modifier && (key == "v" || key == "paste") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                // Pasting into a password field strips line breaks like a
                // single-line input; the composer keeps them with Shift+Enter.
                self.insert_into_active(&text);
                cx.notify();
            }
            return;
        }
        if self.active_field.is_none() {
            return;
        }
        match key {
            "enter" => {
                if modifiers.shift && self.active_field.is_some_and(Field::allows_newline) {
                    self.insert_into_active("\n");
                } else {
                    self.handle_enter(cx);
                }
                cx.notify();
            }
            "backspace" => {
                self.backspace_active();
                cx.notify();
            }
            "space" => {
                if !command_modifier {
                    self.insert_into_active(" ");
                    cx.notify();
                }
            }
            _ => {
                if command_modifier {
                    return;
                }
                if let Some(character) = &event.keystroke.key_char {
                    if character != "\r" && character != "\n" {
                        self.insert_into_active(character);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn handle_enter(&mut self, cx: &mut Context<Self>) {
        match self.active_field {
            Some(Field::ChatComposer) => self.send_from_composer(cx),
            Some(Field::LibraryUrl) => self.import_url_from_field(cx),
            Some(Field::LibraryPath) => self.import_path_from_field(cx),
            Some(Field::RemoteSearch) => self.start_remote_search(cx),
            Some(Field::PanelRename) => self.commit_panel_rename(cx),
            Some(Field::ChatsRename) => self.commit_chats_rename(cx),
            Some(Field::SettingsBaseUrl)
            | Some(Field::SettingsModel)
            | Some(Field::SettingsApiKey)
            | Some(Field::SettingsThreshold) => self.save_provider_settings(cx),
            Some(Field::SettingsCalibreUrl)
            | Some(Field::SettingsCalibreUsername)
            | Some(Field::SettingsCalibrePassword)
            | Some(Field::SettingsZoteroUserId)
            | Some(Field::SettingsZoteroApiKey)
            | Some(Field::SettingsZoteroBaseUrl) => self.save_server_settings(cx),
            Some(Field::SettingsMarketplaceUrl) => self.save_marketplace_setting(cx),
            Some(Field::SettingsDeviceId) => self.save_device_id(cx),
            Some(Field::PromptBody) => self.insert_into_active("\n"),
            _ => {}
        }
    }

    fn on_drop_paths(
        &mut self,
        paths: &ExternalPaths,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<PathBuf> = paths.paths().to_vec();
        if paths.is_empty() {
            return;
        }
        self.go_to(Screen::Library, cx);
        self.spawn_import_paths(paths, cx);
    }

    // ---- Shared field / shell rendering -----------------------------------

    pub(super) fn field_view(
        &self,
        cx: &mut Context<Self>,
        field: Field,
        value: &str,
        placeholder: &str,
        min_height: f32,
    ) -> gpui::Stateful<Div> {
        let active = self.active_field == Some(field);
        let masked = field.is_password();
        let shown = if masked && !value.is_empty() {
            "•".repeat(value.chars().count())
        } else {
            value.to_owned()
        };
        let shown = if active { format!("{shown}▏") } else { shown };
        let is_placeholder = value.is_empty() && !active;
        let text = if is_placeholder {
            placeholder.to_owned()
        } else {
            shown
        };
        let text_color = if is_placeholder {
            rgb(theme::MUTED)
        } else {
            rgb(theme::INK)
        };
        div()
            .id(SharedString::from(format!("field-{field:?}")))
            .w_full()
            .min_h(px(min_height))
            .px_3()
            .py(px(7.0))
            .rounded_md()
            .bg(rgb(theme::WHITE))
            .border_1()
            .border_color(if active {
                rgb(theme::PRIMARY)
            } else {
                rgb(theme::OUTLINE_VARIANT)
            })
            .text_size(px(13.0))
            .text_color(text_color)
            .cursor_text()
            .child(text)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_field = Some(field);
                this.focus_handle.focus(window, cx);
                cx.notify();
            }))
    }

    /// The "Chat" button in a screen header; toggles the docked panel.
    pub(super) fn chat_toggle_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let label = if self.panel_open { "Hide chat" } else { "Chat" };
        widgets::ghost_button(id, label).on_click(cx.listener(|this, _, _, cx| {
            this.panel_open = !this.panel_open;
            cx.notify();
        }))
    }

    /// A screen title row: title, subtitle and a "Chat" toggle.
    pub(super) fn screen_header(
        &self,
        title: &str,
        subtitle: &str,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .gap_4()
            .px(px(28.0))
            .pt(px(22.0))
            .pb(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(widgets::screen_title(title))
                    .child(widgets::meta(subtitle)),
            )
            .child(self.chat_toggle_button(id, cx))
    }

    pub(super) fn labeled_field(
        &self,
        cx: &mut Context<Self>,
        label: &str,
        field: Field,
        value: &str,
        placeholder: &str,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(0.0))
            .child(widgets::meta(label))
            .child(self.field_view(cx, field, value, placeholder, 36.0))
    }

    fn nav_item(
        &self,
        cx: &mut Context<Self>,
        screen: Screen,
        label: &str,
        glyph: &str,
    ) -> gpui::Stateful<Div> {
        let selected = self.screen == screen;
        let id = SharedString::from(format!("nav-{label}"));
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py(px(10.0))
            .rounded(px(22.0))
            .cursor_pointer()
            .bg(if selected {
                rgb(theme::SECONDARY_CONTAINER)
            } else {
                rgb(theme::SURFACE_LOW)
            })
            .when(!selected, |this| {
                this.hover(|style| style.bg(rgb(theme::SURFACE_CONTAINER)))
            })
            .child(
                div()
                    .w(px(28.0))
                    .h(px(28.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if selected {
                        rgb(theme::PRIMARY_CONTAINER)
                    } else {
                        rgb(theme::SURFACE_HIGH)
                    })
                    .text_color(if selected {
                        rgb(theme::ON_PRIMARY_CONTAINER)
                    } else {
                        rgb(theme::ON_SURFACE_VARIANT)
                    })
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(glyph.to_owned()),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(if selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if selected {
                        rgb(theme::ON_SECONDARY_CONTAINER)
                    } else {
                        rgb(theme::ON_SURFACE_VARIANT)
                    })
                    .child(label.to_owned()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.go_to(screen, cx);
                this.focus_handle.focus(window, cx);
                cx.notify();
            }))
    }

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_provider = self.current_provider();
        let model = self.provider_model(&active_provider);
        let label = util::provider_label(&active_provider);
        div()
            .id("nav-rail")
            .w(px(248.0))
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(theme::SURFACE_LOW))
            .border_r_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .pt_2()
                    .pb_3()
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ON_SURFACE))
                            .child("Lecturo"),
                    )
                    .child(widgets::meta("Read · Save · Ask")),
            )
            .child(self.nav_item(cx, Screen::Library, "Library", "L"))
            .when(self.selected_doc.is_some(), |this| {
                this.child(self.nav_item(cx, Screen::Reader, "Reader", "R"))
            })
            .child(self.nav_item(cx, Screen::Chats, "Chats", "C"))
            .child(self.nav_item(cx, Screen::Settings, "Settings", "S"))
            .child(self.nav_item(cx, Screen::Skills, "Skills", "K"))
            .child(div().flex_1())
            .child(
                div()
                    .id("nav-provider")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(16.0))
                    .bg(rgb(theme::SURFACE_CONTAINER))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::SURFACE_HIGH)))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(theme::ON_SURFACE_VARIANT))
                            .child("CHAT PROVIDER"),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(theme::ON_SURFACE))
                            .child(label),
                    )
                    .child(widgets::meta(model))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_to(Screen::Settings, cx);
                    })),
            )
    }

    fn render_screen(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div()
            .id("screen")
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .bg(rgb(theme::SURFACE));
        container = match self.screen {
            Screen::Library => container.child(self.render_library(cx)),
            Screen::Reader => container.child(self.render_reader(cx)),
            Screen::Chats => container.child(self.render_chats(cx)),
            Screen::Settings => container.child(self.render_settings(cx)),
            Screen::Skills => container.child(self.render_skills(cx)),
        };
        container
    }

    fn render_status_bar(&self) -> impl IntoElement {
        if self.status.trim().is_empty() {
            return div().hidden();
        }
        div()
            .flex()
            .items_center()
            .px_4()
            .py(px(6.0))
            .bg(rgb(theme::SURFACE_LOW))
            .border_t_1()
            .border_color(rgb(theme::OUTLINE_VARIANT))
            .text_size(px(12.0))
            .text_color(rgb(theme::ON_SURFACE_VARIANT))
            .child(self.status.clone())
    }
}

impl Render for DesktopApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(theme::UI_FONT)
            .bg(rgb(theme::SURFACE))
            .text_color(rgb(theme::ON_SURFACE))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop(cx.listener(Self::on_drop_paths))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(self.render_nav(cx))
                    .child(self.render_screen(cx))
                    .when(self.panel_open, |this| {
                        this.child(self.render_chat_panel(cx))
                    }),
            )
            .child(self.render_status_bar())
    }
}

/// Opens the GPUI window. Configuration comes from the environment, CLI and
/// the app's own SQLite settings (edited in Settings).
pub fn run() -> Result<()> {
    let services = init_services()?;
    application().run(move |cx: &mut App| {
        theme::load_fonts(cx);
        let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
        let services_slot = Rc::new(RefCell::new(Some(services)));
        let services_for_window = Rc::clone(&services_slot);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let services = services_for_window
                    .borrow_mut()
                    .take()
                    .expect("services are available once");
                let app = cx.new(|cx| DesktopApp::new(cx, services));
                app.update(cx, |app, cx| {
                    app.focus_handle.focus(window, cx);
                });
                app
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
