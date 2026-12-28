//! Prompt template use cases: CRUD over the local repository, with trimming,
//! validation and the twelve-template cap shared with the C# app and web server.

use std::sync::Arc;

use anyhow::{bail, Result};
use chrono::Utc;
use lecturo_domain::new_uuid_v7;

use crate::models::{Prompt, MAX_PROMPTS};
use crate::ports::PromptRepository;

pub const PROMPT_CAP_REACHED: &str = "prompt_cap_reached";
pub const EMPTY_PROMPT: &str = "empty_prompt";

pub struct PromptsService {
    prompts: Arc<dyn PromptRepository>,
}

impl PromptsService {
    pub fn new(prompts: Arc<dyn PromptRepository>) -> Self {
        Self { prompts }
    }

    pub fn list(&self) -> Result<Vec<Prompt>> {
        self.prompts.list_prompts()
    }

    pub fn get(&self, id: &str) -> Result<Option<Prompt>> {
        self.prompts.get_prompt(id)
    }

    /// Validates, trims and stores a new prompt, refusing a thirteenth.
    pub fn add(&self, title: &str, body: &str) -> Result<Prompt> {
        let (title, body) = validate(title, body)?;
        if self.prompts.list_prompts()?.len() >= MAX_PROMPTS {
            bail!("{PROMPT_CAP_REACHED}: you can keep at most twelve saved prompts.");
        }
        let now = Utc::now();
        let prompt = Prompt {
            id: new_uuid_v7().to_string(),
            title,
            body,
            created_at: now,
            updated_at: now,
        };
        self.prompts.insert_prompt(&prompt)?;
        Ok(prompt)
    }

    /// Alias for [`PromptsService::add`], matching the web server's vocabulary.
    pub fn create(&self, title: &str, body: &str) -> Result<Prompt> {
        self.add(title, body)
    }

    /// Validates and updates an existing prompt; returns the stored row, or
    /// `None` when the id no longer exists.
    pub fn update(&self, id: &str, title: &str, body: &str) -> Result<Option<Prompt>> {
        let (title, body) = validate(title, body)?;
        self.prompts.update_prompt(id, &title, &body, Utc::now())?;
        self.prompts.get_prompt(id)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.prompts.delete_prompt(id)
    }

    pub fn cap(&self) -> usize {
        MAX_PROMPTS
    }
}

fn validate(title: &str, body: &str) -> Result<(String, String)> {
    let title = title.trim();
    let body = body.trim();
    if title.is_empty() || body.is_empty() {
        bail!("{EMPTY_PROMPT}: a prompt needs a title and a body.");
    }
    Ok((title.to_owned(), body.to_owned()))
}
