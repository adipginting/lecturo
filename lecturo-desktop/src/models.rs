//! Records the desktop slice stores and shows.
//!
//! The shared vocabulary and rules live in `lecturo-domain` (message roles,
//! titles, context budget, provider catalogue, vision, import sniffing, UUIDv7).
//! These types only add the desktop's persistence shape.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, Utc};
use lecturo_domain::{find_provider, new_uuid_v7, providers_in_order, MessageRole, Provider};

/// The format of a document on disk (not its render mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFormat {
    Pdf,
    Epub,
}

impl DocumentFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Epub => "epub",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "epub" => Some(Self::Epub),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        self.as_str()
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Epub => "EPUB",
        }
    }
}

/// A document owned by the library (the file is copied into the data dir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub format: DocumentFormat,
    /// File name inside the library's `documents/` directory.
    pub file_name: String,
    /// Opaque reading position: a 1-based PDF page, or an EPUB chapter locator.
    pub last_locator: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// A draft or a conversation. A draft is a conversation with no `sent_at`.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub document_id: Option<String>,
    pub title: String,
    /// The frozen excerpt text (empty for an image-only excerpt).
    pub excerpt_text: String,
    pub locator: String,
    /// The frozen screenshot/crop that this conversation is about.
    pub context_image_path: Option<String>,
    pub provider: String,
    pub model: String,
    pub system_prompt: String,
    /// The saved prompt chosen when this conversation was drafted, if any.
    /// Its body is snapshotted into `system_prompt` at draft time.
    pub prompt_id: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
    pub last_prompt_tokens: Option<u32>,
    pub last_call_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Conversation {
    pub fn is_draft(&self) -> bool {
        self.sent_at.is_none()
    }

    /// A newly captured excerpt is a draft: no `sent_at` until the first reply.
    #[allow(clippy::too_many_arguments)]
    pub fn draft(
        document_id: Option<&str>,
        excerpt_text: Option<&str>,
        locator: &str,
        image_path: Option<&str>,
        provider: &str,
        model: &str,
        system_prompt: &str,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: new_uuid_v7().to_string(),
            document_id: document_id.map(str::to_owned),
            title: lecturo_domain::UNTITLED.to_owned(),
            excerpt_text: excerpt_text.unwrap_or_default().to_owned(),
            locator: locator.to_owned(),
            context_image_path: image_path.map(str::to_owned),
            provider: provider.to_owned(),
            model: model.to_owned(),
            system_prompt: system_prompt.to_owned(),
            prompt_id: None,
            sent_at: None,
            last_prompt_tokens: None,
            last_call_at: None,
            created_at: at,
            updated_at: at,
        }
    }

    pub fn has_image(&self) -> bool {
        self.context_image_path
            .as_deref()
            .is_some_and(|path| !path.trim().is_empty())
    }

    pub fn with_prompt_id(mut self, prompt_id: Option<&str>) -> Self {
        self.prompt_id = prompt_id.map(str::to_owned);
        self
    }
}

/// One stored turn. A compaction summary is an assistant message with
/// `is_summary = true`; the shared crate's fixture pins that representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub role: MessageRole,
    pub text: String,
    pub is_summary: bool,
    pub superseded: bool,
    pub image_path: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Message {
    pub fn user(conversation_id: &str, text: &str, at: DateTime<Utc>) -> Self {
        Self::new(conversation_id, MessageRole::User, text, false, at)
    }

    pub fn assistant(conversation_id: &str, text: &str, at: DateTime<Utc>) -> Self {
        Self::new(conversation_id, MessageRole::Assistant, text, false, at)
    }

    /// A compaction summary uses the shared fixture's flag representation:
    /// role assistant, `is_summary` true, `superseded` false.
    pub fn summary(conversation_id: &str, text: &str, at: DateTime<Utc>) -> Self {
        let flags = lecturo_domain::Message::compact_summary();
        Self {
            id: new_uuid_v7().to_string(),
            conversation_id: conversation_id.to_owned(),
            role: flags.role,
            text: text.to_owned(),
            is_summary: flags.is_summary,
            superseded: flags.superseded,
            image_path: None,
            created_at: at,
        }
    }

    fn new(
        conversation_id: &str,
        role: MessageRole,
        text: &str,
        is_summary: bool,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: new_uuid_v7().to_string(),
            conversation_id: conversation_id.to_owned(),
            role,
            text: text.to_owned(),
            is_summary,
            superseded: false,
            image_path: None,
            created_at: at,
        }
    }

    /// The shared crate's active rule: superseded turns are never sent again.
    pub fn is_active(&self) -> bool {
        lecturo_domain::Message {
            role: self.role,
            is_summary: self.is_summary,
            superseded: self.superseded,
        }
        .is_active()
    }

    /// The role a provider is told about (summaries are assistant turns).
    pub fn provider_role(&self) -> &'static str {
        self.role.provider_role().as_str()
    }

    pub fn with_image_path(mut self, image_path: Option<&str>) -> Self {
        self.image_path = image_path.map(str::to_owned);
        self
    }
}

