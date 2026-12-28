//! Shared HTTP limits and response reading for the remote-library sources.

use std::io::Read;
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::StatusCode;

use super::RemoteError;

/// The read cap for catalog and JSON feeds (8 MiB). Feeds are truncated past
/// this point; they are metadata, not documents.
pub const MAX_FEED_BYTES: usize = 8 * 1024 * 1024;
/// The largest remote file that will be buffered (256 MiB).
pub const MAX_DOWNLOAD_BYTES: usize = 256 * 1024 * 1024;
/// Per-request timeout for remote library calls.
pub const REMOTE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Overflow {
    /// Read one byte past the limit and fail when it exists (documents).
    Error,
    /// Stop at the limit and keep what was read (feeds).
    Truncate,
}

pub(crate) fn client() -> Result<Client, RemoteError> {
    Client::builder()
        .timeout(REMOTE_TIMEOUT)
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| RemoteError::Upstream(format!("Could not start an HTTP client: {error}")))
}

pub(crate) fn read_body(
    response: Response,
    limit: usize,
    overflow: Overflow,
    what: &str,
) -> Result<Vec<u8>, RemoteError> {
    if overflow == Overflow::Error {
        if let Some(length) = response.content_length() {
            if length > limit as u64 {
                return Err(too_large(limit));
            }
        }
    }
    let take = match overflow {
        Overflow::Error => limit as u64 + 1,
        Overflow::Truncate => limit as u64,
    };
    let mut bytes = Vec::new();
    response
        .take(take)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            RemoteError::Upstream(format!("Could not read the {what} response: {error}"))
        })?;
    if overflow == Overflow::Error && bytes.len() > limit {
        return Err(too_large(limit));
    }
    Ok(bytes)
}

pub(crate) fn read_feed(response: Response, what: &str) -> Result<Vec<u8>, RemoteError> {
    read_body(response, MAX_FEED_BYTES, Overflow::Truncate, what)
}

pub(crate) fn read_download(response: Response, what: &str) -> Result<Vec<u8>, RemoteError> {
    read_body(response, MAX_DOWNLOAD_BYTES, Overflow::Error, what)
}

fn too_large(limit: usize) -> RemoteError {
    RemoteError::Upstream(format!(
        "The file is too large (the limit is {} MiB).",
        limit / (1024 * 1024)
    ))
}

pub(crate) fn status_error(source: &str, status: StatusCode) -> RemoteError {
    RemoteError::Upstream(format!("{source} answered HTTP {status}."))
}
