//! Chat use cases: drafts, sends, compaction, context budget.
//!
//! The shared crate owns the rules this module applies: `title_from_message`
//! names a conversation from its first message, `context_budget` derives the
//! compaction budget, `supports_vision` gates image context, and message roles
//! / summary flags come from the fixture-pinned `MessageRole`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, Utc};

use crate::models::{AppSettings, Conversation, Message, ProviderConfig};
use crate::ports::{
    ChatClient, ChatReply, ChatRequest, ChatTurn, Chats, PromptRepository, SecretStore,
    SettingsStore,
};
use crate::secrets::api_key_name;

use super::settings::SettingsService;

/// The fewest active turns worth folding into a summary (matches the C# app).
pub const MIN_TURNS_TO_COMPACT: usize = 4;

pub const SUMMARIZE_INSTRUCTION: &str =
    "Summarize the conversation above into a compact summary that preserves the facts, \
     decisions and the user's intent. Reply with the summary only.";

/// A reply and what the provider said it cost.
#[derive(Debug, Clone, PartialEq)]
pub struct SendOutcome {
    pub user: Message,
    pub assistant: Option<Message>,
    pub became_sent: bool,
    pub title: String,
    pub prompt_tokens: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompactOutcome {
    pub summary: Option<Message>,
    pub superseded_ids: Vec<String>,
    pub error: Option<String>,
}

impl CompactOutcome {
    pub fn nothing_to_compact(&self) -> bool {
        self.summary.is_none() && self.error.is_none()
    }
}

/// What the next call would carry, in the currency the shared budget uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextUsage {
    pub model: String,
    pub model_window: Option<u64>,
    pub budget: u64,
    pub estimated_tokens: u64,
}

pub struct ChatService {
    chats: Arc<dyn Chats>,
    settings: Arc<dyn SettingsStore>,
    secrets: Arc<dyn SecretStore>,
    client: Arc<dyn ChatClient>,
    prompts: Option<Arc<dyn PromptRepository>>,
    provider_routing: bool,
}

impl ChatService {
    pub fn new(
        chats: Arc<dyn Chats>,
        settings: Arc<dyn SettingsStore>,
        secrets: Arc<dyn SecretStore>,
        client: Arc<dyn ChatClient>,
    ) -> Self {
        Self {
            chats,
            settings,
            secrets,
            client,
            prompts: None,
            provider_routing: false,
        }
    }

    /// Lets prompt chips resolve a saved prompt when a conversation carries a
    /// `prompt_id` but no snapshotted prompt body. A draft created through
    /// [`ChatService::create_draft_with_prompt`] snapshots the body at capture
    /// time, so later edits to the saved prompt do not rewrite an existing
    /// conversation's frozen context.
    pub fn with_prompts(mut self, prompts: Arc<dyn PromptRepository>) -> Self {
        self.prompts = Some(prompts);
        self
    }

    /// Routes providers that need a non-OpenAI wire format (currently native
    /// Anthropic) through `chat_client::client_for`. The injected `ChatClient`
    /// stays the default for OpenAI-compatible providers and for every fake in
    /// tests unless this is enabled.
    pub fn with_provider_routing(mut self) -> Self {
        self.provider_routing = true;
        self
    }

    fn complete_request(&self, provider_id: &str, request: &ChatRequest) -> Result<ChatReply> {
        let needs_native =
            lecturo_domain::find_provider(provider_id).is_some_and(|provider| provider.anthropic);
        if self.provider_routing && needs_native {
            let client = crate::chat_client::client_for(provider_id)?;
            return client.complete(request);
        }
        self.client.complete(request)
    }

    /// The chat repository port, for read-only lists in the UI.
    pub fn chats(&self) -> &Arc<dyn Chats> {
        &self.chats
    }

    fn load_settings(&self) -> Result<AppSettings> {
        SettingsService::new(Arc::clone(&self.settings)).load()
    }

    /// Records a freshly captured excerpt as a draft (no `sent_at` yet).
    pub fn create_draft(
        &self,
        document_id: Option<&str>,
        excerpt_text: Option<&str>,
        image_path: Option<&str>,
        locator: &str,
        provider: &str,
    ) -> Result<Conversation> {
        self.create_draft_with_prompt(
            document_id,
            excerpt_text,
            image_path,
            locator,
            provider,
            None,
        )
    }

