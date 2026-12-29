//! GPUI desktop shell: navigation rail, screens, docked chat panel and the
//! background task pump that keeps network/LLM calls off the UI thread.
//!
//! The backend use cases live in [`crate::application`]; this module owns
//! presentation state and wiring only. Screens live in child modules and add
//! their `render_*`/event methods to [`DesktopApp`].

mod backdrop;
mod chat;
mod chats;
mod editor;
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
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    div, point, px, relative, rgb, rgba, size, App, Bounds, Context, Div, ExternalPaths,
    FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render, Role, ScrollHandle, SharedString, StyleRefinement, StyledText,
    TextRun, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;

use self::editor::TextEditor;
use self::widgets::FocusableControl;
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

/// Opaque UI-preference keys kept in the settings table.
pub(super) const SETTING_WINDOW_GEOMETRY: &str = "window_geometry";
pub(super) const SETTING_COMPOSER_PREFIX: &str = "composer_draft:";
/// Default window size before clamping to the display work area.
pub(super) const DEFAULT_WINDOW_SIZE: (f32, f32) = (1440.0, 900.0);
/// Minimum usable window size.
pub(super) const MIN_WINDOW_SIZE: (f32, f32) = (1024.0, 700.0);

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
    LibrarySearch,
    RemoteSearch,
    ChatsSearch,
    PanelRename,
    ChatsRename,
    SettingsBaseUrl,
    SettingsModel,
    SettingsModelSearch,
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
    ReaderPageJump,
    ReaderSearch,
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

    /// Stable key used for focus handles and accessibility ids.
    pub(super) fn key(self) -> &'static str {
        match self {
            Field::ChatComposer => "chat-composer",
            Field::LibraryUrl => "library-url",
            Field::LibraryPath => "library-path",
            Field::LibrarySearch => "library-search",
            Field::RemoteSearch => "remote-search",
            Field::ChatsSearch => "chats-search",
            Field::PanelRename => "panel-rename",
            Field::ChatsRename => "chats-rename",
            Field::SettingsBaseUrl => "settings-base-url",
            Field::SettingsModel => "settings-model",
            Field::SettingsModelSearch => "settings-model-search",
            Field::SettingsApiKey => "settings-api-key",
            Field::SettingsThreshold => "settings-threshold",
            Field::SettingsCalibreUrl => "settings-calibre-url",
            Field::SettingsCalibreUsername => "settings-calibre-username",
            Field::SettingsCalibrePassword => "settings-calibre-password",
            Field::SettingsZoteroUserId => "settings-zotero-user-id",
            Field::SettingsZoteroApiKey => "settings-zotero-api-key",
            Field::SettingsZoteroBaseUrl => "settings-zotero-base-url",
            Field::SettingsMarketplaceUrl => "settings-marketplace-url",
            Field::SettingsDeviceId => "settings-device-id",
            Field::PromptTitle => "prompt-title",
            Field::PromptBody => "prompt-body",
            Field::ReaderPageJump => "reader-page-jump",
            Field::ReaderSearch => "reader-search",
        }
    }

    pub(super) fn focus_key(self) -> String {
        format!("field/{}", self.key())
    }

    pub(super) fn from_key(key: &str) -> Option<Self> {
        let id = key.strip_prefix("field/")?;
        ALL_FIELDS.iter().copied().find(|field| field.key() == id)
    }

    /// Accessible name for the input.
    pub(super) fn label(self) -> &'static str {
        match self {
            Field::ChatComposer => "Message",
            Field::LibraryUrl => "Document URL",
            Field::LibraryPath => "Document path",
            Field::LibrarySearch => "Search the library",
            Field::RemoteSearch => "Search the remote library",
            Field::ChatsSearch => "Search drafts and conversations",
            Field::PanelRename => "Conversation title",
            Field::ChatsRename => "Conversation title",
            Field::SettingsBaseUrl => "Base URL",
            Field::SettingsModel => "Model id",
            Field::SettingsModelSearch => "Filter models",
            Field::SettingsApiKey => "API key",
            Field::SettingsThreshold => "Context budget threshold",
            Field::SettingsCalibreUrl => "Calibre server URL",
            Field::SettingsCalibreUsername => "Calibre username",
            Field::SettingsCalibrePassword => "Calibre password",
            Field::SettingsZoteroUserId => "Zotero user id",
            Field::SettingsZoteroApiKey => "Zotero API key",
            Field::SettingsZoteroBaseUrl => "Zotero API base URL",
            Field::SettingsMarketplaceUrl => "Skills marketplace URL",
            Field::SettingsDeviceId => "Installation id",
            Field::PromptTitle => "Prompt title",
            Field::PromptBody => "Prompt instructions",
            Field::ReaderPageJump => "Jump to page",
            Field::ReaderSearch => "Find in document",
        }
    }
}

const ALL_FIELDS: [Field; 25] = [
    Field::ChatComposer,
    Field::LibraryUrl,
    Field::LibraryPath,
    Field::LibrarySearch,
    Field::RemoteSearch,
    Field::ChatsSearch,
    Field::PanelRename,
    Field::ChatsRename,
    Field::SettingsBaseUrl,
    Field::SettingsModel,
    Field::SettingsModelSearch,
    Field::SettingsApiKey,
    Field::SettingsThreshold,
    Field::SettingsCalibreUrl,
    Field::SettingsCalibreUsername,
    Field::SettingsCalibrePassword,
    Field::SettingsZoteroUserId,
    Field::SettingsZoteroApiKey,
    Field::SettingsZoteroBaseUrl,
    Field::SettingsMarketplaceUrl,
    Field::SettingsDeviceId,
    Field::PromptTitle,
    Field::PromptBody,
    Field::ReaderPageJump,
    Field::ReaderSearch,
];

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
    /// Monotonic id of the in-flight send/compaction, used to ignore stale
    /// background results after Stop.
    pub request_id: u64,
    /// Cancellation flag shared with the streaming thread.
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Whether the history is pinned to the bottom for streaming auto-scroll.
    pub pinned: bool,
    /// A delta arrived while the user was scrolled up; offers "Jump to latest".
    pub unseen: bool,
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
            request_id: 0,
            cancel: None,
            pinned: true,
            unseen: false,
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
    pub model_search: String,
    pub status: String,
}

/// A focusable editable field bound to the shared [`TextEditor`].
pub(super) struct FieldEditor {
    pub field: Field,
    pub editor: TextEditor,
}

/// Persistent, self-dismissing operation notice.
pub(super) struct Toast {
    pub text: String,
    pub error: bool,
    pub detail: Option<String>,
    pub detail_open: bool,
    pub expires_at: Option<Instant>,
}

