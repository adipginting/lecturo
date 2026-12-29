//! Provider wire families: OpenAI-compatible and native Anthropic, streaming,
//! and model listing.
//!
//! [`crate::chat_client::HttpChatClient`] owns the OpenAI-compatible family,
//! while [`AnthropicChatClient`] owns the native Messages API. [`client_for`]
//! and [`streaming_client_for`] pick by provider id through the shared
//! catalogue, because `ChatRequest` has no provider id field;
//! `HttpChatClient::complete_for_provider` offers the same selection to
//! callers that already hold a client. `fetch_models` lists a provider's
//! models for Settings.

pub mod anthropic;
pub mod models;
pub mod openai;
pub mod sse;
pub(crate) mod wire;

#[cfg(test)]
pub(crate) mod test_support;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::Result;

use crate::chat_client::HttpChatClient;
use crate::ports::{ChatClient, ChatReply, ChatRequest};

pub use anthropic::AnthropicChatClient;
pub use models::{fetch_models, fetch_models_with, parse_model_ids};
pub use wire::{
    anthropic_messages_url, anthropic_models_url, error_message_from_body,
    error_message_from_value, family_for, family_of, load_image, openai_chat_url,
    openai_models_url, parse_provider_error, ChatOptions, LoadedImage, ProviderError,
    ProviderFamily, ANTHROPIC_VERSION, DEFAULT_ANTHROPIC_MAX_TOKENS,
};

/// A provider client that can also stream a reply as text deltas.
pub trait StreamingChatClient: ChatClient {
    /// Streams the reply, calling `on_delta` for every text fragment as it
    /// arrives. Returns the full reply and the provider-reported usage, when
    /// the stream included it.
    fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply>;

    /// Streaming with an optional cancellation flag. Implementations check the
    /// flag between stream chunks and stop promptly; the default implementation
    /// refuses to start when already cancelled and otherwise falls back to
    /// [`Self::complete_streaming`].
    fn complete_streaming_cancellable(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
        cancel: Option<&AtomicBool>,
    ) -> Result<ChatReply> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            anyhow::bail!("Stopped.");
        }
        self.complete_streaming(request, on_delta)
    }
}

/// The blocking `ChatClient` for a catalogue provider.
pub fn client_for(provider_id: &str) -> Result<Arc<dyn ChatClient>> {
    match family_for(provider_id)? {
        ProviderFamily::OpenAiCompatible => Ok(Arc::new(HttpChatClient::new()?)),
        ProviderFamily::Anthropic => Ok(Arc::new(AnthropicChatClient::new()?)),
    }
}

/// The streaming client for a catalogue provider.
pub fn streaming_client_for(provider_id: &str) -> Result<Arc<dyn StreamingChatClient>> {
    match family_for(provider_id)? {
        ProviderFamily::OpenAiCompatible => Ok(Arc::new(HttpChatClient::new()?)),
        ProviderFamily::Anthropic => Ok(Arc::new(AnthropicChatClient::new()?)),
    }
}
