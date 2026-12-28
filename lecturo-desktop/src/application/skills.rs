//! Skills use cases: marketplace catalog fetch/parse, install/enable/delete,
//! and running a free skill against a document. A finished run becomes a sent
//! conversation and is recorded in `skill_runs` (see CONTEXT.md on the desktop
//! Skill run / mobile Insight divergence).

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use lecturo_domain::{new_uuid_v7, parse_skill_manifest, MessageRole};
use serde_json::Value;

use crate::models::{Document, RemoteSkill, RunStatus, Skill, SkillRun};
use crate::ports::{ChatTurn, SkillCatalog, SkillRepository};

use super::chat::ChatService;

/// Fetches the skills marketplace JSON over HTTP. Accepts either a
/// `{"skills":[…]}` envelope or a bare array; entries that fail the canonical
/// manifest parse are dropped.
pub struct HttpSkillCatalog {
    client: reqwest::blocking::Client,
}

impl HttpSkillCatalog {
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self { client }
    }

    pub fn fetch_url(&self, marketplace_url: &str) -> Result<Vec<RemoteSkill>> {
        let url = marketplace_url.trim();
        if url.is_empty() {
            bail!("Set the skills marketplace URL in Settings.");
        }
        let response = self
            .client
            .get(url)
            .send()
            .with_context(|| format!("fetching the skills marketplace at {url}"))?;
        let status = response.status();
        if !status.is_success() {
            bail!("The skills marketplace answered HTTP {}.", status.as_u16());
        }
        let body = response
            .text()
            .context("reading the skills marketplace response")?;
        parse_catalog(&body)
    }
}

impl Default for HttpSkillCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl SkillCatalog for HttpSkillCatalog {
    fn fetch(&self, marketplace_url: &str) -> Result<Vec<RemoteSkill>> {
        self.fetch_url(marketplace_url)
    }
}

/// Parses one marketplace manifest into a [`RemoteSkill`]. `template` is the
/// canonical key; the legacy `prompt` key is read as a fallback when `template`
/// is missing or blank.
pub fn parse_catalog_entry(entry: &Value) -> Option<RemoteSkill> {
    let object = entry.as_object()?;

    let template = match object.get("template") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.trim().to_owned()),
        Some(_) => return None,
    };
    let template = match template {
        Some(value) if !value.is_empty() => value,
        _ => match object.get("prompt") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(value)) => value.trim().to_owned(),
            Some(_) => return None,
        },
    };
    if template.is_empty() {
        return None;
    }

    let mut normalized = object.clone();
    normalized.insert("template".to_owned(), Value::String(template));
    let manifest = parse_skill_manifest(&Value::Object(normalized))?;
    Some(RemoteSkill::from_manifest(manifest))
}

/// Parses the marketplace JSON. The canonical shape is `{"skills":[…]}`; a
/// bare array is also accepted.
pub fn parse_catalog(json: &str) -> Result<Vec<RemoteSkill>> {
    let root: Value = serde_json::from_str(json).context("parsing the skills marketplace JSON")?;
    let entries = match root {
        Value::Array(entries) => entries,
        Value::Object(mut object) => match object.remove("skills") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(entries)) => entries,
            Some(_) => bail!("skills: \"skills\" must be an array"),
        },
        Value::Null => Vec::new(),
        _ => bail!("skills: expected a JSON object or array"),
    };
    Ok(entries.iter().filter_map(parse_catalog_entry).collect())
}

/// The prompt a run sends: the template with `{{book}}` and `{{excerpt}}`
/// filled in. A template that never names the book gets it appended, so a
/// book-level skill cannot run without the book it was attached to; runs of
/// three or more newlines collapse to a blank line (ported from Android's
/// `renderSkill`).
pub fn render_skill(template: &str, book: &str, excerpt: Option<&str>) -> String {
    let mut out = template
        .replace("{{book}}", book)
        .replace("{{excerpt}}", excerpt.unwrap_or(""));
    if !template.contains("{{book}}") {
        out = format!("{}\n\n{}", out.trim_end(), book);
    }
    out = collapse_newlines(&out);
    out.trim().to_owned()
}

fn collapse_newlines(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut run = 0usize;
    for ch in input.chars() {
        if ch == '\n' {
            run += 1;
            if run <= 2 {
                out.push(ch);
            }
        } else {
            run = 0;
            out.push(ch);
        }
    }
    out
}