    /// Records a draft and links it to a saved prompt (a prompt chip). The
    /// prompt's body is snapshotted into the conversation's `system_prompt`
    /// when the prompt repository is attached; otherwise the conversation keeps
    /// the `prompt_id` and a later call can resolve it through
    /// [`ChatService::with_prompts`].
    pub fn create_draft_with_prompt(
        &self,
        document_id: Option<&str>,
        excerpt_text: Option<&str>,
        image_path: Option<&str>,
        locator: &str,
        provider: &str,
        prompt_id: Option<&str>,
    ) -> Result<Conversation> {
        let settings = self.load_settings()?;
        let config = settings
            .provider(provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(provider));
        let system_prompt = match prompt_id {
            Some(id) => self.resolved_prompt_body(id)?.unwrap_or_default(),
            None => String::new(),
        };
        let conversation = Conversation::draft(
            document_id,
            excerpt_text,
            locator,
            image_path,
            provider,
            &config.effective_model(),
            &system_prompt,
            Utc::now(),
        )
        .with_prompt_id(prompt_id);
        self.chats.insert_conversation(&conversation)?;
        Ok(conversation)
    }

    /// Records a conversation that arrives already answered — a skill run does
    /// its own asking, so its result is not a draft.
    #[allow(clippy::too_many_arguments)]
    pub fn create_sent_conversation(
        &self,
        title: &str,
        document_id: Option<&str>,
        excerpt_text: Option<&str>,
        locator: &str,
        provider: &str,
        system_prompt: &str,
        prompt_id: Option<&str>,
        sent_at: DateTime<Utc>,
    ) -> Result<Conversation> {
        let settings = self.load_settings()?;
        let config = settings
            .provider(provider)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(provider));
        let mut conversation = Conversation::draft(
            document_id,
            excerpt_text,
            locator,
            None,
            provider,
            &config.effective_model(),
            system_prompt,
            sent_at,
        )
        .with_prompt_id(prompt_id);
        conversation.title = title.trim().to_owned();
        conversation.sent_at = Some(sent_at);
        conversation.updated_at = sent_at;
        self.chats.insert_conversation(&conversation)?;
        Ok(conversation)
    }

    fn resolved_prompt_body(&self, prompt_id: &str) -> Result<Option<String>> {
        let Some(prompts) = &self.prompts else {
            return Ok(None);
        };
        Ok(prompts
            .get_prompt(prompt_id)?
            .map(|prompt| prompt.body)
            .filter(|body| !body.trim().is_empty()))
    }

    /// The prompt used for the next call: the saved prompt snapshot, or — for a
    /// conversation that only carries a `prompt_id` — the prompt resolved from
    /// the attached repository. The frozen excerpt always comes from the
    /// conversation itself, never from the prompt store.
    pub fn system_prompt_for(&self, conversation: &Conversation) -> String {
        let mut effective = conversation.clone();
        if effective.system_prompt.trim().is_empty() {
            if let Some(prompt_id) = effective.prompt_id.clone() {
                if let Ok(Some(body)) = self.resolved_prompt_body(&prompt_id) {
                    effective.system_prompt = body;
                }
            }
        }
        build_system_prompt(&effective)
    }

    pub fn provider_config(&self, provider: &str) -> Result<ProviderConfig> {
        Ok(self
            .settings
            .get_provider_config(provider)?
            .unwrap_or_else(|| ProviderConfig::defaults(provider)))
    }

    /// Sends a message. The reply is what sends a draft, names it, and moves it
    /// out of Drafts; a failed call leaves the user's turn stored and the draft
    /// unsent so retrying sends it instead of rolling anything back.
    pub fn send(
        &self,
        conversation_id: &str,
        provider_id: &str,
        text: &str,
    ) -> Result<SendOutcome> {
        self.send_with(conversation_id, provider_id, text, None)
    }

    /// Like [`ChatService::send`], forwarding every reply fragment to
    /// `on_delta` as it arrives. Streaming uses the provider's native wire
    /// family when provider routing is enabled; otherwise it behaves like
    /// [`ChatService::send`] (useful for injected fakes in tests).
    pub fn send_streaming(
        &self,
        conversation_id: &str,
        provider_id: &str,
        text: &str,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<SendOutcome> {
        self.send_with(conversation_id, provider_id, text, Some(on_delta))
    }

    /// Streaming send with a cancellation flag. When the flag is raised the
    /// provider stream stops at the next chunk boundary and the stored outcome
    /// reports `Stopped.` instead of a failure.
    pub fn send_streaming_cancellable(
        &self,
        conversation_id: &str,
        provider_id: &str,
        text: &str,
        on_delta: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<SendOutcome> {
        self.send_with_cancel(
            conversation_id,
            provider_id,
            text,
            Some(on_delta),
            Some(cancel),
        )
    }

    fn send_with(
        &self,
        conversation_id: &str,
        provider_id: &str,
        text: &str,
        on_delta: Option<&mut dyn FnMut(&str)>,
    ) -> Result<SendOutcome> {
        self.send_with_cancel(conversation_id, provider_id, text, on_delta, None)
    }

    fn send_with_cancel(
        &self,
        conversation_id: &str,
        provider_id: &str,
        text: &str,
        on_delta: Option<&mut dyn FnMut(&str)>,
        cancel: Option<&AtomicBool>,
    ) -> Result<SendOutcome> {
        let text = text.trim();
        if text.is_empty() {
            bail!("The message is empty.");
        }
        let conversation = self
            .chats
            .get_conversation(conversation_id)?
            .ok_or_else(|| anyhow!("The conversation no longer exists."))?;

        // Sending past the model's budget compacts first. A failed compaction is
        // swallowed into its outcome: the send goes ahead with what context the
        // conversation has, and the reader's message is never lost to it.
        let messages = self.chats.list_messages(conversation_id)?;
        let usage = self.context_usage_with_pending(&conversation, &messages, text);
        if usage.estimated_tokens >= usage.budget {
            let _ = self.compact(conversation_id, provider_id);
        }

        let asked_at = Utc::now();
        let user = Message::user(conversation_id, text, asked_at);
        self.chats.insert_message(&user)?;

        let result = self.answer(provider_id, &conversation, on_delta, cancel);
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Ok(SendOutcome {
                user,
                assistant: None,
                became_sent: false,
                title: conversation.title.clone(),
                prompt_tokens: None,
                error: Some("Stopped.".to_owned()),
            });
        }
        match result {
            Ok(reply) => self.finish_reply(&conversation, reply, text, user),
            Err(error) => Ok(SendOutcome {
                user,
                assistant: None,
                became_sent: false,
                title: conversation.title.clone(),
                prompt_tokens: None,
                error: Some(format!("{error:#}")),
            }),
        }
    }

    /// Retries the last unanswered user turn without inserting a second copy
    /// of it. Used by the panel's inline "Retry" after a failed send: the turn
    /// was stored then, so retrying only needs the provider call and the
    /// same success bookkeeping [`ChatService::send`] does.
    pub fn retry_last(&self, conversation_id: &str, provider_id: &str) -> Result<SendOutcome> {
        self.retry_last_with(conversation_id, provider_id, None, None)
    }

    /// Streaming form of [`ChatService::retry_last`].
    pub fn retry_last_streaming(
        &self,
        conversation_id: &str,
        provider_id: &str,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<SendOutcome> {
        self.retry_last_with(conversation_id, provider_id, Some(on_delta), None)
    }

    /// Streaming retry with a cancellation flag, mirroring
    /// [`ChatService::send_streaming_cancellable`].
    pub fn retry_last_streaming_cancellable(
        &self,
        conversation_id: &str,
        provider_id: &str,
        on_delta: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<SendOutcome> {
        self.retry_last_with(conversation_id, provider_id, Some(on_delta), Some(cancel))
    }

    fn retry_last_with(
        &self,
        conversation_id: &str,
        provider_id: &str,
        on_delta: Option<&mut dyn FnMut(&str)>,
        cancel: Option<&AtomicBool>,
    ) -> Result<SendOutcome> {
        let conversation = self
            .chats
            .get_conversation(conversation_id)?
            .ok_or_else(|| anyhow!("The conversation no longer exists."))?;
        let messages = self.chats.list_messages(conversation_id)?;
        let Some(user) = messages
            .iter()
            .rev()
            .find(|message| message.is_active() && !message.is_summary)
            .cloned()
        else {
            bail!("There is nothing to retry.");
        };
        if user.role != lecturo_domain::MessageRole::User {
            bail!("The last message was already answered.");
        }
        let asked_text = user.text.clone();
        let result = self.answer(provider_id, &conversation, on_delta, cancel);
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Ok(SendOutcome {
                user,
                assistant: None,
                became_sent: false,
                title: conversation.title.clone(),
                prompt_tokens: None,
                error: Some("Stopped.".to_owned()),
            });
        }
        match result {
            Ok(reply) => self.finish_reply(&conversation, reply, &asked_text, user),
            Err(error) => Ok(SendOutcome {
                user,
                assistant: None,
                became_sent: false,
                title: conversation.title.clone(),
                prompt_tokens: None,
                error: Some(format!("{error:#}")),
            }),
        }
    }

    fn finish_reply(
        &self,
        conversation: &Conversation,
        reply: ChatReply,
        asked_text: &str,
        user: Message,
    ) -> Result<SendOutcome> {
        let conversation_id = conversation.id.as_str();
        let answered_at = Utc::now();
        let assistant = Message::assistant(conversation_id, &reply.text, answered_at);
        self.chats.insert_message(&assistant)?;
        self.chats
            .record_usage(conversation_id, reply.prompt_tokens, answered_at)?;
        if conversation.is_draft() {
            // Auto-naming never overwrites a name the reader already gave
            // the draft; only the untouched "New conversation" is replaced.
            let title = if conversation.title == lecturo_domain::UNTITLED {
                lecturo_domain::title_from_message(asked_text)
                    .unwrap_or_else(|| lecturo_domain::UNTITLED.to_owned())
            } else {
                conversation.title.clone()
            };
            self.chats
                .mark_sent(conversation_id, &title, answered_at, answered_at)?;
            Ok(SendOutcome {
                user,
                assistant: Some(assistant),
                became_sent: true,
                title,
                prompt_tokens: reply.prompt_tokens,
                error: None,
            })
        } else {
            self.chats
                .touch_conversation(conversation_id, answered_at)?;
            Ok(SendOutcome {
                user,
                assistant: Some(assistant),
                became_sent: false,
                title: conversation.title.clone(),
                prompt_tokens: reply.prompt_tokens,
                error: None,
            })
        }
    }

    /// Applies a saved prompt to an existing conversation, snapshotting its
    /// body into the conversation's standing instruction (ADR: prompts are
    /// frozen into a conversation, later prompt edits do not rewrite it).
    pub fn apply_prompt(
        &self,
        conversation_id: &str,
        prompt_id: Option<&str>,
    ) -> Result<Option<Conversation>> {
        if self.chats.get_conversation(conversation_id)?.is_none() {
            return Ok(None);
        }
        let system_prompt = match prompt_id {
            Some(id) => self
                .resolved_prompt_body(id)?
                .ok_or_else(|| anyhow!("The saved prompt no longer exists."))?,
            None => String::new(),
        };
        self.chats.set_conversation_prompt(
            conversation_id,
            &system_prompt,
            prompt_id,
            Utc::now(),
        )?;
        self.chats.get_conversation(conversation_id)
    }

    fn answer(
        &self,
        provider_id: &str,
        conversation: &Conversation,
        on_delta: Option<&mut dyn FnMut(&str)>,
        cancel: Option<&AtomicBool>,
    ) -> Result<ChatReply> {
        let settings = self.load_settings()?;
        let history = self.active_history(&conversation.id)?;
        let system_prompt = self.system_prompt_for(conversation);
        let request = self.prepare_request(
            provider_id,
            &settings,
            system_prompt,
            history,
            conversation.context_image_path.clone(),
        )?;
        self.complete_request_streaming(provider_id, &request, on_delta, cancel)
    }

    fn complete_request_streaming(
        &self,
        provider_id: &str,
        request: &ChatRequest,
        on_delta: Option<&mut dyn FnMut(&str)>,
        cancel: Option<&AtomicBool>,
    ) -> Result<ChatReply> {
        if let Some(on_delta) = on_delta {
            if self.provider_routing {
                let client = crate::chat_client::streaming_client_for(provider_id)?;
                let mut received = false;
                let first = {
                    let mut forward = |fragment: &str| {
                        if !fragment.is_empty() {
                            received = true;
                        }
                        on_delta(fragment);
                    };
                    client.complete_streaming_cancellable(request, &mut forward, cancel)
                };
                return match first {
                    Ok(reply) => Ok(reply),
                    // A timeout before any text arrived is retried once, like
                    // the blocking path; once a fragment arrived, a retry
                    // could duplicate visible text.
                    Err(error) if !received && is_timeout_error(&error) => {
                        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                            return Err(anyhow!("Stopped."));
                        }
                        client.complete_streaming_cancellable(request, on_delta, cancel)
                    }
                    Err(error) => Err(error),
                };
            }
        }
        self.complete_request_with_retry(provider_id, request)
    }

    fn complete_request_with_retry(
        &self,
        provider_id: &str,
        request: &ChatRequest,
    ) -> Result<ChatReply> {
        match self.complete_request(provider_id, request) {
            Err(error) if is_timeout_error(&error) => self.complete_request(provider_id, request),
            other => other,
        }
    }

    /// Folds the active turns into one summary message. A failed compaction is
    /// reported in the outcome and costs no turn.
    pub fn compact(&self, conversation_id: &str, provider_id: &str) -> Result<CompactOutcome> {
        let _conversation = self
            .chats
            .get_conversation(conversation_id)?
            .ok_or_else(|| anyhow!("The conversation no longer exists."))?;
        let active: Vec<Message> = self
            .chats
            .list_messages(conversation_id)?
            .into_iter()
            .filter(|message| message.is_active() && !message.is_summary)
            .collect();
        if active.len() < MIN_TURNS_TO_COMPACT {
            return Ok(CompactOutcome {
                summary: None,
                superseded_ids: Vec::new(),
                error: None,
            });
        }

        let result = (|| -> Result<ChatReply> {
            let settings = self.load_settings()?;
            let history = active
                .iter()
                .map(|message| ChatTurn {
                    role: message.role,
                    text: message.text.clone(),
                    is_summary: message.is_summary,
                })
                .collect();
            let request = self.prepare_request(
                provider_id,
                &settings,
                SUMMARIZE_INSTRUCTION.to_owned(),
                history,
                None,
            )?;
            self.complete_request(provider_id, &request)
        })();

        match result {
            Ok(reply) => {
                let at = Utc::now();
                let summary = Message::summary(conversation_id, &reply.text, at);
                self.chats.insert_message(&summary)?;
                let superseded_ids: Vec<String> = active.iter().map(|m| m.id.clone()).collect();
                self.chats.mark_superseded(&superseded_ids)?;
                self.chats.clear_usage(conversation_id)?;
                self.chats.touch_conversation(conversation_id, at)?;
                Ok(CompactOutcome {
                    summary: Some(summary),
                    superseded_ids,
                    error: None,
                })
            }
            Err(error) => Ok(CompactOutcome {
                summary: None,
                superseded_ids: Vec::new(),
                error: Some(format!("{error:#}")),
            }),
        }
    }

    /// One provider call with an explicit system prompt and history, routed
    /// through the same provider validation/secret lookup as a normal send.
    /// Used by skill runs, whose prompt is the skill template rather than a
    /// conversation excerpt.
    pub fn complete_turns(
        &self,
        provider_id: &str,
        system_prompt: &str,
        history: Vec<ChatTurn>,
        image_path: Option<String>,
    ) -> Result<ChatReply> {
        let settings = self.load_settings()?;
        let request = self.prepare_request(
            provider_id,
            &settings,
            system_prompt.to_owned(),
            history,
            image_path,
        )?;
        self.complete_request(provider_id, &request)
    }

    /// Adds a turn directly — for a skill run that has already been answered.
    pub fn append_message(
        &self,
        conversation_id: &str,
        role: lecturo_domain::MessageRole,
        content: &str,
    ) -> Result<Message> {
        let at = Utc::now();
        let message = match role {
            lecturo_domain::MessageRole::User => Message::user(conversation_id, content, at),
            lecturo_domain::MessageRole::Assistant => {
                Message::assistant(conversation_id, content, at)
            }
        };
        self.chats.insert_message(&message)?;
        Ok(message)
    }

    /// Records a user message carrying a frozen image path (a screenshot
    /// appended to an already-open conversation) and marks the conversation as
    /// engaged. The provider adapter's screenshot context is still the
    /// conversation's original frozen image.
    pub fn append_message_with_image(
        &self,
        conversation_id: &str,
        text: &str,
        image_path: Option<&str>,
    ) -> Result<Message> {
        let at = Utc::now();
        let message = Message::user(conversation_id, text, at).with_image_path(image_path);
        self.chats.insert_message(&message)?;
        self.chats.touch_conversation(conversation_id, at)?;
        Ok(message)
    }

    /// Marks a conversation as engaged with, so it sorts as the current one.
    pub fn touch(&self, conversation_id: &str) -> Result<()> {
        self.chats.touch_conversation(conversation_id, Utc::now())
    }

    /// The document's newest unsent draft, if it has one.
    pub fn draft_for_document(&self, document_id: &str) -> Result<Option<Conversation>> {
        self.chats.find_draft_for_document(document_id)
    }

    /// The sent conversation fired from this document that was engaged with
    /// most recently.
    pub fn active_for_document(&self, document_id: &str) -> Result<Option<Conversation>> {
        self.chats
            .find_active_conversation_for_document(document_id)
    }

    /// ADR 0005: while a conversation is open for a document, a new excerpt is
    /// appended to it as the next user message instead of starting a draft.
    /// Returns `Ok(None)` when the document has no sent conversation yet.
    pub fn append_excerpt_to_open_conversation(
        &self,
        document_id: &str,
        text: &str,
        provider_id: &str,
    ) -> Result<Option<SendOutcome>> {
        let Some(conversation) = self.active_for_document(document_id)? else {
            return Ok(None);
        };
        Ok(Some(self.send(&conversation.id, provider_id, text)?))
    }

    /// ADR 0005 for a screenshot: while a sent conversation is open for the
    /// document, record the image as a user message rather than a new draft.
    /// Returns `Ok(None)` when the document has no sent conversation yet.
    pub fn append_image_to_open_conversation(
        &self,
        document_id: &str,
        image_path: &str,
    ) -> Result<Option<Message>> {
        let Some(conversation) = self.active_for_document(document_id)? else {
            return Ok(None);
        };
        Ok(Some(self.append_message_with_image(
            &conversation.id,
            "",
            Some(image_path),
        )?))
    }

    pub fn rename(&self, conversation_id: &str, name: &str) -> Result<Option<Conversation>> {
        let Some(clean) = lecturo_domain::normalize_title(name) else {
            return Ok(None);
        };
        let at = Utc::now();
        self.chats
            .rename_conversation(conversation_id, &clean, at)?;
        self.chats.get_conversation(conversation_id)
    }

    /// The summary plus every non-superseded turn, oldest first.
    pub fn active_history(&self, conversation_id: &str) -> Result<Vec<ChatTurn>> {
        Ok(self
            .chats
            .list_messages(conversation_id)?
            .into_iter()
            .filter(Message::is_active)
            .map(|message| ChatTurn {
                role: message.role,
                text: message.text,
                is_summary: message.is_summary,
            })
            .collect())
    }

    /// The next call's context usage under the shared budget rule: the model's
    /// window less reply room and a safety margin, capped, with a positive
    /// reader override winning outright.
    pub fn context_usage(&self, conversation: &Conversation, messages: &[Message]) -> ContextUsage {
        let config = self
            .provider_config(&conversation.provider)
            .unwrap_or_else(|_| ProviderConfig::defaults(&conversation.provider));
        let model = if conversation.model.trim().is_empty() {
            config.effective_model()
        } else {
            conversation.model.clone()
        };
        let budget = lecturo_domain::context_budget(&model, config.context_budget);
        let system = self.system_prompt_for(conversation);
        let active: Vec<&Message> = messages.iter().filter(|m| m.is_active()).collect();
        let chars: usize = system.chars().count()
            + active
                .iter()
                .map(|message| message.text.chars().count())
                .sum::<usize>();
        let estimated_tokens = (chars / 4) as u64 + active.len() as u64 * 4;
        ContextUsage {
            model_window: lecturo_domain::window_for(&model),
            model,
            budget,
            estimated_tokens,
        }
    }

    fn context_usage_with_pending(
        &self,
        conversation: &Conversation,
        messages: &[Message],
        pending: &str,
    ) -> ContextUsage {
        let mut usage = self.context_usage(conversation, messages);
        let pending_chars = pending.chars().count();
        usage.estimated_tokens += (pending_chars / 4) as u64 + 4;
        usage
    }

    fn prepare_request(
        &self,
        provider_id: &str,
        settings: &AppSettings,
        system_prompt: String,
        history: Vec<ChatTurn>,
        image_path: Option<String>,
    ) -> Result<ChatRequest> {
        let provider = lecturo_domain::find_provider(provider_id)
            .ok_or_else(|| anyhow!("Unknown provider '{provider_id}'."))?;
        if !provider.supported {
            bail!("{} has no callable chat API.", provider.label);
        }
        let config = settings
            .provider(provider_id)
            .cloned()
            .unwrap_or_else(|| ProviderConfig::defaults(provider_id));
        let base_url = config.effective_base_url();
        if base_url.trim().is_empty() {
            bail!("Set the {} base URL in Settings.", provider.label);
        }
        let model = config.effective_model();
        let has_image = image_path
            .as_deref()
            .is_some_and(|path| !path.trim().is_empty());
        if has_image
            && !lecturo_domain::supports_vision(provider_id, &model, &settings.vision_overrides)
        {
            bail!(
                "The selected model ({model}) does not read images. Change the model or the \
                 vision override first."
            );
        }
        let api_key = if provider.requires_key {
            self.secrets
                .get(&api_key_name(provider_id))?
                .filter(|key| !key.trim().is_empty())
                .ok_or_else(|| anyhow!("No API key configured for {}.", provider.label))?
        } else if provider_id == lecturo_domain::LECTURO_PROVIDER_ID {
            if settings.device_id.trim().is_empty() {
                bail!("The installation device id is missing.");
            }
            settings.device_id.clone()
        } else {
            String::new()
        };
        Ok(ChatRequest {
            base_url,
            model,
            api_key,
            system_prompt,
            history,
            image_path: if has_image { image_path } else { None },
        })
    }
}

/// The standing instruction plus the frozen excerpt, for the next call.
pub fn build_system_prompt(conversation: &Conversation) -> String {
    let mut prompt = String::new();
    if !conversation.system_prompt.trim().is_empty() {
        prompt.push_str(conversation.system_prompt.trim());
        prompt.push_str("\n\n");
    }
    if conversation.has_image() {
        prompt.push_str(
            "Answer the reader's questions about the screenshot attached to their first message. \
             Stay close to what the image shows.",
        );
    } else {
        prompt.push_str(
            "Answer the reader's questions about the following excerpt. Stay close to it.\n\n",
        );
        prompt.push_str(&conversation.excerpt_text);
    }
    prompt
}

/// Exposed for tests and callers that only have the time.
pub fn now() -> DateTime<Utc> {
    Utc::now()
}

/// Whether a provider failure looks like a timeout or deadline, the one class
/// of failure worth retrying once: the request almost certainly never reached
/// a model, so a second attempt cannot bill twice for a visible answer.
fn is_timeout_error(error: &anyhow::Error) -> bool {
    let message = format!("{error:#}").to_ascii_lowercase();
    message.contains("timed out")
        || message.contains("timeout")
        || message.contains("deadline has elapsed")
}
