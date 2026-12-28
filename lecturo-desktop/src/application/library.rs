//! Library use cases: sniff, copy into the library, and remember the locator.
//!
//! Format detection is the shared crate's `detect_format` (PDF header or a ZIP
//! that is really an EPUB), so the desktop cannot fork the import rule.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use lecturo_domain::{detect_format, new_uuid_v7, ImportFormat};

use crate::models::{Document, DocumentFormat};
use crate::paths::AppPaths;
use crate::ports::Documents;

pub struct LibraryService {
    documents: Arc<dyn Documents>,
    paths: AppPaths,
}

impl LibraryService {
    pub fn new(documents: Arc<dyn Documents>, paths: AppPaths) -> Self {
        Self { documents, paths }
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    /// Imports a PDF or EPUB file at `path`: detects the format from its bytes,
    /// copies the bytes into the library's own directory, and records the row.
    pub fn import_file(&self, path: &Path) -> Result<Document> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let title = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::trim)
            .filter(|stem| !stem.is_empty())
            .unwrap_or("Untitled")
            .to_owned();
        self.import_bytes(&title, &bytes)
    }

    /// The same import seam for bytes already in memory (tests, future drops).
    pub fn import_bytes(&self, title: &str, bytes: &[u8]) -> Result<Document> {
        let format = match detect_format(bytes) {
            Some(ImportFormat::Pdf) => DocumentFormat::Pdf,
            Some(ImportFormat::Epub) => DocumentFormat::Epub,
            None => bail!("not a PDF or EPUB (the shared import sniffer rejected it)"),
        };
        self.store_bytes(title, bytes, format)
    }

    /// Imports bytes fetched from a remote library, sniffing the payload first
    /// and falling back to the source's suggested format (C# `ImportDownloaded`).
    pub fn import_downloaded(
        &self,
        title: &str,
        bytes: &[u8],
        suggested_format: Option<DocumentFormat>,
    ) -> Result<Document> {
        let format = match detect_format(bytes) {
            Some(ImportFormat::Pdf) => DocumentFormat::Pdf,
            Some(ImportFormat::Epub) => DocumentFormat::Epub,
            None => suggested_format
                .ok_or_else(|| anyhow!("The downloaded file is not a PDF or EPUB."))?,
        };
        let title = title.trim();
        let title = if title.is_empty() { "download" } else { title };
        self.store_bytes(title, bytes, format)
    }

    /// A URL-import seam for the fetch module: the caller supplies the fetched
    /// bytes, final URL, content type and optional filename; this applies the
    /// desktop's precedence (bytes, then content type, then URL extension) and
    /// stores the document. Network fetching lives outside this service.
    pub fn import_url_bytes(
        &self,
        bytes: &[u8],
        final_url: &str,
        content_type: Option<&str>,
        file_name: Option<&str>,
    ) -> Result<Document> {
        let format = match detect_format(bytes) {
            Some(ImportFormat::Pdf) => DocumentFormat::Pdf,
            Some(ImportFormat::Epub) => DocumentFormat::Epub,
            None => format_from_content_type(content_type)
                .or_else(|| format_from_url_extension(final_url))
                .ok_or_else(|| {
                    anyhow!("The URL did not return a document — nothing was added to the library.")
                })?,
        };
        let title = file_name
            .and_then(title_from_file_name)
            .or_else(|| url_file_stem(final_url))
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| "downloaded-document".to_owned());
        self.store_bytes(title.trim(), bytes, format)
    }

    fn store_bytes(&self, title: &str, bytes: &[u8], format: DocumentFormat) -> Result<Document> {
        self.paths.ensure()?;
        let id = new_uuid_v7().to_string();
        let file_name = format!("{id}.{}", format.extension());
        let destination = self.paths.document_path(&file_name);
        std::fs::write(&destination, bytes)
            .with_context(|| format!("writing {}", destination.display()))?;
        let document = Document {
            id,
            title: title.trim().to_owned(),
            format,
            file_name,
            last_locator: None,
            updated_at: Utc::now(),
        };
        if let Err(error) = self.documents.insert(&document) {
            let _ = std::fs::remove_file(&destination);
            return Err(error);
        }
        Ok(document)
    }

    pub fn list(&self) -> Result<Vec<Document>> {
        self.documents.list()
    }

    pub fn get(&self, id: &str) -> Result<Option<Document>> {
        self.documents.get(id)
    }

    pub fn document_path(&self, document: &Document) -> PathBuf {
        self.paths.document_path(&document.file_name)
    }

    pub fn read_bytes(&self, document: &Document) -> Result<Vec<u8>> {
        let path = self.document_path(document);
        std::fs::read(&path).with_context(|| format!("reading {}", path.display()))
    }

    /// Whether the app-owned copy of a document is still on disk.
    pub fn document_exists(&self, document: &Document) -> bool {
        self.document_path(document).is_file()
    }

    /// Whether the app-owned copy has gone missing (for the "missing file"
    /// message rather than a read error).
    pub fn is_missing(&self, document: &Document) -> bool {
        !self.document_exists(document)
    }

    /// Every library row whose owned copy is gone, so the UI can mark or prune
    /// them without losing the conversation history.
    pub fn missing_documents(&self) -> Result<Vec<Document>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|document| self.is_missing(document))
            .collect())
    }

    /// Remembers the reading position. A 1-based PDF page or an opaque EPUB
    /// locator; the storage layer does not interpret it.
    pub fn save_locator(&self, document_id: &str, locator: Option<&str>) -> Result<()> {
        self.documents.set_locator(document_id, locator, Utc::now())
    }

    pub fn delete(&self, document: &Document) -> Result<()> {
        self.documents.delete(&document.id)?;
        let path = self.document_path(document);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    /// Deletes by id, reporting whether a row existed.
    pub fn delete_by_id(&self, id: &str) -> Result<bool> {
        let Some(document) = self.get(id)? else {
            return Ok(false);
        };
        self.delete(&document)?;
        Ok(true)
    }
}

fn format_from_content_type(content_type: Option<&str>) -> Option<DocumentFormat> {
    let media_type = content_type?
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "application/pdf" => Some(DocumentFormat::Pdf),
        "application/epub+zip" => Some(DocumentFormat::Epub),
        _ => None,
    }
}

fn format_from_url_extension(url: &str) -> Option<DocumentFormat> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let extension = Path::new(path).extension()?.to_str()?;
    DocumentFormat::parse(extension)
}

fn title_from_file_name(file_name: &str) -> Option<String> {
    let trimmed = file_name.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let title = Path::new(trimmed)
        .file_stem()
        .and_then(|stem| stem.to_str())?
        .trim();
    if title.is_empty() {
        None
    } else {
        Some(title.to_owned())
    }
}

fn url_file_stem(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let file_name = path.rsplit('/').next()?;
    title_from_file_name(&percent_decode_lossy(file_name))
}

fn percent_decode_lossy(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