/// A saved prompt template: written once, named, and picked per conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The most saved prompt templates a local library may hold (matches the C# app
/// and the web server's `MAX_PROMPTS`).
pub const MAX_PROMPTS: usize = 12;

/// Whether a marketplace price string marks a paid skill. Empty and `"free"`
/// mean free; anything else is paid (matching the C# and web clients).
pub fn is_paid_price(price: Option<&str>) -> bool {
    matches!(price.map(str::trim), Some(price) if !price.is_empty() && price != "free")
}

/// One entry in the skills marketplace, as fetched from its JSON catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSkill {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub author: Option<String>,
    pub version: String,
    pub scope: String,
    pub trigger: String,
    pub template: String,
    pub price: Option<String>,
}

impl RemoteSkill {
    pub fn is_paid(&self) -> bool {
        is_paid_price(self.price.as_deref())
    }

    /// `author · version`, omitting whichever is absent.
    pub fn meta(&self) -> String {
        [self.author.as_deref(), Some(self.version.as_str())]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn from_manifest(manifest: lecturo_domain::SkillManifest) -> Self {
        Self {
            skill_id: manifest.id,
            name: manifest.name,
            description: manifest.description,
            author: manifest.author,
            version: manifest.version,
            scope: manifest.scope.as_str().to_owned(),
            trigger: manifest.trigger.as_str().to_owned(),
            template: manifest.template,
            price: manifest.price,
        }
    }
}

/// An installed skill: the marketplace entry plus local enable state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub id: String,
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub scope: String,
    pub trigger: String,
    pub template: String,
    pub price: String,
    pub enabled: bool,
    pub installed_at: DateTime<Utc>,
}

impl Skill {
    pub fn is_paid(&self) -> bool {
        is_paid_price(Some(&self.price))
    }

    /// Alias for `template`, matching the C# model's `Prompt` field name.
    pub fn prompt(&self) -> &str {
        &self.template
    }

    pub fn from_remote(remote: &RemoteSkill, id: &str, installed_at: DateTime<Utc>) -> Self {
        Self {
            id: id.to_owned(),
            skill_id: remote.skill_id.clone(),
            name: remote.name.clone(),
            description: remote.description.clone(),
            author: remote.author.clone().unwrap_or_default(),
            version: remote.version.clone(),
            scope: remote.scope.clone(),
            trigger: remote.trigger.clone(),
            template: remote.template.clone(),
            price: remote.price.clone().unwrap_or_default(),
            enabled: true,
            installed_at,
        }
    }
}

/// How a skill run ended, or that it has not ended yet.
///
/// Stored values are `"running"`, `"done"` and `"failed"`; rows written before
/// the `"failed"` spelling existed hold `"error"`, which readers still accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    Done,
    Failed,
}

impl RunStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Done => "Done",
            Self::Failed => "Failed",
        }
    }

    /// Reads a stored status; the legacy `"error"` spelling is a failure.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "running" => Some(Self::Running),
            "done" => Some(Self::Done),
            "failed" | "error" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// One application of an installed skill to a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRun {
    pub id: String,
    pub skill_id: String,
    pub skill_name: String,
    pub document_id: Option<String>,
    pub status: RunStatus,
    pub result: String,
    pub error: String,
    pub created_at: DateTime<Utc>,
}

/// The record that a document was downloaded and from which remote item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSource {
    pub id: String,
    pub document_id: String,
    pub source: String,
    pub remote_id: String,
    pub url: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
}

/// Shared vocabulary alias: provenance rows are document sources.
pub type Provenance = DocumentSource;

/// The identity of a remote item, as a remote list recognises it.
pub fn provenance_key(source: &str, remote_id: &str) -> String {
    format!("{source}\u{1f}{remote_id}")
}