pub struct SkillService {
    skills: Arc<dyn SkillRepository>,
    chat: Arc<ChatService>,
    catalog: Arc<dyn SkillCatalog>,
}

impl SkillService {
    pub fn new(skills: Arc<dyn SkillRepository>, chat: Arc<ChatService>) -> Self {
        Self::with_catalog(skills, chat, Arc::new(HttpSkillCatalog::new()))
    }

    pub fn with_catalog(
        skills: Arc<dyn SkillRepository>,
        chat: Arc<ChatService>,
        catalog: Arc<dyn SkillCatalog>,
    ) -> Self {
        Self {
            skills,
            chat,
            catalog,
        }
    }

    pub fn list_installed(&self) -> Result<Vec<Skill>> {
        self.skills.list_skills()
    }

    pub fn get_installed(&self, skill_id: &str) -> Result<Option<Skill>> {
        self.skills.get_skill(skill_id)
    }

    pub fn install(&self, skill: &RemoteSkill) -> Result<()> {
        self.skills.install_skill(skill)
    }

    pub fn uninstall(&self, skill_id: &str) -> Result<()> {
        self.skills.uninstall_skill(skill_id)
    }

    pub fn set_enabled(&self, skill_id: &str, enabled: bool) -> Result<()> {
        self.skills.set_skill_enabled(skill_id, enabled)
    }

    pub fn list_runs(&self, document_id: Option<&str>) -> Result<Vec<SkillRun>> {
        self.skills.list_skill_runs(document_id)
    }

    pub fn browse(&self, marketplace_url: &str) -> Result<Vec<RemoteSkill>> {
        self.catalog.fetch(marketplace_url)
    }

    /// Runs a skill against a document's extracted text. Returns the id of the
    /// conversation the run produced; the run is recorded either way. A paid
    /// skill is refused before a run is recorded (the entitlement flow is not
    /// built yet).
    pub fn run(
        &self,
        document: &Document,
        skill: &Skill,
        context_text: &str,
        provider_id: &str,
    ) -> Result<String> {
        if skill.is_paid() {
            bail!("“{}” is a paid skill; it is not runnable yet.", skill.name);
        }

        let run = SkillRun {
            id: new_uuid_v7().to_string(),
            skill_id: skill.skill_id.clone(),
            skill_name: skill.name.clone(),
            document_id: Some(document.id.clone()),
            status: RunStatus::Running,
            result: String::new(),
            error: String::new(),
            created_at: Utc::now(),
        };
        self.skills.insert_skill_run(&run)?;

        let outcome = (|| -> Result<(String, String)> {
            let excerpt: String = context_text.chars().take(4000).collect();
            let title = format!("{} · {}", skill.name, document.title);
            // A run does its own asking, so its result is not a draft. It is
            // about the document rather than a position in it, hence no locator.
            let conversation = self.chat.create_sent_conversation(
                &title,
                Some(&document.id),
                Some(&excerpt),
                "",
                provider_id,
                &skill.template,
                None,
                Utc::now(),
            )?;
            // Android renders the skill template with the book into the user
            // prompt; the desktop keeps the template as the conversation's
            // standing instruction and sends the rendered prompt to the model.
            let rendered = render_skill(&skill.template, context_text, None);
            let history = vec![ChatTurn {
                role: MessageRole::User,
                text: rendered,
                is_summary: false,
            }];
            let reply = self.chat.complete_turns(provider_id, "", history, None)?;
            self.chat
                .append_message(&conversation.id, MessageRole::Assistant, &reply.text)?;
            self.chat.touch(&conversation.id)?;
            Ok((conversation.id, reply.text))
        })();

        match outcome {
            Ok((conversation_id, result)) => {
                self.skills
                    .complete_skill_run(&run.id, RunStatus::Done, &result, "")?;
                Ok(conversation_id)
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.skills
                    .complete_skill_run(&run.id, RunStatus::Failed, "", &message)?;
                Err(error)
            }
        }
    }

    /// Convenience for callers that only hold a `skill_id`: looks the installed
    /// skill up before running it.
    pub fn run_installed(
        &self,
        document: &Document,
        skill_id: &str,
        context_text: &str,
        provider_id: &str,
    ) -> Result<String> {
        let skill = self
            .skills
            .get_skill(skill_id)?
            .ok_or_else(|| anyhow!("The skill “{skill_id}” is not installed."))?;
        self.run(document, &skill, context_text, provider_id)
    }
}
