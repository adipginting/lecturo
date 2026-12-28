//! Canonical JSON error envelope.
//!
//! Pinned by `spec/fixtures/error-envelope.json`.

use serde::{Deserialize, Serialize};

/// Stable snake_case relay/server error codes.
pub mod codes {
    pub const INVALID_PAYLOAD: &str = "invalid_payload";
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const NOT_FOUND: &str = "not_found";
    pub const METHOD_NOT_ALLOWED: &str = "method_not_allowed";
    pub const QUOTA_EXCEEDED: &str = "quota_exceeded";
    pub const UPSTREAM_FAILED: &str = "upstream_failed";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

impl ErrorEnvelope {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            error: ErrorBody {
                code: code.into(),
                message: message.into(),
            },
        }
    }
}
