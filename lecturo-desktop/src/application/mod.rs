//! Use cases over the persistence, secret, and provider ports.

pub mod catalog;
pub mod chat;
pub mod library;
pub mod prompts;
pub mod settings;
pub mod skills;

pub use catalog::CatalogService;
pub use chat::{ChatService, CompactOutcome, ContextUsage, SendOutcome, SUMMARIZE_INSTRUCTION};
pub use library::LibraryService;
pub use prompts::{PromptsService, EMPTY_PROMPT, PROMPT_CAP_REACHED};
pub use settings::SettingsService;
pub use skills::{
    parse_catalog, parse_catalog_entry, render_skill, HttpSkillCatalog, SkillService,
};