/// What the unified confirmation dialog will do when accepted.
#[derive(Clone)]
pub(super) enum ConfirmAction {
    DeleteDocument(Document),
    DeleteConversation { id: String, draft: bool },
    DiscardPanelDraft { id: String },
    DeletePrompt { id: String },
    ClearProviderKey { provider: String },
    ClearServerSecret { name: &'static str },
    UninstallSkill { skill_id: String },
    LeaveSettings { target: Screen, via_back: bool },
    CloseWindow,
}

pub(super) struct ConfirmState {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

/// Results of background work, delivered to the UI thread by the pump.
pub enum TaskMessage {
    ChatDelta {
        conversation_id: String,
        request_id: u64,
        delta: String,
    },
    ChatDone {
        conversation_id: String,
        provider: String,
        request_id: u64,
        result: Result<SendOutcome, String>,
    },
    CompactDone {
        conversation_id: String,
        provider: String,
        request_id: u64,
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
        request_id: u64,
        result: Result<String, String>,
    },
    CoversDone {
        ready: Vec<(String, PathBuf)>,
        negatives: Vec<String>,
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

/// Appends a run to a styled-text run list, merging with an identical
/// neighbour so long fields produce few runs.
fn push_text_run(
    runs: &mut Vec<(usize, u32, Option<u32>)>,
    chunk: &str,
    color: u32,
    background: Option<u32>,
) {
    if chunk.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.1 == color && last.2 == background {
            last.0 += chunk.len();
            return;
        }
    }
    runs.push((chunk.len(), color, background));
}

fn styled_run(len: usize, color: u32, background: Option<u32>) -> TextRun {
    TextRun {
        len,
        font: gpui::font(theme::UI_FONT),
        color: rgb(color).into(),
        background_color: background.map(|bg| rgb(bg).into()),
        underline: None,
        strikethrough: None,
    }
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
    /// Focus handles for every focusable control, keyed by stable control id.
    pub(super) focus_handles: RefCell<HashMap<String, FocusHandle>>,
    /// The field editor currently bound to the focused text field.
    pub(super) editor: Option<FieldEditor>,
    /// A control to focus after the next frame has rendered.
    pub(super) pending_focus: RefCell<Option<String>>,
    pub(super) active_field: Option<Field>,
    pub(super) status: String,
    pub(super) toast: Option<Toast>,
    pub(super) confirm: Option<ConfirmState>,
    pub(super) help_open: bool,
    pub(super) nav_collapsed: bool,
    pub(super) window_title: RefCell<String>,
    pub(super) bounds_subscription: Option<gpui::Subscription>,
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
    pub(super) library_search: String,
    pub(super) library_sort: util::LibrarySort,
    pub(super) library_status: String,
    pub(super) library_busy: bool,
    pub(super) covers_dir: PathBuf,
    pub(super) cover_requests: HashSet<String>,
    pub(super) cover_negatives: HashSet<String>,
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
    /// PDF fit-width zoom multiplier (1.0 = fit the available column).
    pub(super) reader_zoom: f32,
    /// Latest measured reader viewport width reported by the layout canvas.
    pub(super) reader_viewport: Rc<RefCell<Option<f32>>>,
    pub(super) reader_last_viewport: f32,
    pub(super) reader_page_jump: String,
    pub(super) reader_search: String,
    /// Selected EPUB paragraphs (indices into the current chapter's split).
    pub(super) epub_selection: Vec<usize>,
    pub(super) epub_selection_anchor: Option<usize>,
    pub(super) epub_selected_chapter: Option<usize>,

    // Chat panel.
    pub(super) panel: ChatPanelState,
    pub(super) panel_scroll: ScrollHandle,
    pub(super) composer_drafts: HashMap<String, String>,
    pub(super) panel_provider_menu_open: bool,
    pub(super) panel_prompt_menu_open: bool,

    // Chats screen.
    pub(super) chats_tab: ChatsTab,
    pub(super) drafts: Vec<Conversation>,
    pub(super) conversations: Vec<Conversation>,
    pub(super) chats_status: String,
    pub(super) chats_rename_id: Option<String>,
    pub(super) chats_rename_text: String,
    pub(super) chats_search: String,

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
    pub(super) skills_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(super) skills_request_id: u64,
    pub(super) settings_advanced_open: bool,
    pub(super) settings_provider_menu_open: bool,
    pub(super) settings_diagnostics_open: bool,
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
        let focus_handle = cx.focus_handle();
        let mut focus_handles = HashMap::new();
        focus_handles.insert("root".to_owned(), focus_handle.clone());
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
            focus_handle,
            focus_handles: RefCell::new(focus_handles),
            editor: None,
            pending_focus: RefCell::new(None),
            active_field: None,
            status: String::new(),
            toast: None,
            confirm: None,
            help_open: false,
            nav_collapsed: false,
            window_title: RefCell::new(String::new()),
            bounds_subscription: None,
            task_tx,
            task_rx,
            tab: LibraryTab::Local,
            documents: Vec::new(),
            cover_paths: HashMap::new(),
            missing_docs: HashSet::new(),
            doc_titles: HashMap::new(),
            library_url: String::new(),
            library_path: String::new(),
            library_search: String::new(),
            library_sort: util::LibrarySort::Recent,
            library_status: String::new(),
            library_busy: false,
            covers_dir,
            cover_requests: HashSet::new(),
            cover_negatives: HashSet::new(),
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
            reader_zoom: 1.0,
            reader_viewport: Rc::new(RefCell::new(None)),
            reader_last_viewport: 0.0,
            reader_page_jump: String::new(),
            reader_search: String::new(),
            epub_selection: Vec::new(),
            epub_selection_anchor: None,
            epub_selected_chapter: None,
            panel: ChatPanelState::empty(provider),
            panel_scroll: ScrollHandle::new(),
            composer_drafts: HashMap::new(),
            panel_provider_menu_open: false,
            panel_prompt_menu_open: false,
            chats_tab: ChatsTab::Drafts,
            drafts: Vec::new(),
            conversations: Vec::new(),
            chats_status: String::new(),
            chats_rename_id: None,
            chats_rename_text: String::new(),
            chats_search: String::new(),
            settings_state,
            skills_catalog: Vec::new(),
            installed_skills: Vec::new(),
            skill_runs: Vec::new(),
            skills_status: String::new(),
            skills_busy: false,
            skills_browsing: false,
            skills_running: None,
            skills_catalog_loaded: false,
            skills_cancel: None,
            skills_request_id: 0,
            settings_advanced_open: false,
            settings_provider_menu_open: false,
            settings_diagnostics_open: false,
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

    /// The active antiquarian surface treatment: translucent glass tiers unless
    /// the user turned glass effects off (or the environment forces reduced
    /// transparency).
    pub(super) fn look(&self) -> theme::Look {
        if self.settings_data.glass_effects && theme::glass_env_enabled() {
            theme::Look::glass()
        } else {
            theme::Look::solid()
        }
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
        if let Some(toast) = &self.toast {
            if toast.expires_at.is_some_and(|at| Instant::now() >= at) {
                self.toast = None;
                self.status.clear();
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
                request_id,
                delta,
            } => {
                let current = self
                    .panel
                    .conversation
                    .as_ref()
                    .is_some_and(|conversation| conversation.id == conversation_id)
                    && self.panel.request_id == request_id;
                if current {
                    self.panel.streaming.push_str(&delta);
                    let offset = self.panel_scroll.offset().y.as_f32();
                    let max = self.panel_scroll.max_offset().y.as_f32();
                    let near_bottom = max <= 0.0 || (max - offset) <= 56.0;
                    if near_bottom && self.panel.pinned {
                        self.panel_scroll.scroll_to_bottom();
                        self.panel.unseen = false;
                    } else {
                        self.panel.unseen = true;
                    }
                    true
                } else {
                    false
                }
            }
            TaskMessage::ChatDone {
                conversation_id,
                provider,
                request_id,
                result,
            } => {
                self.finish_panel_send(&conversation_id, &provider, request_id, result, cx);
                true
            }
            TaskMessage::CompactDone {
                conversation_id,
                provider,
                request_id,
                result,
            } => {
                self.finish_compact(&conversation_id, &provider, request_id, result, cx);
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
                request_id,
                result,
            } => {
                self.finish_skill_run(&document_id, &skill_id, &skill_name, request_id, result, cx);
                true
            }
            TaskMessage::CoversDone { ready, negatives } => {
                self.finish_covers(ready, negatives, cx);
                true
            }
        }
    }

    // ---- Focus, notices and confirmation plumbing -------------------------

    /// Returns (creating once) the stable focus handle for a control key.
    pub(super) fn focus_handle_for(&self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        if let Some(handle) = self.focus_handles.borrow().get(key) {
            return handle.clone();
        }
        let handle = cx.focus_handle();
        self.focus_handles
            .borrow_mut()
            .insert(key.to_owned(), handle.clone());
        handle
    }

    /// The key of the control that currently holds keyboard focus.
    pub(super) fn focused_control_key(&self, window: &Window) -> Option<String> {
        self.focus_handles
            .borrow()
            .iter()
            .find_map(|(key, handle)| handle.is_focused(window).then(|| key.clone()))
    }

    /// Schedules focus for a control once the next frame has rendered it.
    pub(super) fn focus_after_render(&self, key: &str) {
        *self.pending_focus.borrow_mut() = Some(key.to_owned());
    }

    /// Moves focus to an editable field and makes it the active field.
    pub(super) fn focus_field_now(
        &mut self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = self.focus_handle_for(&field.focus_key(), cx);
        handle.focus(window, cx);
        self.activate_field(field);
        cx.notify();
    }

    pub(super) fn activate_field(&mut self, field: Field) {
        let text = self.field_text(field).unwrap_or_default().to_owned();
        self.active_field = Some(field);
        self.editor = Some(FieldEditor {
            field,
            editor: TextEditor::new(&text),
        });
    }

    pub(super) fn ensure_editor(&mut self) {
        let Some(field) = self.active_field else {
            self.editor = None;
            return;
        };
        if self
            .editor
            .as_ref()
            .is_none_or(|bound| bound.field != field)
        {
            let text = self.field_text(field).unwrap_or_default().to_owned();
            self.editor = Some(FieldEditor {
                field,
                editor: TextEditor::new(&text),
            });
        }
    }

    /// Re-reads the canonical field value into its editor after an action
    /// (send, save, clear) changes the stored value.
    pub(super) fn reload_editor_from_field(&mut self) {
        let Some(field) = self.active_field else {
            return;
        };
        let text = self.field_text(field).unwrap_or_default().to_owned();
        if let Some(bound) = self.editor.as_mut().filter(|bound| bound.field == field) {
            bound.editor.set_text(&text);
        } else {
            self.editor = Some(FieldEditor {
                field,
                editor: TextEditor::new(&text),
            });
        }
    }

    pub(super) fn field_text(&self, field: Field) -> Option<&str> {
        Some(match field {
            Field::ChatComposer => self.panel.input.as_str(),
            Field::LibraryUrl => self.library_url.as_str(),
            Field::LibraryPath => self.library_path.as_str(),
            Field::LibrarySearch => self.library_search.as_str(),
            Field::RemoteSearch => self.remote_query.as_str(),
            Field::ChatsSearch => self.chats_search.as_str(),
            Field::PanelRename => self.panel.rename_text.as_str(),
            Field::ChatsRename => self.chats_rename_text.as_str(),
            Field::SettingsBaseUrl => self.settings_state.base_url.as_str(),
            Field::SettingsModel => self.settings_state.model.as_str(),
            Field::SettingsModelSearch => self.settings_state.model_search.as_str(),
            Field::SettingsApiKey => self.settings_state.api_key.as_str(),
            Field::SettingsThreshold => self.settings_state.threshold_text.as_str(),
            Field::SettingsCalibreUrl => self.settings_state.calibre_url.as_str(),
            Field::SettingsCalibreUsername => self.settings_state.calibre_username.as_str(),
            Field::SettingsCalibrePassword => self.settings_state.calibre_password.as_str(),
            Field::SettingsZoteroUserId => self.settings_state.zotero_user_id.as_str(),
            Field::SettingsZoteroApiKey => self.settings_state.zotero_api_key.as_str(),
            Field::SettingsZoteroBaseUrl => self.settings_state.zotero_base_url.as_str(),
            Field::SettingsMarketplaceUrl => self.settings_state.marketplace_url.as_str(),
            Field::SettingsDeviceId => self.settings_state.device_id.as_str(),
            Field::PromptTitle => self.settings_state.prompt_title.as_str(),
            Field::PromptBody => self.settings_state.prompt_body.as_str(),
            Field::ReaderPageJump => self.reader_page_jump.as_str(),
            Field::ReaderSearch => self.reader_search.as_str(),
        })
    }

    /// Copies the active editor's text back into its canonical field and
    /// persists composer drafts per conversation.
    pub(super) fn write_editor_to_field(&mut self) {
        let Some(bound) = self.editor.as_ref() else {
            return;
        };
        let field = bound.field;
        let text = bound.editor.text().to_owned();
        let conversation_id = (field == Field::ChatComposer)
            .then(|| {
                self.panel
                    .conversation
                    .as_ref()
                    .map(|conversation| conversation.id.clone())
            })
            .flatten();
        let target: Option<&mut String> = match field {
            Field::ChatComposer => Some(&mut self.panel.input),
            Field::LibraryUrl => Some(&mut self.library_url),
            Field::LibraryPath => Some(&mut self.library_path),
            Field::LibrarySearch => Some(&mut self.library_search),
            Field::RemoteSearch => Some(&mut self.remote_query),
            Field::ChatsSearch => Some(&mut self.chats_search),
            Field::PanelRename => Some(&mut self.panel.rename_text),
            Field::ChatsRename => Some(&mut self.chats_rename_text),
            Field::SettingsBaseUrl => Some(&mut self.settings_state.base_url),
            Field::SettingsModel => Some(&mut self.settings_state.model),
            Field::SettingsModelSearch => Some(&mut self.settings_state.model_search),
            Field::SettingsApiKey => Some(&mut self.settings_state.api_key),
            Field::SettingsThreshold => Some(&mut self.settings_state.threshold_text),
            Field::SettingsCalibreUrl => Some(&mut self.settings_state.calibre_url),
            Field::SettingsCalibreUsername => Some(&mut self.settings_state.calibre_username),
            Field::SettingsCalibrePassword => Some(&mut self.settings_state.calibre_password),
            Field::SettingsZoteroUserId => Some(&mut self.settings_state.zotero_user_id),
            Field::SettingsZoteroApiKey => Some(&mut self.settings_state.zotero_api_key),
            Field::SettingsZoteroBaseUrl => Some(&mut self.settings_state.zotero_base_url),
            Field::SettingsMarketplaceUrl => Some(&mut self.settings_state.marketplace_url),
            Field::SettingsDeviceId => Some(&mut self.settings_state.device_id),
            Field::PromptTitle => Some(&mut self.settings_state.prompt_title),
            Field::PromptBody => Some(&mut self.settings_state.prompt_body),
            Field::ReaderPageJump => Some(&mut self.reader_page_jump),
            Field::ReaderSearch => Some(&mut self.reader_search),
        };
        if let Some(target) = target {
            *target = text.clone();
        }
        if let Some(id) = conversation_id {
            self.save_composer_draft(&id, &text);
        }
    }

    /// Stores an unsent composer draft in memory and in the settings table so
    /// switching conversations, closing the panel or restarting never loses it.
    pub(super) fn save_composer_draft(&mut self, conversation_id: &str, text: &str) {
        let key = format!("{SETTING_COMPOSER_PREFIX}{conversation_id}");
        if text.is_empty() {
            self.composer_drafts.remove(conversation_id);
            let _ = self.settings.set_raw_setting(&key, "");
        } else {
            self.composer_drafts
                .insert(conversation_id.to_owned(), text.to_owned());
            let _ = self.settings.set_raw_setting(&key, text);
        }
    }

    pub(super) fn load_composer_draft(&mut self, conversation_id: &str) -> String {
        if let Some(text) = self.composer_drafts.get(conversation_id) {
            return text.clone();
        }
        let key = format!("{SETTING_COMPOSER_PREFIX}{conversation_id}");
        let stored = self
            .settings
            .raw_setting(&key)
            .ok()
            .flatten()
            .unwrap_or_default();
        if !stored.is_empty() {
            self.composer_drafts
                .insert(conversation_id.to_owned(), stored.clone());
        }
        stored
    }

    pub(super) fn forget_composer_draft(&mut self, conversation_id: &str) {
        self.save_composer_draft(conversation_id, "");
    }

    /// Keeps the focused field and the editing model in sync after Tab or a
    /// programmatic focus change.
    fn sync_field_focus(&mut self, window: &mut Window) {
        let focused_key = self.focused_control_key(window);
        let focused_field = focused_key.as_deref().and_then(Field::from_key);
        match focused_field {
            Some(field) => {
                if self.active_field != Some(field) {
                    self.activate_field(field);
                }
            }
            None => {
                if focused_key.is_some() && self.active_field.is_some() {
                    self.active_field = None;
                    self.editor = None;
                }
            }
        }
    }

    /// Focuses the control requested during the previous frame.
    fn schedule_pending_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.pending_focus.borrow_mut().take() else {
            return;
        };
        let handle = self.focus_handle_for(&key, cx);
        window.defer(cx, move |window, cx| {
            handle.focus(window, cx);
        });
    }

