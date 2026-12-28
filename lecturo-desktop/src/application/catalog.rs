//! Remote-library provenance use cases: link a downloaded document to the
//! remote item it came from, list those links, and find the local copy a remote
//! list should mark as downloaded. The network source adapters live under
//! `src/remote/**`; this service owns the local bookkeeping they call into.

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;

use crate::models::{Document, DocumentFormat, DocumentSource};
use crate::ports::ProvenanceRepository;

use super::library::LibraryService;

pub struct CatalogService {
    provenance: Arc<dyn ProvenanceRepository>,
    library: Arc<LibraryService>,
}

impl CatalogService {
    pub fn new(provenance: Arc<dyn ProvenanceRepository>, library: Arc<LibraryService>) -> Self {
        Self {
            provenance,
            library,
        }
    }

    /// Every linked remote item, as `"source\u{1f}remote_id"`.
    pub fn downloaded_keys(&self) -> Result<HashSet<String>> {
        self.provenance.provenance_keys()
    }

    /// The local document a remote item was downloaded into, if any.
    pub fn find_document_id(&self, source: &str, remote_id: &str) -> Result<Option<String>> {
        self.provenance.find_provenance_document(source, remote_id)
    }

    pub fn list(&self) -> Result<Vec<DocumentSource>> {
        self.provenance.list_provenance(None)
    }

    pub fn list_for_document(&self, document_id: &str) -> Result<Vec<DocumentSource>> {
        self.provenance.list_provenance(Some(document_id))
    }

    /// Records where an already-stored document came from.
    pub fn link(
        &self,
        document_id: &str,
        source: &str,
        remote_id: &str,
        url: &str,
        title: &str,
    ) -> Result<String> {
        self.provenance
            .add_provenance(document_id, source, remote_id, url, title)
    }

    /// Stores downloaded bytes in the local library and records the provenance
    /// in one step, so a caller cannot forget the link (C# `CatalogService`).
    #[allow(clippy::too_many_arguments)]
    pub fn import_downloaded(
        &self,
        source: &str,
        remote_id: &str,
        url: &str,
        title: &str,
        bytes: &[u8],
        suggested_format: Option<DocumentFormat>,
    ) -> Result<Document> {
        let document = self
            .library
            .import_downloaded(title, bytes, suggested_format)?;
        self.link(&document.id, source, remote_id, url, title)?;
        Ok(document)
    }
}
