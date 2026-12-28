//! Ports owned by the application layer.
//!
//! Infrastructure implements them (SQLite, the OS secret store, HTTP, PDFium).
//! The domain crate knows none of them.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Utc};

use crate::models::{
    Conversation, Document, DocumentSource, Message, Prompt, ProviderConfig, RemoteSkill,
    RunStatus, Skill, SkillRun,
};

/// The document library's persistence port.
pub trait Documents: Send + Sync {
    fn insert(&self, document: &Document) -> Result<()>;
    fn list(&self) -> Result<Vec<Document>>;
    fn get(&self, id: &str) -> Result<Option<Document>>;
    fn set_locator(&self, id: &str, locator: Option<&str>, at: DateTime<Utc>) -> Result<()>;
    fn delete(&self, id: &str) -> Result<()>;
}

/// Drafts and conversations: one row in two states, told apart by `sent_at`.
pub trait Chats: Send + Sync {
    fn insert_conversation(&self, conversation: &Conversation) -> Result<()>;
    fn list_drafts(&self) -> Result<Vec<Conversation>>;
    fn list_conversations(&self) -> Result<Vec<Conversation>>;
    fn list_for_document(&self, document_id: &str) -> Result<Vec<Conversation>>;
    /// The document's newest unsent draft, if it has one.
    fn find_draft_for_document(&self, document_id: &str) -> Result<Option<Conversation>> {
        Ok(self
            .list_for_document(document_id)?
            .into_iter()
            .filter(Conversation::is_draft)
            .max_by_key(|conversation| (conversation.created_at, conversation.id.clone())))
    }
    /// The document's sent conversation engaged with most recently, if any.
    fn find_active_conversation_for_document(
        &self,
        document_id: &str,
    ) -> Result<Option<Conversation>> {
        Ok(self
            .list_for_document(document_id)?
            .into_iter()
            .filter(|conversation| !conversation.is_draft())
            .max_by_key(|conversation| (conversation.updated_at, conversation.id.clone())))
    }
    fn get_conversation(&self, id: &str) -> Result<Option<Conversation>>;
    fn rename_conversation(&self, id: &str, title: &str, at: DateTime<Utc>) -> Result<()>;
    fn mark_sent(
        &self,
        id: &str,
        title: &str,
        sent_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<()>;
    fn touch_conversation(&self, id: &str, at: DateTime<Utc>) -> Result<()>;
    fn set_conversation_provider(&self, id: &str, provider: &str, model: &str) -> Result<()>;
    /// Replaces a conversation's saved-prompt snapshot: the prompt id and the
    /// body frozen into its standing instruction (ADR: prompts are frozen).
    fn set_conversation_prompt(
        &self,
        id: &str,
        system_prompt: &str,
        prompt_id: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<()>;
    fn record_usage(&self, id: &str, prompt_tokens: Option<u32>, at: DateTime<Utc>) -> Result<()>;
    fn clear_usage(&self, id: &str) -> Result<()>;
    fn delete_conversation(&self, id: &str) -> Result<()>;
    fn insert_message(&self, message: &Message) -> Result<()>;
    fn list_messages(&self, conversation_id: &str) -> Result<Vec<Message>>;
    fn mark_superseded(&self, message_ids: &[String]) -> Result<()>;
}

/// Saved prompt templates, their own aggregate.
pub trait PromptRepository: Send + Sync {
    fn list_prompts(&self) -> Result<Vec<Prompt>>;
    fn get_prompt(&self, id: &str) -> Result<Option<Prompt>>;
    fn insert_prompt(&self, prompt: &Prompt) -> Result<()>;
    fn update_prompt(
        &self,
        id: &str,
        title: &str,
        body: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<()>;
    fn delete_prompt(&self, id: &str) -> Result<()>;
}

/// Installed skills and their runs.
pub trait SkillRepository: Send + Sync {
    fn list_skills(&self) -> Result<Vec<Skill>>;
    /// Look up an installed skill by its marketplace `skill_id`.
    fn get_skill(&self, skill_id: &str) -> Result<Option<Skill>>;
    fn install_skill(&self, skill: &RemoteSkill) -> Result<()>;
    fn uninstall_skill(&self, skill_id: &str) -> Result<()>;
    fn set_skill_enabled(&self, skill_id: &str, enabled: bool) -> Result<()>;
    fn insert_skill_run(&self, run: &SkillRun) -> Result<()>;
    fn complete_skill_run(
        &self,
        run_id: &str,
        status: RunStatus,
        result: &str,
        error: &str,
    ) -> Result<()>;
    fn list_skill_runs(&self, document_id: Option<&str>) -> Result<Vec<SkillRun>>;
}

/// Where each downloaded document came from (provenance).
pub trait ProvenanceRepository: Send + Sync {
    fn add_provenance(
        &self,
        document_id: &str,
        source: &str,
        remote_id: &str,
        url: &str,
        title: &str,
    ) -> Result<String>;
    /// Every linked remote item, as `"source\u{1f}remote_id"`.
    fn provenance_keys(&self) -> Result<HashSet<String>>;
    /// The local document a remote item was downloaded into, if any.
    fn find_provenance_document(&self, source: &str, remote_id: &str) -> Result<Option<String>>;
    /// Provenance rows, optionally only those for one document.
    fn list_provenance(&self, document_id: Option<&str>) -> Result<Vec<DocumentSource>>;
}

/// The skills marketplace port. A fake can stand in for tests.
pub trait SkillCatalog: Send + Sync {
    fn fetch(&self, marketplace_url: &str) -> Result<Vec<RemoteSkill>>;
}

/// Non-secret settings and provider configuration.
pub trait SettingsStore: Send + Sync {
    fn get_setting(&self, key: &str) -> Result<Option<String>>;
    fn set_setting(&self, key: &str, value: &str) -> Result<()>;
    /// Every catalogue provider in canonical order, with stored values layered
    /// over the catalogue defaults.
    fn list_provider_configs(&self) -> Result<Vec<ProviderConfig>>;
    fn get_provider_config(&self, provider: &str) -> Result<Option<ProviderConfig>>;
    fn save_provider_config(
        &self,
        config: &ProviderConfig,
        credential_updated_at: Option<DateTime<Utc>>,
    ) -> Result<()>;
}

/// The OS secret store port. Keys are non-secret names such as
/// `openai-api-key`; values are provider API keys.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
    /// A short human-readable backend name, for Settings.
    fn backend(&self) -> &'static str;
    /// Non-null when the store is a session-only fallback.
    fn warning(&self) -> Option<String> {
        None
    }
}

/// One turn handed to a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTurn {
    pub role: lecturo_domain::MessageRole,
    pub text: String,
    pub is_summary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub system_prompt: String,
    pub history: Vec<ChatTurn>,
    pub image_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatReply {
    pub text: String,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
}

/// The provider port: speaks wire formats and nothing about drafts or naming.
pub trait ChatClient: Send + Sync {
    fn complete(&self, request: &ChatRequest) -> Result<ChatReply>;
}