    /// Copies the reader viewport width measured by its canvas into state and
    /// re-renders the page when the window resized (fit-width PDF pages).
    fn sync_reader_measurement(&mut self, cx: &mut Context<Self>) {
        let measured = *self.reader_viewport.borrow();
        if let Some(width) = measured {
            if (width - self.reader_last_viewport).abs() > 1.0 {
                self.reader_last_viewport = width;
                cx.notify();
            }
        }
    }

    // ---- Notices ----------------------------------------------------------

    pub(super) fn notify_success(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.status = text.clone();
        self.toast = Some(Toast {
            text,
            error: false,
            detail: None,
            detail_open: false,
            expires_at: Some(Instant::now() + Duration::from_secs(5)),
        });
    }

    pub(super) fn notify_info(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.status = text.clone();
        self.toast = Some(Toast {
            text,
            error: false,
            detail: None,
            detail_open: false,
            expires_at: Some(Instant::now() + Duration::from_secs(4)),
        });
    }

    pub(super) fn notify_error(&mut self, text: impl Into<String>, detail: Option<String>) {
        let text = text.into();
        self.status = text.clone();
        self.toast = Some(Toast {
            text,
            error: true,
            detail,
            detail_open: false,
            expires_at: None,
        });
    }

    pub(super) fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = None;
        self.status.clear();
        cx.notify();
    }

    // ---- Confirmation dialog and help -------------------------------------

    pub(super) fn ask_confirm(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        confirm_label: impl Into<String>,
        action: ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        self.confirm = Some(ConfirmState {
            title: title.into(),
            body: body.into(),
            confirm_label: confirm_label.into(),
            action,
        });
        self.focus_after_render("confirm-cancel");
        cx.notify();
    }

    pub(super) fn cancel_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirm = None;
        self.focus_after_render(self.default_focus_key());
        cx.notify();
    }

