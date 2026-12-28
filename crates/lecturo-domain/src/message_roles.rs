//! Stored message roles, the compaction summary flag, and provider mapping.
//!
//! Pinned by `spec/fixtures/message-roles.json`.

use serde::{Deserialize, Serialize};

/// The only two stored roles. A compaction summary is an assistant message
/// with `is_summary: true`, never a third role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    User,
    Assistant,
}

impl MessageRole {
    pub const ALL: &'static [MessageRole] = &[MessageRole::User, MessageRole::Assistant];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }

    /// The role this message is sent to a provider as. There is no separate
    /// provider role for summaries: they stay assistant messages.
    pub const fn provider_role(self) -> MessageRole {
        self
    }
}

/// The flags that make an assistant message a compaction summary.
pub const COMPACT_SUMMARY_ROLE: MessageRole = MessageRole::Assistant;
pub const COMPACT_SUMMARY_IS_SUMMARY: bool = true;
pub const COMPACT_SUMMARY_SUPERSEDED: bool = false;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: MessageRole,
    #[serde(default)]
    pub is_summary: bool,
    #[serde(default)]
    pub superseded: bool,
}

impl Message {
    pub const fn new(role: MessageRole) -> Self {
        Self {
            role,
            is_summary: false,
            superseded: false,
        }
    }

    pub const fn compact_summary() -> Self {
        Self {
            role: COMPACT_SUMMARY_ROLE,
            is_summary: COMPACT_SUMMARY_IS_SUMMARY,
            superseded: COMPACT_SUMMARY_SUPERSEDED,
        }
    }

    pub const fn superseded(role: MessageRole) -> Self {
        Self {
            role,
            is_summary: false,
            superseded: true,
        }
    }

    /// A message is active iff it has not been folded into a summary.
    pub const fn is_active(&self) -> bool {
        !self.superseded
    }

    /// Superseded messages are never sent to the provider.
    pub const fn is_sent_to_provider(&self) -> bool {
        self.is_active()
    }

    /// The provider-visible role. A summary remains an assistant message.
    pub const fn provider_role(&self) -> MessageRole {
        self.role.provider_role()
    }
}