/// Per-provider, non-secret configuration. The API key lives in the OS secret store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    /// A positive budget the reader typed wins outright; `None` asks the model.
    pub context_budget: Option<i64>,
}

impl ProviderConfig {
    pub fn defaults(provider: &str) -> Self {
        match find_provider(provider) {
            Some(info) => Self::from_provider(info),
            None => Self {
                provider: provider.to_owned(),
                base_url: String::new(),
                model: String::new(),
                context_budget: None,
            },
        }
    }

    pub fn from_provider(provider: &Provider) -> Self {
        Self {
            provider: provider.id.to_owned(),
            base_url: provider.default_base_url.unwrap_or_default().to_owned(),
            model: provider.default_model.to_owned(),
            context_budget: None,
        }
    }

    /// The base URL actually called: a stored value wins, otherwise the catalogue.
    pub fn effective_base_url(&self) -> String {
        if !self.base_url.trim().is_empty() {
            self.base_url.clone()
        } else {
            find_provider(&self.provider)
                .and_then(|provider| provider.default_base_url)
                .unwrap_or_default()
                .to_owned()
        }
    }

    pub fn effective_model(&self) -> String {
        if !self.model.trim().is_empty() {
            self.model.clone()
        } else {
            find_provider(&self.provider)
                .map(|provider| provider.default_model)
                .unwrap_or_default()
                .to_owned()
        }
    }
}

/// Provider ids in the canonical picker order pinned by `spec/fixtures/providers.json`.
pub fn provider_ids_in_order() -> Vec<&'static str> {
    providers_in_order()
        .into_iter()
        .map(|provider| provider.id)
        .collect()
}

pub const SETTING_ACTIVE_PROVIDER: &str = "active_provider";
pub const SETTING_CONTEXT_THRESHOLD: &str = "context_threshold";
pub const SETTING_DEVICE_ID: &str = "device_id";
pub const SETTING_VISION_OVERRIDES: &str = "vision_overrides";
pub const SETTING_TYPESET_FORMULAS: &str = "typeset_formulas";
pub const SETTING_GLASS_EFFECTS: &str = "glass_effects";
pub const SETTING_CALIBRE_URL: &str = "calibre_url";
pub const SETTING_CALIBRE_USERNAME: &str = "calibre_username";
pub const SETTING_ZOTERO_USER_ID: &str = "zotero_user_id";
pub const SETTING_ZOTERO_BASE_URL: &str = "zotero_base_url";
pub const SETTING_MARKETPLACE_URL: &str = "marketplace_url";
pub const DEFAULT_ZOTERO_BASE_URL: &str = "https://api.zotero.org";
pub const SECRET_CALIBRE_PASSWORD: &str = "calibre-password";
pub const SECRET_ZOTERO_API_KEY: &str = "zotero-api-key";

/// Non-secret settings plus the resolved provider catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings {
    pub active_provider: String,
    pub context_threshold: Option<i64>,
    pub device_id: String,
    pub vision_overrides: HashMap<String, bool>,
    /// Whether replies carrying TeX are typeset by the bundled KaTeX.
    pub typeset_formulas: bool,
    /// Whether the Antiquarian Glass surfaces are translucent. `false` is the
    /// persisted Reduce transparency preference (solid chrome and parchment).
    pub glass_effects: bool,
    pub calibre_url: Option<String>,
    pub calibre_username: Option<String>,
    pub zotero_user_id: Option<String>,
    pub zotero_base_url: String,
    pub marketplace_url: Option<String>,
    pub providers: Vec<ProviderConfig>,
}

impl AppSettings {
    pub fn empty() -> Self {
        Self {
            active_provider: lecturo_domain::DEFAULT_PROVIDER.to_owned(),
            context_threshold: None,
            device_id: String::new(),
            vision_overrides: HashMap::new(),
            typeset_formulas: true,
            glass_effects: true,
            calibre_url: None,
            calibre_username: None,
            zotero_user_id: None,
            zotero_base_url: DEFAULT_ZOTERO_BASE_URL.to_owned(),
            marketplace_url: None,
            providers: Vec::new(),
        }
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|config| config.provider == id)
    }

    pub fn active_provider_config(&self) -> Option<&ProviderConfig> {
        self.provider(&self.active_provider)
    }
}

/// RFC 3339 UTC with milliseconds, the storage format for timestamps.
pub fn format_time(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Parses the storage format, tolerating offsets and missing milliseconds.
pub fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .map(|naive| naive.and_utc())
        })
}
