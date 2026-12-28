//! Remote libraries (PRD F3): Calibre's OPDS content server and Zotero's Web API.
//!
//! Both sources are blocking — the desktop's remote actions are manual — and
//! share [`RemoteItem`] and the [`RemoteLibrarySource`] trait. A download
//! returns a [`RemoteDownload`] whose format is proved by the bytes; marking
//! items as downloaded (provenance) is left to the caller.

pub mod calibre;
mod http;
mod url;
mod xml;
pub mod zotero;

#[cfg(test)]
mod test_support;

use std::fmt;

use lecturo_domain::{detect_format, ImportFormat};

use crate::models::DocumentFormat;

pub use calibre::{parse_opds_feed, CalibreSource};
pub use zotero::{
    page_from_zotero_items, parse_zotero_items, ZoteroCreator, ZoteroItem, ZoteroItemData,
    ZoteroSource,
};

/// The `source` value for Calibre rows and provenance.
pub const CALIBRE_SOURCE: &str = "calibre";
/// The `source` value for Zotero rows and provenance.
pub const ZOTERO_SOURCE: &str = "zotero";

/// One entry from a remote library (Calibre OPDS or Zotero Web API). A catalog
/// entry (Calibre navigation) carries [`RemoteItem::catalog_url`] and no format;
/// a downloadable entry carries a format and [`RemoteItem::download_url`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteItem {
    pub source: String,
    pub remote_id: String,
    pub title: String,
    pub author: String,
    pub format: Option<DocumentFormat>,
    pub download_url: Option<String>,
    pub catalog_url: Option<String>,
    pub summary: Option<String>,
}

impl RemoteItem {
    /// A Calibre navigation/sub-catalog row rather than a downloadable book.
    pub fn is_catalog(&self) -> bool {
        self.catalog_url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty())
    }

    /// "PDF", "EPUB", or "Catalog".
    pub fn format_label(&self) -> String {
        match self.format {
            Some(format) => format.as_str().to_ascii_uppercase(),
            None => "Catalog".to_owned(),
        }
    }

    /// The first character of the title, uppercased; "?" when there is none.
    pub fn initial(&self) -> String {
        self.title
            .trim()
            .chars()
            .next()
            .map(|character| character.to_uppercase().collect())
            .unwrap_or_else(|| "?".to_owned())
    }

    /// "Author · PDF" (or just "Catalog" without an author).
    pub fn meta(&self) -> String {
        let mut parts = Vec::new();
        let author = self.author.trim();
        if !author.is_empty() {
            parts.push(author.to_owned());
        }
        parts.push(self.format_label());
        parts.join(" \u{00b7} ")
    }
}

/// A downloaded remote document: its title, the format its bytes prove, and
/// the bytes. The caller stores it in the library and records provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDownload {
    pub title: String,
    pub format: DocumentFormat,
    pub bytes: Vec<u8>,
}

/// How a remote source failed. Messages are written for the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    /// The source has no address or credentials yet.
    NotConfigured(String),
    /// The source failed: transport, non-2xx, malformed payload, or too large.
    Upstream(String),
    /// The downloaded payload is neither a PDF nor an EPUB.
    NotABook,
}

impl fmt::Display for RemoteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConfigured(message) | Self::Upstream(message) => formatter.write_str(message),
            Self::NotABook => formatter.write_str("The downloaded file is not a PDF or EPUB."),
        }
    }
}

impl std::error::Error for RemoteError {}

pub type RemoteResult<T> = Result<T, RemoteError>;

/// Browse, search, and download from one remote library.
pub trait RemoteLibrarySource: Send + Sync {
    /// `"calibre"` or `"zotero"`.
    fn id(&self) -> &'static str;

    /// Whether the source has the address/credentials it needs.
    fn is_configured(&self) -> bool;

    /// Lists a catalog. `catalog_url` is a Calibre sub-catalog (URL or path);
    /// `None` lists the root. Zotero ignores it and lists all attachments.
    fn browse(&self, catalog_url: Option<&str>) -> RemoteResult<Vec<RemoteItem>>;

    /// Searches the source. Calibre uses OPDS/OpenSearch; Zotero uses `q`.
    fn search(&self, query: &str) -> RemoteResult<Vec<RemoteItem>>;

    /// Downloads `item` and sniffs the bytes into format + title.
    fn download(&self, item: &RemoteItem) -> RemoteResult<RemoteDownload>;
}

/// Sniffs downloaded bytes with the shared import rule; the bytes win over any
/// suggested format.
pub(crate) fn sniff_download(item: &RemoteItem, bytes: Vec<u8>) -> RemoteResult<RemoteDownload> {
    let format = match detect_format(&bytes) {
        Some(ImportFormat::Pdf) => DocumentFormat::Pdf,
        Some(ImportFormat::Epub) => DocumentFormat::Epub,
        None => return Err(RemoteError::NotABook),
    };
    let title = item.title.trim();
    let title = if title.is_empty() {
        "Untitled".to_owned()
    } else {
        title.to_owned()
    };
    Ok(RemoteDownload {
        title,
        format,
        bytes,
    })
}
