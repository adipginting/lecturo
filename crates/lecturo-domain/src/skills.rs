//! Skill manifests, canonical defaults, and the starter skills.
//!
//! Pinned by `spec/fixtures/skills.json`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const REQUIRED_FIELDS: &[&str] = &["id", "name", "template"];
pub const TRIMMED_FIELDS: &[&str] = &[
    "id",
    "name",
    "description",
    "author",
    "version",
    "scope",
    "trigger",
    "template",
    "price",
];
pub const SCOPES: &[&str] = &["message", "conversation", "book"];
pub const TRIGGERS: &[&str] = &["manual", "on-save"];
pub const MANIFEST_TEMPLATE_KEY: &str = "template";
pub const STARTER_OUTCOME: &str = "insight";
pub const DEFAULT_SCOPE: &str = "book";
pub const DEFAULT_TRIGGER: &str = "manual";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillScope {
    Message,
    Conversation,
    Book,
}

impl SkillScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Conversation => "conversation",
            Self::Book => "book",
        }
    }

    /// `message` and `conversation` are accepted case-insensitively after
    /// trimming; anything else becomes `book`.
    pub fn parse(input: &str) -> Self {
        match input.trim().to_lowercase().as_str() {
            "message" => Self::Message,
            "conversation" => Self::Conversation,
            _ => Self::Book,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkillTrigger {
    Manual,
    OnSave,
}

impl SkillTrigger {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::OnSave => "on-save",
        }
    }

    /// `on-save` is accepted case-insensitively after trimming; anything else
    /// becomes `manual`.
    pub fn parse(input: &str) -> Self {
        match input.trim().to_lowercase().as_str() {
            "on-save" => Self::OnSave,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub version: String,
    pub scope: SkillScope,
    pub trigger: SkillTrigger,
    pub template: String,
    #[serde(default)]
    pub price: Option<String>,
}

fn required_trimmed(object: &serde_json::Map<String, Value>, field: &str) -> Option<String> {
    let value = object.get(field)?.as_str()?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// A present optional string field: missing or `null` is `None`, a string is
/// trimmed, and any other JSON type makes the manifest invalid.
fn optional_trimmed(
    object: &serde_json::Map<String, Value>,
    field: &str,
) -> Option<Option<String>> {
    match object.get(field) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(value)) => Some(Some(value.trim().to_owned())),
        Some(_) => None,
    }
}

/// Parse a skill manifest JSON object into its canonical form.
///
/// Required fields (`id`, `name`, `template`) must be non-blank strings after
/// trimming. All trimmed fields are trimmed; missing scope becomes `book`,
/// unknown scope becomes `book`, and missing or unknown trigger becomes
/// `manual`. Returns `None` when the input is not an object or a required
/// field is missing/blank.
pub fn parse_skill_manifest(input: &Value) -> Option<SkillManifest> {
    let object = input.as_object()?;
    let id = required_trimmed(object, "id")?;
    let name = required_trimmed(object, "name")?;
    let template = required_trimmed(object, "template")?;

    let description = optional_trimmed(object, "description")?.unwrap_or_default();
    let author = optional_trimmed(object, "author")?;
    let version = optional_trimmed(object, "version")?.unwrap_or_default();
    let scope = SkillScope::parse(&optional_trimmed(object, "scope")?.unwrap_or_default());
    let trigger = SkillTrigger::parse(&optional_trimmed(object, "trigger")?.unwrap_or_default());
    let price = optional_trimmed(object, "price")?;

    Some(SkillManifest {
        id,
        name,
        description,
        author,
        version,
        scope,
        trigger,
        template,
        price,
    })
}

fn starter(
    id: &str,
    name: &str,
    description: &str,
    scope: SkillScope,
    template: &str,
) -> SkillManifest {
    SkillManifest {
        id: id.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        author: Some("Lecturo".to_owned()),
        version: "1".to_owned(),
        scope,
        trigger: SkillTrigger::Manual,
        template: template.to_owned(),
        price: None,
    }
}

/// The starter skills every installation begins with.
pub fn starter_skills() -> Vec<SkillManifest> {
    vec![
        starter(
            "starter.summary",
            "Summarise this book",
            "A short summary of the text you are reading.",
            SkillScope::Book,
            "Summarise the following text in a few plain paragraphs. Say what it is about and what matters in it.\n\n{{book}}",
        ),
        starter(
            "starter.notes",
            "Study notes",
            "Turn the text into notes worth revising from.",
            SkillScope::Book,
            "Turn the following text into study notes: short headed sections, then bullets of the points a reader should remember. Keep the author's meaning, drop the filler.\n\n{{book}}",
        ),
        starter(
            "starter.explain",
            "Explain the passage",
            "Explain a selected passage in plain language.",
            SkillScope::Message,
            "Explain the following passage in plain language, assuming the reader is new to the subject. Then say why it matters in the text around it.\n\n{{excerpt}}",
        ),
    ]
}