    /// The control a screen should focus when nothing better is available.
    pub(super) fn default_focus_key(&self) -> &'static str {
        if self.help_open {
            return "help-close";
        }
        match self.screen {
            Screen::Library => "field/library-search",
            Screen::Reader => "reader-page",
            Screen::Chats => "field/chats-search",
            Screen::Settings => "settings-provider-menu",
            Screen::Skills => "skills-browse",
        }
    }

    pub(super) fn toggle_help(&mut self, cx: &mut Context<Self>) {
        self.help_open = !self.help_open;
        if self.help_open {
            self.focus_after_render("help-close");
        } else {
            self.focus_after_render(self.default_focus_key());
        }
        cx.notify();
    }

    /// Executes the accepted confirmation action and closes the dialog.
    pub(super) fn confirm_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        match confirm.action {
            ConfirmAction::DeleteDocument(document) => {
                self.perform_delete_document(document, cx);
            }
            ConfirmAction::DeleteConversation { id, draft } => {
                self.perform_delete_conversation(&id, draft, cx);
            }
            ConfirmAction::DiscardPanelDraft { id } => {
                self.perform_discard_panel_conversation(&id, cx);
            }
            ConfirmAction::DeletePrompt { id } => {
                self.perform_delete_prompt(&id, cx);
            }
            ConfirmAction::ClearProviderKey { provider } => {
                self.perform_clear_provider_key(&provider, cx);
            }
            ConfirmAction::ClearServerSecret { name } => {
                self.perform_clear_server_secret(name, cx);
            }
            ConfirmAction::UninstallSkill { skill_id } => {
                self.perform_uninstall_skill(&skill_id, cx);
            }
            ConfirmAction::LeaveSettings { target, via_back } => {
                if via_back {
                    self.go_back_inner(cx);
                } else {
                    self.go_to_inner(target, cx);
                }
            }
            ConfirmAction::CloseWindow => {
                self.save_window_geometry(window);
                window.remove_window();
            }
        }
        cx.notify();
    }

    pub(super) fn save_window_geometry(&self, window: &Window) {
        let bounds = window.bounds();
        let text = format!(
            "{},{},{},{}",
            bounds.origin.x.as_f32(),
            bounds.origin.y.as_f32(),
            bounds.size.width.as_f32(),
            bounds.size.height.as_f32()
        );
        let _ = self
            .settings
            .set_raw_setting(SETTING_WINDOW_GEOMETRY, &text);
    }

    /// Keyboard activation (Enter/Space) for the focused control. Returns
    /// whether the key was consumed; controls that need no special keyboard
    /// handling simply return false and fall through to the browser's default.
    fn activate_control(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if key.ends_with("-chat-toggle") {
            self.toggle_panel(cx);
            return true;
        }
        match key {
            "nav-Library" => self.go_to(Screen::Library, cx),
            "nav-Reader" => self.go_to(Screen::Reader, cx),
            "nav-Chats" => self.go_to(Screen::Chats, cx),
            "nav-Settings" => self.go_to(Screen::Settings, cx),
            "nav-Skills" => self.go_to(Screen::Skills, cx),
            "nav-provider" => self.go_to(Screen::Settings, cx),
            "nav-help" => self.toggle_help(cx),
            "nav-collapse" => {
                self.nav_collapsed = !self.nav_collapsed;
                cx.notify();
            }
            "confirm-cancel" => self.cancel_confirm(cx),
            "confirm-accept" => self.confirm_current(window, cx),
            "help-close" => {
                self.help_open = false;
                self.focus_after_render(self.default_focus_key());
                cx.notify();
            }
            "toast-close" => self.dismiss_toast(cx),
            "toast-details" => {
                if let Some(toast) = self.toast.as_mut() {
                    toast.detail_open = !toast.detail_open;
                }
                cx.notify();
            }
            // Library
            "library-import-files" => self.pick_import_files(cx),
            "library-import-path" => self.import_path_from_field(cx),
            "library-download-url" => self.import_url_from_field(cx),
            "library-refresh" => {
                self.refresh_library();
                self.library_status.clear();
                cx.notify();
            }
            "library-sort-recent" => {
                self.library_sort = util::LibrarySort::Recent;
                cx.notify();
            }
            "library-sort-title" => {
                self.library_sort = util::LibrarySort::Title;
                cx.notify();
            }
            "library-clear-search" | "library-clear-search-empty" => {
                self.library_search.clear();
                self.reload_editor_from_field();
                self.focus_after_render("field/library-search");
                cx.notify();
            }
            "library-tab-local" => self.select_library_tab(LibraryTab::Local, cx),
            "library-tab-calibre" => self.select_library_tab(LibraryTab::Calibre, cx),
            "library-tab-zotero" => self.select_library_tab(LibraryTab::Zotero, cx),
            "remote-back" => self.remote_back(cx),
            "remote-browse" => self.start_remote_browse(cx),
            "remote-search" => self.start_remote_search(cx),
            "remote-open-settings" => self.go_to(Screen::Settings, cx),
            // Chats
            "chats-new" => self.new_conversation(cx),
            "chats-tab-drafts" => {
                self.chats_tab = ChatsTab::Drafts;
                self.active_field = None;
                self.editor = None;
                cx.notify();
            }
            "chats-tab-conversations" => {
                self.chats_tab = ChatsTab::Conversations;
                self.active_field = None;
                self.editor = None;
                cx.notify();
            }
            "chats-rename-save" => self.commit_chats_rename(cx),
            "chats-rename-cancel" => {
                self.chats_rename_id = None;
                self.chats_rename_text.clear();
                self.active_field = None;
                self.editor = None;
                self.focus_after_render("field/chats-search");
                cx.notify();
            }
            "chats-clear-search" => {
                self.chats_search.clear();
                self.reload_editor_from_field();
                self.focus_after_render("field/chats-search");
                cx.notify();
            }
            // Chat panel
            "panel-compact" => self.compact_panel(cx),
            "panel-rename" => {
                if let Some(conversation) = self.panel.conversation.clone() {
                    self.panel.rename_text = conversation.title.clone();
                    self.panel.renaming = true;
                    self.focus_after_render(&Field::PanelRename.focus_key());
                    cx.notify();
                }
            }
            "panel-discard" => self.request_discard_panel_conversation(cx),
            "panel-collapse" => {
                self.panel_open = false;
                self.active_field = None;
                self.editor = None;
                self.focus_after_render(self.default_focus_key());
                cx.notify();
            }
            "panel-rename-save" => self.commit_panel_rename(cx),
            "panel-rename-cancel" => {
                self.panel.renaming = false;
                self.panel.rename_text = self
                    .panel
                    .conversation
                    .as_ref()
                    .map(|conversation| conversation.title.clone())
                    .unwrap_or_default();
                self.focus_after_render(&Field::ChatComposer.focus_key());
                cx.notify();
            }
            "panel-new-conversation" => self.new_conversation_for_panel(cx),
            "panel-open-chats" => self.go_to(Screen::Chats, cx),
            "panel-open-settings" => self.go_to(Screen::Settings, cx),
            "panel-provider-menu" => {
                self.panel_provider_menu_open = !self.panel_provider_menu_open;
                cx.notify();
            }
            "panel-send" => {
                if self.panel.busy {
                    self.stop_streaming(cx);
                } else {
                    self.send_from_composer(cx);
                }
            }
            "panel-stop" => self.stop_streaming(cx),
            "panel-retry" => self.retry_panel_send(cx),
            "panel-jump-latest" => {
                self.panel_scroll.scroll_to_bottom();
                self.panel.pinned = true;
                self.panel.unseen = false;
                cx.notify();
            }
            "panel-prompt-more" => {
                self.panel_prompt_menu_open = !self.panel_prompt_menu_open;
                cx.notify();
            }
            "panel-prompt-less" => {
                self.panel_prompt_menu_open = false;
                cx.notify();
            }
            "copy-excerpt" => {
                if let Some(excerpt) = self
                    .panel
                    .conversation
                    .as_ref()
                    .map(|conversation| conversation.excerpt_text.clone())
                    .filter(|text| !text.trim().is_empty())
                {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(excerpt));
                    self.notify_info("Copied excerpt.");
                }
            }
            "reader-copy-excerpt" => {
                if let Some(excerpt) = self
                    .reader
                    .as_ref()
                    .and_then(|_| self.selected_text.clone())
                    .filter(|text| !text.trim().is_empty())
                {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(excerpt));
                    self.notify_info("Copied excerpt.");
                }
            }
            "copy-streaming" => {
                if !self.panel.streaming.trim().is_empty() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.panel.streaming.clone(),
                    ));
                    self.notify_info("Copied reply so far.");
                }
            }
            // Settings
            "settings-provider-menu" => {
                self.settings_provider_menu_open = !self.settings_provider_menu_open;
                cx.notify();
            }
            "settings-fetch-models" => self.fetch_models_for_provider(cx),
            "settings-save-provider" => self.save_provider_settings(cx),
            "settings-clear-key" => self.request_clear_provider_key(cx),
            "settings-glass-switch" => self.toggle_glass_effects(cx),
            "settings-vision-switch" => self.toggle_vision_override(cx),
            "settings-typeset-switch" => self.toggle_typeset_formulas(cx),
            "settings-advanced-toggle" => {
                self.settings_advanced_open = !self.settings_advanced_open;
                cx.notify();
            }
            "settings-diagnostics-toggle" => {
                self.settings_diagnostics_open = !self.settings_diagnostics_open;
                cx.notify();
            }
            "settings-save-servers" => self.save_server_settings(cx),
            "settings-clear-calibre" => self.request_clear_server_secret(
                crate::models::SECRET_CALIBRE_PASSWORD,
                "Calibre password",
                cx,
            ),
            "settings-clear-zotero" => self.request_clear_server_secret(
                crate::models::SECRET_ZOTERO_API_KEY,
                "Zotero API key",
                cx,
            ),
            "settings-save-marketplace" => self.save_marketplace_setting(cx),
            "settings-save-device" => self.save_device_id(cx),
            "settings-save-all" => self.save_all_settings(cx),
            "settings-discard" => self.discard_settings_changes(cx),
            "prompt-save" => self.save_prompt_editor(cx),
            "prompt-new" => self.new_prompt_editor(cx),
            // Skills
            "skills-browse" => self.browse_skills(cx),
            "skills-open-settings" => self.go_to(Screen::Settings, cx),
            "skills-cancel" => self.cancel_skill_run(cx),
            // Reader
            "reader-back" => self.leave_reader_to_library(cx),
            "reader-chat" => self.open_reader_chat(cx),
            "reader-camera" => self.toggle_camera_mode(cx),
            "reader-mode-select" => self.set_reader_mode(ReaderMode::Select, cx),
            "reader-mode-crop" => self.set_reader_mode(ReaderMode::Crop, cx),
            "reader-prev-page" => self.change_pdf_page(-1),
            "reader-next-page" => self.change_pdf_page(1),
            "reader-zoom-in" => self.zoom_reader(0.1, cx),
            "reader-zoom-out" => self.zoom_reader(-0.1, cx),
            "reader-zoom-fit" => self.reset_reader_zoom(cx),
            "reader-page-go" => self.jump_to_reader_page(cx),
            "reader-contents-toggle" => {
                self.chapters_open = !self.chapters_open;
                cx.notify();
            }
            "reader-prev-chapter" => self.change_epub_chapter(-1),
            "reader-next-chapter" => self.change_epub_chapter(1),
            "reader-ask-chapter" => self.ask_about_chapter_action(cx),
            "reader-ask-selection" => self.ask_about_epub_selection(cx),
            "reader-clear-selection" => {
                self.epub_selection.clear();
                self.epub_selection_anchor = None;
                cx.notify();
            }
            _ => {}
        }
        let handled = true;
        if let Some(rest) = key.strip_prefix("doc-open:") {
            self.open_document_from_library(rest, cx);
        } else if let Some(rest) = key.strip_prefix("doc-cover:") {
            self.open_document_from_library(rest, cx);
        } else if let Some(rest) = key.strip_prefix("doc-delete:") {
            if let Some(document) = self.documents.iter().find(|doc| doc.id == rest).cloned() {
                self.request_delete_document(document, cx);
            }
        } else if let Some(rest) = key.strip_prefix("chat-open:") {
            self.open_conversation_from_list(rest, cx);
        } else if let Some(rest) = key.strip_prefix("chat-rename:") {
            self.start_chats_rename(rest, cx);
        } else if let Some(rest) = key.strip_prefix("chat-delete:") {
            self.request_delete_conversation(rest, cx);
        } else if let Some(rest) = key.strip_prefix("prompt-chip:") {
            if let Some(prompt) = self.saved_prompts.iter().find(|p| p.id == rest).cloned() {
                self.apply_prompt_chip(prompt, cx);
            }
        } else if let Some(rest) = key.strip_prefix("prompt-edit:") {
            if let Some(prompt) = self.saved_prompts.iter().find(|p| p.id == rest).cloned() {
                self.edit_prompt(&prompt, cx);
            }
        } else if let Some(rest) = key.strip_prefix("prompt-delete:") {
            self.request_delete_prompt(rest, cx);
        } else if let Some(rest) = key.strip_prefix("settings-provider-option:") {
            self.select_settings_provider(rest.to_owned(), cx);
        } else if let Some(rest) = key.strip_prefix("settings-model-option:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(model) = self.settings_state.available_models.get(index).cloned() {
                    self.choose_model(model, cx);
                }
            }
        } else if let Some(rest) = key.strip_prefix("panel-provider-option:") {
            self.select_panel_provider(rest.to_owned(), cx);
        } else if let Some(rest) = key.strip_prefix("copy-message:") {
            let text = if rest == "streaming" {
                self.panel.streaming.clone()
            } else {
                self.panel
                    .messages
                    .iter()
                    .find(|message| message.id == rest)
                    .map(|message| message.text.clone())
                    .unwrap_or_default()
            };
            if !text.trim().is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                self.notify_info("Copied message.");
            }
        } else if let Some(rest) = key.strip_prefix("chapter-row:") {
            if let Ok(index) = rest.parse::<usize>() {
                self.goto_epub_chapter(index);
                cx.notify();
            }
        } else if let Some(rest) = key.strip_prefix("epub-para:") {
            if let Ok(index) = rest.parse::<usize>() {
                self.toggle_epub_paragraph(index, false, cx);
            }
        } else if let Some(rest) = key.strip_prefix("skill-install:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(remote) = self.skills_catalog.get(index).cloned() {
                    self.install_skill(remote, cx);
                }
            }
        } else if let Some(rest) = key.strip_prefix("skill-toggle:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(skill) = self.installed_skills.get(index).cloned() {
                    self.toggle_skill(&skill.skill_id, !skill.enabled, cx);
                }
            }
        } else if let Some(rest) = key.strip_prefix("skill-run:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(skill) = self.installed_skills.get(index).cloned() {
                    self.run_skill(skill, cx);
                }
            }
        } else if let Some(rest) = key.strip_prefix("skill-delete:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(skill) = self.installed_skills.get(index).cloned() {
                    self.request_uninstall_skill(&skill.skill_id, cx);
                }
            }
        } else if let Some(url) = key.strip_prefix("open-link:") {
            if url.starts_with("http://") || url.starts_with("https://") {
                cx.open_url(url);
            }
        } else if let Some(rest) = key.strip_prefix("remote-row:") {
            if let Ok(index) = rest.parse::<usize>() {
                if let Some(item) = self.remote_items.get(index).cloned() {
                    self.open_remote_item(item, cx);
                }
            }
        } else {
            return false;
        }
        handled
    }

    // ---- Navigation -------------------------------------------------------

    pub(super) fn go_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == self.screen {
            if screen == Screen::Settings {
                self.refresh_prompts();
            }
            return;
        }
        if self.screen == Screen::Settings && self.settings_dirty() {
            self.ask_confirm(
                "Discard unsaved settings?",
                "Your changes in Settings haven't been saved. Leaving now discards them.",
                "Discard and leave",
                ConfirmAction::LeaveSettings {
                    target: screen,
                    via_back: false,
                },
                cx,
            );
            return;
        }
        self.go_to_inner(screen, cx);
    }

    pub(super) fn go_to_inner(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == Screen::Reader && self.selected_doc.is_none() {
            self.notify_info("Open a document from the Library first.");
            self.screen = Screen::Library;
            self.refresh_library();
            self.active_field = None;
            self.editor = None;
            self.focus_after_render(self.default_focus_key());
            cx.notify();
            return;
        }
        self.active_field = None;
        self.editor = None;
        self.status.clear();
        self.toast = None;
        let entering = self.screen != screen;
        self.screen = screen;
        match screen {
            Screen::Library => self.refresh_library(),
            Screen::Chats => self.refresh_chat_lists(),
            Screen::Settings => {
                if entering {
                    self.load_settings_state();
                } else {
                    self.refresh_prompts();
                }
            }
            Screen::Skills => self.refresh_skills_screen(),
            Screen::Reader => {}
        }
        self.focus_after_render(self.default_focus_key());
        cx.notify();
    }

    /// The C# `TryGoBack` back stack: overlays, then the panel, then the
    /// reader, then a top-level screen.
    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        self.go_back_inner(cx);
    }

    pub(super) fn go_back_inner(&mut self, cx: &mut Context<Self>) {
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
            self.editor = None;
            self.focus_after_render("root");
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
            self.focus_after_render(self.default_focus_key());
            cx.notify();
            return;
        }
        if self.screen != Screen::Library {
            if self.screen == Screen::Settings && self.settings_dirty() {
                self.ask_confirm(
                    "Discard unsaved settings?",
                    "Your changes in Settings haven't been saved. Going back now discards them.",
                    "Discard and leave",
                    ConfirmAction::LeaveSettings {
                        target: Screen::Library,
                        via_back: true,
                    },
                    cx,
                );
                return;
            }
            self.screen = Screen::Library;
            self.active_field = None;
            self.editor = None;
            self.refresh_library();
            self.focus_after_render(self.default_focus_key());
            cx.notify();
        }
    }

    // ---- Text editing and keyboard -----------------------------------------

    /// Inserts text at the active field's caret (replacing any selection).
    pub(super) fn insert_into_active(&mut self, text: &str) {
        let Some(field) = self.active_field else {
            return;
        };
        self.ensure_editor();
        let allowed_newline = field.allows_newline();
        if let Some(bound) = self.editor.as_mut() {
            if bound.editor.insert(text, allowed_newline) {
                self.write_editor_to_field();
            }
        }
    }

    /// Runs a clipboard/undo command against the active editor.
    fn editor_command(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        if self.active_field.is_none() {
            return false;
        }
        self.ensure_editor();
        let Some(bound) = self.editor.as_mut() else {
            return false;
        };
        let handled = match key {
            "left" => {
                bound.editor.move_left(shift);
                true
            }
            "right" => {
                bound.editor.move_right(shift);
                true
            }
            "home" => {
                bound.editor.move_home(shift);
                true
            }
            "end" => {
                bound.editor.move_end(shift);
                true
            }
            "backspace" => bound.editor.backspace(),
            "delete" => bound.editor.delete(),
            "a" => {
                bound.editor.select_all();
                true
            }
            "c" | "copy" => {
                if let Some(selected) = bound.editor.copy() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(selected));
                    self.notify_info("Copied selection.");
                }
                true
            }
            "x" | "cut" => {
                if let Some(selected) = bound.editor.cut() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(selected));
                    self.notify_info("Cut selection.");
                    self.write_editor_to_field();
                }
                true
            }
            "v" | "paste" => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let allowed_newline = self.active_field.is_some_and(Field::allows_newline);
                    if bound.editor.insert(&text, allowed_newline) {
                        self.write_editor_to_field();
                    }
                    true
                } else {
                    false
                }
            }
            "z" if shift => {
                bound.editor.redo() && {
                    self.write_editor_to_field();
                    true
                }
            }
            "z" => {
                bound.editor.undo() && {
                    self.write_editor_to_field();
                    true
                }
            }
            "y" => {
                bound.editor.redo() && {
                    self.write_editor_to_field();
                    true
                }
            }
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;
        let shift = modifiers.shift;

        // Escape closes the topmost overlay first, then walks the back stack.
        if key == "escape" {
            if self.confirm.is_some() {
                self.cancel_confirm(cx);
                return;
            }
            if self.help_open {
                self.help_open = false;
                self.focus_after_render(self.default_focus_key());
                cx.notify();
                return;
            }
            let had_field = self.active_field.is_some();
            self.go_back(cx);
            if had_field {
                let root = self.focus_handle_for("root", cx);
                root.focus(window, cx);
            }
            return;
        }

        // Tab / Shift+Tab moves focus between controls (or inside a modal).
        if key == "tab" {
            if self.confirm.is_some() {
                let current = self.focused_control_key(window);
                let next = if current.as_deref() == Some("confirm-cancel") {
                    "confirm-accept"
                } else {
                    "confirm-cancel"
                };
                let handle = self.focus_handle_for(next, cx);
                handle.focus(window, cx);
                cx.stop_propagation();
                return;
            }
            if self.help_open {
                cx.stop_propagation();
                return;
            }
            if shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }

        if key == "f1" {
            self.toggle_help(cx);
            return;
        }
        if modifiers.alt && key == "left" {
            self.go_back(cx);
            return;
        }

        // Global screen/panel accelerators.
        if command {
            let screen_for_number = match key {
                "1" => Some(Screen::Library),
                "2" => Some(Screen::Reader),
                "3" => Some(Screen::Chats),
                "4" => Some(Screen::Settings),
                "5" => Some(Screen::Skills),
                _ => None,
            };
            if let Some(screen) = screen_for_number {
                self.go_to(screen, cx);
                return;
            }
            if key == "enter" {
                if self.active_field.is_some() {
                    self.handle_enter(cx);
                    cx.notify();
                }
                return;
            }
            match key {
                "b" => {
                    self.panel_open = !self.panel_open;
                    self.panel_open_changed(cx);
                    return;
                }
                "/" => {
                    self.toggle_help(cx);
                    return;
                }
                "f" | "f3" => {
                    match self.screen {
                        Screen::Reader => self.focus_field_now(Field::ReaderSearch, window, cx),
                        Screen::Chats => self.focus_field_now(Field::ChatsSearch, window, cx),
                        _ => self.focus_field_now(Field::LibrarySearch, window, cx),
                    }
                    return;
                }
                "g" if self.screen == Screen::Reader => {
                    if matches!(self.reader, Some(ReaderContent::Pdf { .. })) {
                        self.focus_field_now(Field::ReaderPageJump, window, cx);
                    }
                    return;
                }
                "=" | "+" | "plus" | "add" if self.screen == Screen::Reader => {
                    self.zoom_reader(0.1, cx);
                    return;
                }
                "-" | "_" | "minus" | "subtract" if self.screen == Screen::Reader => {
                    self.zoom_reader(-0.1, cx);
                    return;
                }
                "0" if self.screen == Screen::Reader => {
                    self.reset_reader_zoom(cx);
                    return;
                }
                _ => {}
            }
            if self.active_field.is_some() {
                if self.editor_command(key, shift, cx) {
                    cx.stop_propagation();
                }
                return;
            }
            if key == "c" {
                if let Some(text) = self.selected_text.clone() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    self.notify_info("Copied excerpt.");
                }
                return;
            }
            return;
        }

        // Enter/Space activates the focused control unless a field is editing.
        if matches!(key, "enter" | "space") && self.active_field.is_none() {
            if let Some(control) = self.focused_control_key(window) {
                if control != "root"
                    && control != "reader-page"
                    && control != "chat-panel"
                    && self.activate_control(&control, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
            }
        }

        if let Some(field) = self.active_field {
            // While editing a field, movement/editing keys go to the editor.
            match key {
                "left" | "right" | "home" | "end" | "backspace" | "delete" => {
                    if self.editor_command(key, shift, cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                "enter" => {
                    if shift && field.allows_newline() {
                        self.insert_into_active("\n");
                    } else {
                        self.handle_enter(cx);
                    }
                    cx.notify();
                    return;
                }
                "space" => {
                    self.insert_into_active(" ");
                    cx.notify();
                    return;
                }
                _ => {
                    if let Some(character) = &event.keystroke.key_char {
                        if character != "\r" && character != "\n" {
                            self.insert_into_active(character);
                            cx.notify();
                        }
                    }
                    return;
                }
            }
        }

        // Reader paging keys when no field/control consumed the key.
        if self.screen == Screen::Reader && self.reader.is_some() {
            let forward = matches!(key, "pagedown") || (key == "space" && !shift);
            let backward = matches!(key, "pageup") || (key == "space" && shift);
            if forward || backward {
                let delta = if forward { 1 } else { -1 };
                match self.reader {
                    Some(ReaderContent::Pdf { .. }) => self.change_pdf_page(delta),
                    Some(ReaderContent::Epub { .. }) => {
                        self.change_epub_chapter(delta);
                    }
                    None => {}
                }
                cx.notify();
                cx.stop_propagation();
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
            Some(Field::ReaderPageJump) => self.jump_to_reader_page(cx),
            Some(Field::ReaderSearch) => {
                self.reader_status = self.reader_search_status();
                cx.notify();
            }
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

    /// Builds the visible text runs for an input: selection highlight, a real
    /// caret at the character cursor, and masked bullets for secret fields.
    fn field_styled_text(
        &self,
        field: Field,
        value: &str,
        active: bool,
        placeholder: &str,
        masked: bool,
    ) -> StyledText {
        if !active {
            if value.is_empty() {
                return StyledText::new(placeholder.to_owned()).with_runs(vec![styled_run(
                    placeholder.len(),
                    theme::MUTED,
                    None,
                )]);
            }
            let shown = if masked {
                "•".repeat(value.chars().count())
            } else {
                value.to_owned()
            };
            let len = shown.len();
            return StyledText::new(shown).with_runs(vec![styled_run(len, theme::INK, None)]);
        }

        let fallback = TextEditor::new(value);
        let editor = self
            .editor
            .as_ref()
            .filter(|bound| bound.field == field)
            .map(|bound| &bound.editor)
            .unwrap_or(&fallback);
        let chars: Vec<char> = editor.text().chars().collect();
        let len = chars.len();
        let cursor = editor.cursor().min(len);
        let selection = editor
            .selection()
            .map(|(start, end)| (start.min(len), end.min(len)));

        let mut text = String::new();
        let mut runs: Vec<(usize, u32, Option<u32>)> = Vec::new();

        if len == 0 {
            text.push('▏');
            runs.push(('▏'.len_utf8(), theme::INK, None));
            if !placeholder.is_empty() {
                text.push_str(placeholder);
                runs.push((placeholder.len(), theme::MUTED, None));
            }
        } else {
            for index in 0..=len {
                if index == cursor {
                    text.push('▏');
                    push_text_run(&mut runs, "▏", theme::INK, None);
                }
                if index == len {
                    break;
                }
                let shown = if masked {
                    '•'
                } else {
                    chars.get(index).copied().unwrap_or(' ')
                };
                let selected = selection.is_some_and(|(start, end)| index >= start && index < end);
                let mut buffer = [0u8; 4];
                let encoded = shown.encode_utf8(&mut buffer);
                text.push_str(encoded);
                if selected {
                    push_text_run(
                        &mut runs,
                        encoded,
                        theme::ESPRESSO,
                        Some(theme::BRASS_LIGHT),
                    );
                } else {
                    push_text_run(&mut runs, encoded, theme::INK, None);
                }
            }
        }
        let text_runs = runs
            .into_iter()
            .map(|(len, color, background)| styled_run(len, color, background))
            .collect::<Vec<_>>();
        StyledText::new(text).with_runs(text_runs)
    }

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
        let look = self.look();
        let handle = self.focus_handle_for(&field.focus_key(), cx);
        let styled = self.field_styled_text(field, value, active, placeholder, masked);
        let aria_value = if masked && !value.is_empty() {
            "Saved secret".to_owned()
        } else if value.is_empty() {
            placeholder.to_owned()
        } else {
            value.to_owned()
        };
        div()
            .id(SharedString::from(format!("field-{}", field.key())))
            .track_focus(&handle)
            .tab_stop(true)
            .role(Role::TextInput)
            .aria_label(field.label())
            .aria_value(aria_value)
            .focus_visible(|style: StyleRefinement| {
                style
                    .border_color(theme::focus_border())
                    .shadow(theme::focus_ring())
            })
            .w_full()
            .min_h(px(min_height))
            .px_3()
            .py(px(7.0))
            .rounded(px(10.0))
            .bg(look.field_fill())
            .border_1()
            .border_color(if active {
                theme::focus_border()
            } else {
                theme::ghost_border()
            })
            .shadow(look.field_shadow(active))
            .text_size(px(13.0))
            .text_color(rgb(theme::INK))
            .cursor_text()
            .child(styled)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus_field_now(field, window, cx);
            }))
    }

    /// The "Chat" button in a screen header; toggles the docked panel.
    pub(super) fn chat_toggle_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let label = if self.panel_open { "Hide chat" } else { "Chat" };
        let handle = self.focus_handle_for(id, cx);
        widgets::chrome_button(id, label, self.look())
            .control_focus(&handle, format!("{label} panel (Ctrl+B)"), Role::Button)
            .aria_expanded(self.panel_open)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_panel(cx);
            }))
    }

    pub(super) fn toggle_panel(&mut self, cx: &mut Context<Self>) {
        self.panel_open = !self.panel_open;
        self.panel_open_changed(cx);
    }

    pub(super) fn panel_open_changed(&mut self, cx: &mut Context<Self>) {
        if self.panel_open {
            if self.panel.conversation.is_some() {
                self.focus_after_render(&Field::ChatComposer.focus_key());
            } else {
                self.focus_after_render("panel-new-conversation");
            }
        } else {
            self.active_field = None;
            self.editor = None;
            self.focus_after_render(self.default_focus_key());
        }
        cx.notify();
    }

    /// A screen title row: title, subtitle and a "Chat" toggle.
    pub(super) fn screen_header(
        &self,
        title: &str,
        subtitle: &str,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let look = self.look();
        widgets::top_bar(look)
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
                    .child(widgets::chrome_title(title))
                    .child(widgets::chrome_meta(subtitle)),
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
        let look = self.look();
        let id = SharedString::from(format!("nav-{label}"));
        let collapsed = self.nav_collapsed;
        let handle = self.focus_handle_for(&format!("nav-{label}"), cx);
        let item = div()
            .id(id)
            .track_focus(&handle)
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(format!("{label} screen"))
            .aria_selected(selected)
            .focus_visible(|style: StyleRefinement| {
                style
                    .border_color(theme::ink(theme::BRASS_LIGHT))
                    .shadow(theme::focus_ring())
            })
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py(px(10.0))
            .rounded(px(22.0))
            .cursor_pointer()
            .border_1()
            .border_color(if selected {
                theme::ink(theme::BRASS_LIGHT)
            } else {
                look.chrome_border_soft()
            })
            .bg(if selected {
                look.chrome_selected_fill()
            } else {
                look.chrome_wash()
            })
            .when(selected, |this| this.shadow(theme::chip_selected_shadow()))
            .when(!selected, |this| {
                this.hover(move |style| {
                    style
                        .bg(look.chrome_fill_hover())
                        .border_color(rgb(theme::BRASS))
                })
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
                        theme::opaque(theme::ESPRESSO)
                    } else {
                        look.chrome_button_fill()
                    })
                    .text_color(if selected {
                        rgb(theme::BRASS_LIGHT)
                    } else {
                        rgb(theme::CREAM)
                    })
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(glyph.to_owned()),
            )
            .when(!collapsed, |this| {
                this.child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(if selected {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(if selected {
                            rgb(theme::ESPRESSO)
                        } else {
                            rgb(theme::CREAM)
                        })
                        .child(label.to_owned()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.go_to(screen, cx);
                cx.notify();
            }));
        if collapsed {
            item.justify_center()
        } else {
            item
        }
    }

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_provider = self.current_provider();
        let model = self.provider_model(&active_provider);
        let label = util::provider_label(&active_provider);
        let look = self.look();
        let collapsed = self.nav_collapsed;
        let has_key = self.settings.has_api_key(&active_provider).unwrap_or(false);
        let readiness = util::provider_readiness(&active_provider, has_key);
        let readiness_line = match readiness {
            util::ProviderReadiness::Ready => "Ready".to_owned(),
            util::ProviderReadiness::NeedsKey => "Needs API key — Set up".to_owned(),
            util::ProviderReadiness::Unsupported => "Not available for chat".to_owned(),
        };
        let provider_handle = self.focus_handle_for("nav-provider", cx);
        let collapse_handle = self.focus_handle_for("nav-collapse", cx);
        let help_handle = self.focus_handle_for("nav-help", cx);
        let mut rail = div()
            .id("nav-rail")
            .w(px(if collapsed { 76.0 } else { 248.0 }))
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(look.chrome_fill())
            .border_r_1()
            .border_color(look.chrome_border())
            .shadow(look.chrome_shadow())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .px_2()
                    .pt_2()
                    .pb_3()
                    .when(!collapsed, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(22.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::CREAM))
                                        .child("Lecturo"),
                                )
                                .child(widgets::chrome_meta("Read · Excerpt · Ask")),
                        )
                    })
                    .when(collapsed, |this| {
                        this.child(
                            div()
                                .text_size(px(18.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(theme::CREAM))
                                .child("L"),
                        )
                    })
                    .child(
                        widgets::chrome_button(
                            "nav-collapse",
                            if collapsed { "›" } else { "‹" },
                            look,
                        )
                        .control_focus(
                            &collapse_handle,
                            if collapsed {
                                "Expand navigation rail"
                            } else {
                                "Collapse navigation rail"
                            },
                            Role::Button,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.nav_collapsed = !this.nav_collapsed;
                            cx.notify();
                        })),
                    ),
            )
            .child(div().w_full().h(px(1.0)).bg(look.chrome_border_soft()))
            .child(self.nav_item(cx, Screen::Library, "Library", "L"))
            .when(self.selected_doc.is_some(), |this| {
                this.child(self.nav_item(cx, Screen::Reader, "Reader", "R"))
            })
            .child(self.nav_item(cx, Screen::Chats, "Chats", "C"))
            .child(self.nav_item(cx, Screen::Settings, "Settings", "S"))
            .child(self.nav_item(cx, Screen::Skills, "Skills", "K"))
            .child(div().flex_1());
        if !collapsed {
            rail = rail.child(
                div()
                    .id("nav-provider")
                    .track_focus(&provider_handle)
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label(format!(
                        "Chat provider: {label} — {readiness_line}. Open provider settings."
                    ))
                    .focus_visible(|style: StyleRefinement| {
                        style
                            .border_color(theme::ink(theme::BRASS_LIGHT))
                            .shadow(theme::focus_ring())
                    })
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(16.0))
                    .bg(look.chrome_fill_soft())
                    .border_1()
                    .border_color(match readiness {
                        util::ProviderReadiness::Ready => look.chrome_border_soft(),
                        _ => rgb(theme::BRASS_LIGHT).into(),
                    })
                    .cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(look.chrome_fill_hover())
                            .border_color(rgb(theme::BRASS_LIGHT))
                    })
                    .child(widgets::chrome_eyebrow("CHAT PROVIDER"))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(theme::CREAM))
                            .child(label),
                    )
                    .child(widgets::chrome_meta(model))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(match readiness {
                                util::ProviderReadiness::Ready => rgb(theme::CREAM_MUTED),
                                _ => rgb(theme::BRASS_LIGHT),
                            })
                            .child(readiness_line),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_to(Screen::Settings, cx);
                    })),
            );
        }
        rail.child(
            widgets::chrome_button("nav-help", "Help · F1", look)
                .control_focus(
                    &help_handle,
                    "Help, shortcuts and glossary (F1)",
                    Role::Button,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_help(cx);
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
            .min_h(px(0.0));
        container = match self.screen {
            Screen::Library => container.child(self.render_library(cx)),
            Screen::Reader => container.child(self.render_reader(cx)),
            Screen::Chats => container.child(self.render_chats(cx)),
            Screen::Settings => container.child(self.render_settings(cx)),
            Screen::Skills => container.child(self.render_skills(cx)),
        };
        container
    }

    /// The anchored, persistent notice region above the window edge. Errors
    /// stay until dismissed; successes dismiss themselves after a few seconds.
    fn render_status_bar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let text = self
            .toast
            .as_ref()
            .map(|toast| toast.text.clone())
            .unwrap_or_else(|| self.status.clone());
        if text.trim().is_empty() {
            return div().hidden().into_any_element();
        }
        let look = self.look();
        let error = self
            .toast
            .as_ref()
            .map(|toast| toast.error)
            .unwrap_or_else(|| util::looks_like_error(&self.status));
        let has_detail = self
            .toast
            .as_ref()
            .is_some_and(|toast| toast.detail.is_some());
        let detail_open = self.toast.as_ref().is_some_and(|toast| toast.detail_open);
        let detail = self
            .toast
            .as_ref()
            .filter(|_| detail_open)
            .and_then(|toast| toast.detail.clone());
        let close_handle = self.focus_handle_for("toast-close", cx);
        let details_handle = self.focus_handle_for("toast-details", cx);
        let mut region = div()
            .id("notice-region")
            .role(Role::Alert)
            .aria_label(text.clone())
            .flex()
            .flex_col()
            .gap_1()
            .px_4()
            .py(px(7.0))
            .bg(look.chrome_fill())
            .border_t_2()
            .border_color(if error {
                rgb(theme::ERROR_CRIMSON).into()
            } else {
                look.chrome_border()
            })
            .text_color(rgb(theme::CREAM))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(text),
                    )
                    .when(has_detail, |this| {
                        this.child(
                            widgets::chrome_button("toast-details", "Details", look)
                                .control_focus(
                                    &details_handle,
                                    if detail_open {
                                        "Hide error details"
                                    } else {
                                        "Show error details"
                                    },
                                    Role::Button,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(toast) = this.toast.as_mut() {
                                        toast.detail_open = !toast.detail_open;
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        widgets::chrome_button("toast-close", "Dismiss", look)
                            .control_focus(&close_handle, "Dismiss notice", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dismiss_toast(cx);
                            })),
                    ),
            );
        if let Some(detail) = detail {
            region = region.child(
                div()
                    .font_family(theme::MONO_FONT)
                    .text_size(px(11.0))
                    .text_color(rgb(theme::CREAM_MUTED))
                    .child(detail),
            );
        }
        region.into_any_element()
    }

    /// Re-reads a canonical field value when it changed outside the editor
    /// (save/clear/reset), so the visible caret never edits stale text.
    fn sync_active_editor_text(&mut self) {
        let Some(field) = self.active_field else {
            return;
        };
        let canonical = self.field_text(field).unwrap_or_default().to_owned();
        let stale = self
            .editor
            .as_ref()
            .is_none_or(|bound| bound.field != field || bound.editor.text() != canonical);
        if stale {
            self.reload_editor_from_field();
        }
    }

    fn window_title_text(&self) -> String {
        let base = match self.screen {
            Screen::Library => "Library".to_owned(),
            Screen::Reader => self
                .selected_doc
                .as_ref()
                .map(|document| document.title.clone())
                .unwrap_or_else(|| "Reader".to_owned()),
            Screen::Chats => "Chats".to_owned(),
            Screen::Settings => "Settings".to_owned(),
            Screen::Skills => "Skills".to_owned(),
        };
        if self.screen == Screen::Settings && self.settings_dirty() {
            format!("Lecturo — {base} • Unsaved changes")
        } else {
            format!("Lecturo — {base}")
        }
    }

    fn update_window_title(&self, window: &mut Window) {
        let title = self.window_title_text();
        let mut cached = self.window_title.borrow_mut();
        if *cached != title {
            window.set_window_title(&title);
            *cached = title;
        }
    }

    fn render_confirm_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(confirm) = self.confirm.as_ref() else {
            return div().hidden().into_any_element();
        };
        let title = confirm.title.clone();
        let body = confirm.body.clone();
        let confirm_label = confirm.confirm_label.clone();
        let look = self.look();
        let cancel_handle = self.focus_handle_for("confirm-cancel", cx);
        let accept_handle = self.focus_handle_for("confirm-accept", cx);
        div()
            .id("confirm-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(rgba(0x0C06_03B8))
            .child(
                widgets::overlay_card(look)
                    .id("confirm-dialog")
                    .role(Role::Dialog)
                    .aria_label(title.clone())
                    .w(px(520.0))
                    .max_w(relative(0.92))
                    .gap_3()
                    .p_5()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ON_SURFACE))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(relative(1.45))
                            .text_color(rgb(theme::ON_SURFACE_VARIANT))
                            .child(body),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                widgets::ghost_button("confirm-cancel", "Cancel")
                                    .control_focus(&cancel_handle, "Cancel", Role::Button)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_confirm(cx);
                                    })),
                            )
                            .child(
                                widgets::danger_button("confirm-accept", confirm_label)
                                    .control_focus(&accept_handle, "Confirm", Role::Button)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_current(window, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_help_overlay(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let look = self.look();
        let close_handle = self.focus_handle_for("help-close", cx);
        let shortcuts: [(&str, &str); 15] = [
            (
                "Ctrl+1 … Ctrl+5",
                "Go to Library, Reader, Chats, Settings, Skills",
            ),
            ("Ctrl+B", "Show or hide the chat panel"),
            ("Ctrl+F", "Search the current screen or document"),
            ("Ctrl+G", "Jump to a PDF page"),
            (
                "Ctrl+Plus / Minus / 0",
                "Zoom the PDF in, out, or back to fit-width",
            ),
            (
                "PageUp / PageDown / Space",
                "Turn pages or chapters in the reader",
            ),
            ("Ctrl+C", "Copy selected field text or the reader excerpt"),
            (
                "Ctrl+A / X / V / Z",
                "Select all, cut, paste, undo in fields",
            ),
            ("Tab / Shift+Tab", "Move focus between controls"),
            ("Enter / Space", "Activate the focused control"),
            ("Esc", "Cancel editing, close a dialog, or go back"),
            ("Alt+Left", "Go back"),
            ("F1 or Ctrl+/", "Open this help"),
            ("Ctrl+Enter", "Send from the composer (Enter also sends)"),
            ("Shift+Enter", "Add a line in the composer or prompt body"),
        ];
        let glossary: [(&str, &str); 6] = [
            (
                "Draft",
                "An unsent conversation tied to an excerpt, screenshot, or saved prompt.",
            ),
            (
                "Conversation",
                "A draft after its first reply; its frozen excerpt stays attached.",
            ),
            (
                "Excerpt",
                "Selected PDF words, an EPUB passage, or a cropped screenshot.",
            ),
            (
                "Compact",
                "Folds earlier turns into a summary when the context budget fills.",
            ),
            (
                "Context budget",
                "How much conversation text fits in the model's context window.",
            ),
            (
                "Skills",
                "Installable document-level instructions you can run on the open book.",
            ),
        ];
        let mut card = widgets::overlay_card(look)
            .id("help-dialog")
            .role(Role::Dialog)
            .aria_label("Help, keyboard shortcuts and glossary")
            .w(px(680.0))
            .max_w(relative(0.94))
            .max_h(relative(0.88))
            .overflow_y_scroll()
            .gap_3()
            .p_5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(19.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ON_SURFACE))
                            .child("How Lecturo works"),
                    )
                    .child(
                        widgets::ghost_button("help-close", "Close")
                            .control_focus(&close_handle, "Close help", Role::Button)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.help_open = false;
                                this.focus_after_render(this.default_focus_key());
                                cx.notify();
                            })),
                    ),
            )
            .child(widgets::eyebrow("GLOSSARY"));
        for (term, definition) in glossary {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::ON_SURFACE))
                            .child(term),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(relative(1.4))
                            .text_color(rgb(theme::ON_SURFACE_VARIANT))
                            .child(definition),
                    ),
            );
        }
        card = card.child(widgets::eyebrow("KEYBOARD SHORTCUTS"));
        for (keys, action) in shortcuts {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .w(px(190.0))
                            .font_family(theme::MONO_FONT)
                            .text_size(px(11.5))
                            .text_color(rgb(theme::ON_PRIMARY_CONTAINER))
                            .child(keys),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::ON_SURFACE_VARIANT))
                            .child(action),
                    ),
            );
        }
        div()
            .id("help-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(rgba(0x0C06_03B8))
            .child(card)
            .into_any_element()
    }
}

