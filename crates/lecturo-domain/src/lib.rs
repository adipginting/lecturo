//! Pure Lecturo domain rules shared by the relay and future desktop client.
//!
//! This crate deliberately has no HTTP, database, or UI dependencies. Every
//! module encodes a rule pinned by a fixture in `spec/fixtures/`, and the
//! fixture tests in `tests/fixtures.rs` keep the two in step.

pub mod context_budget;
pub mod conversation_title;
pub mod error;
pub mod import_sniffing;
pub mod message_roles;
pub mod providers;
pub mod skills;
pub mod uuidv7;
pub mod vision;

pub use context_budget::{context_budget, window_for, ModelWindow, MODEL_WINDOWS};
pub use conversation_title::{
    normalize_title, title_from_message, FROM_MESSAGE_LENGTH, MAX_LENGTH, UNTITLED,
};
pub use error::{ErrorBody, ErrorEnvelope};
pub use import_sniffing::{
    detect_format, is_epub, is_pdf, is_web_page, is_zip, sniff_header, HeaderFormat, HeaderSniff,
    ImportFormat,
};
pub use message_roles::{Message, MessageRole};
pub use providers::{
    base_url, default_provider, effective_base_url, find_provider, providers_in_order, Provider,
    DEFAULT_PROVIDER, LECTURO_PROVIDER_ID, PROVIDERS, PROVIDER_ORDER,
};
pub use skills::{parse_skill_manifest, starter_skills, SkillManifest, SkillScope, SkillTrigger};
pub use uuidv7::{new_uuid_v7, uuid_v7_from_parts, UuidV7};
pub use vision::{supports_vision, VisionOverrides};