impl Render for DesktopApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_field_focus(window);
        self.sync_active_editor_text();
        self.sync_reader_measurement(cx);
        self.schedule_pending_focus(window, cx);
        self.update_window_title(window);
        let look = self.look();
        let mut root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .font_family(theme::UI_FONT)
            .bg(rgb(theme::BACKDROP_BASE))
            .text_color(rgb(theme::ON_SURFACE))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop(cx.listener(Self::on_drop_paths))
            .child(backdrop::render_backdrop(look))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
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
                    .child(self.render_status_bar(cx)),
            );
        if self.confirm.is_some() {
            root = root.child(self.render_confirm_modal(cx));
        }
        if self.help_open {
            root = root.child(self.render_help_overlay(cx));
        }
        root
    }
}

/// Parses stored window geometry (`x,y,w,h`) from the settings table.
pub(super) fn parse_window_geometry(raw: Option<String>) -> Option<(f32, f32, f32, f32)> {
    let raw = raw?;
    let parts: Vec<f32> = raw
        .split(',')
        .map(|part| part.trim().parse::<f32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if parts.len() != 4 || parts[2] <= 0.0 || parts[3] <= 0.0 {
        return None;
    }
    Some((parts[0], parts[1], parts[2], parts[3]))
}

/// Chooses the initial window bounds: remembered geometry clamped into the
/// primary display's work area, or a centred default clamped the same way.
pub(super) fn initial_window_bounds(
    cx: &App,
    stored: Option<(f32, f32, f32, f32)>,
) -> Bounds<Pixels> {
    let Some(display) = cx.primary_display() else {
        return Bounds::centered(
            None,
            size(px(DEFAULT_WINDOW_SIZE.0), px(DEFAULT_WINDOW_SIZE.1)),
            cx,
        );
    };
    let work_bounds = display.visible_bounds();
    let (wx, wy, ww, wh) = (
        work_bounds.origin.x.as_f32(),
        work_bounds.origin.y.as_f32(),
        work_bounds.size.width.as_f32(),
        work_bounds.size.height.as_f32(),
    );
    let desired = stored.unwrap_or_else(|| {
        (
            wx + ((ww - DEFAULT_WINDOW_SIZE.0) / 2.0).max(0.0),
            wy + ((wh - DEFAULT_WINDOW_SIZE.1) / 2.0).max(0.0),
            DEFAULT_WINDOW_SIZE.0,
            DEFAULT_WINDOW_SIZE.1,
        )
    });
    let (x, y, width, height) =
        util::clamp_window_bounds(desired, (wx, wy, ww, wh), MIN_WINDOW_SIZE);
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

/// The window minimum size, shrunk when the display's work area itself is
/// smaller than the preferred minimum.
pub(super) fn minimum_window_size(cx: &App) -> (f32, f32) {
    match cx.primary_display() {
        Some(display) => {
            let bounds = display.visible_bounds();
            (
                MIN_WINDOW_SIZE.0.min(bounds.size.width.as_f32()),
                MIN_WINDOW_SIZE.1.min(bounds.size.height.as_f32()),
            )
        }
        None => MIN_WINDOW_SIZE,
    }
}

/// Opens the GPUI window. Configuration comes from the environment, CLI and
/// the app's own SQLite settings (edited in Settings).
pub fn run() -> Result<()> {
    let services = init_services()?;
    let stored_geometry = parse_window_geometry(
        services
            .settings
            .raw_setting(SETTING_WINDOW_GEOMETRY)
            .ok()
            .flatten(),
    );
    application().run(move |cx: &mut App| {
        theme::load_fonts(cx);
        let bounds = initial_window_bounds(cx, stored_geometry);
        let min_size = minimum_window_size(cx);
        let services_slot = Rc::new(RefCell::new(Some(services)));
        let services_for_window = Rc::clone(&services_slot);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Lecturo".into()),
                    ..Default::default()
                }),
                app_id: Some("lecturo".into()),
                window_min_size: Some(size(px(min_size.0), px(min_size.1))),
                icon: Some(theme::app_icon()),
                ..Default::default()
            },
            move |window, cx| {
                let services = services_for_window
                    .borrow_mut()
                    .take()
                    .expect("services are available once");
                let app = cx.new(|cx| DesktopApp::new(cx, services));
                app.update(cx, |app, _cx| {
                    app.focus_after_render(app.default_focus_key());
                });
                let weak = app.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    weak.update(cx, |app, cx| {
                        if app.settings_dirty() {
                            if app.confirm.is_none() {
                                app.ask_confirm(
                                    "Discard unsaved settings?",
                                    "Your changes in Settings haven't been saved. Closing now discards them.",
                                    "Discard and close",
                                    ConfirmAction::CloseWindow,
                                    cx,
                                );
                            }
                            return false;
                        }
                        app.save_window_geometry(window);
                        true
                    })
                    .unwrap_or(true)
                });
                app.update(cx, |app, cx| {
                    app.bounds_subscription = Some(cx.observe_window_bounds(
                        window,
                        |app, window, _cx| {
                            // Geometry is persisted on resize/move so the next launch
                            // reopens the same clamped size and position.
                            app.save_window_geometry(window);
                        },
                    ));
                });
                app
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_geometry_parses_only_complete_positive_rectangles() {
        assert_eq!(
            parse_window_geometry(Some("10,20,1280,720".to_owned())),
            Some((10.0, 20.0, 1280.0, 720.0))
        );
        assert_eq!(parse_window_geometry(Some("10,20".to_owned())), None);
        assert_eq!(parse_window_geometry(Some("10,20,0,720".to_owned())), None);
        assert_eq!(parse_window_geometry(Some("a,b,c,d".to_owned())), None);
        assert_eq!(parse_window_geometry(None), None);
    }
}
