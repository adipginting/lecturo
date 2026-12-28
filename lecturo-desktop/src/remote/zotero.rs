//! Zotero's Web API: the user's PDF/EPUB attachments and their file downloads.
//!
//! Listing uses `/users/<id>/items?format=json&limit=100` (plus `q` for
//! search). Downloads go through `/items/<key>/file`; Zotero redirects that to
//! signed storage on another host, so redirects are followed manually and the
//! `Zotero-API-Key` header is sent only while the authority matches the
//! original download URL.

use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, LOCATION};
use reqwest::redirect::Policy;
use reqwest::Url;
use serde_json::Value;

use crate::models::DocumentFormat;

use super::http;
use super::url;
use super::{
    sniff_download, RemoteDownload, RemoteError, RemoteItem, RemoteLibrarySource, RemoteResult,
    ZOTERO_SOURCE,
};

/// The public Zotero Web API base URL.
pub const ZOTERO_DEFAULT_BASE_URL: &str = "https://api.zotero.org";
/// The header carrying the per-user API key.
pub const ZOTERO_API_KEY_HEADER: &str = "Zotero-API-Key";
/// The API version header Zotero expects.
pub const ZOTERO_API_VERSION: &str = "3";
const MAX_REDIRECTS: usize = 10;

/// Zotero's Web API for the user's attachment library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoteroSource {
    base_url: String,
    user_id: String,
    api_key: String,
}

impl ZoteroSource {
    /// Uses the public API base (`https://api.zotero.org`).
    pub fn new(user_id: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self::with_base_url(ZOTERO_DEFAULT_BASE_URL, user_id, api_key)
    }

    /// Uses a configurable API base; an empty base falls back to the public one.
    pub fn with_base_url(
        base_url: impl Into<String>,
        user_id: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        let base_url = base_url.into();
        let base_url = base_url.trim().trim_end_matches('/');
        let base_url = if base_url.is_empty() {
            ZOTERO_DEFAULT_BASE_URL.to_owned()
        } else {
            base_url.to_owned()
        };
        Self {
            base_url,
            user_id: user_id.into().trim().to_owned(),
            api_key: api_key.into().trim().to_owned(),
        }
    }

    pub fn id(&self) -> &'static str {
        ZOTERO_SOURCE
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn is_configured(&self) -> bool {
        !self.user_id.is_empty() && !self.api_key.is_empty()
    }

    /// Lists all attachment rows (Zotero has no sub-catalogs).
    pub fn browse(&self, _catalog_url: Option<&str>) -> RemoteResult<Vec<RemoteItem>> {
        self.list(None)
    }

    /// Lists attachments matching `query` via Zotero's `q` parameter.
    pub fn search(&self, query: &str) -> RemoteResult<Vec<RemoteItem>> {
        let query = (!query.trim().is_empty()).then_some(query);
        self.list(query)
    }

    /// Downloads `item`'s file (following signed-storage redirects) and sniffs
    /// the bytes into format + title.
    pub fn download(&self, item: &RemoteItem) -> RemoteResult<RemoteDownload> {
        let url = item
            .download_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .ok_or_else(|| {
                RemoteError::Upstream("This Zotero item has no downloadable file.".to_owned())
            })?;
        let bytes = self.fetch_bytes(url)?;
        sniff_download(item, bytes)
    }

    /// Fetches raw bytes from a Zotero URL, following redirects manually and
    /// never sending the API key to a different host/port (signed storage).
    pub fn fetch_bytes(&self, target: &str) -> RemoteResult<Vec<u8>> {
        let mut current = Url::parse(target.trim()).map_err(|error| {
            RemoteError::Upstream(format!("Zotero download URL is not valid: {error}"))
        })?;
        if !matches!(current.scheme(), "http" | "https") {
            return Err(RemoteError::Upstream(format!(
                "Only http:// and https:// addresses can be downloaded (got {}://).",
                current.scheme()
            )));
        }
        let client = Client::builder()
            .timeout(http::REMOTE_TIMEOUT)
            .connect_timeout(Duration::from_secs(20))
            .redirect(Policy::none())
            .build()
            .map_err(|error| {
                RemoteError::Upstream(format!("Could not start an HTTP client: {error}"))
            })?;
        let original_authority = authority(&current);
        let mut redirects = 0usize;

        loop {
            let send_key = !self.api_key.is_empty() && authority(&current) == original_authority;
            let mut request = client.get(current.clone());
            if send_key {
                request = request
                    .header(ZOTERO_API_KEY_HEADER, self.api_key.as_str())
                    .header("Zotero-API-Version", ZOTERO_API_VERSION);
            }
            let response = request.send().map_err(|error| {
                RemoteError::Upstream(format!("Could not reach Zotero: {error}"))
            })?;
            let status = response.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                let Some(location) = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
                else {
                    return Err(http::status_error("Zotero", status));
                };
                if redirects >= MAX_REDIRECTS {
                    return Err(RemoteError::Upstream(format!(
                        "Zotero download stopped after {MAX_REDIRECTS} redirects."
                    )));
                }
                let next = current.join(&location).map_err(|error| {
                    RemoteError::Upstream(format!("Zotero redirect URL is not valid: {error}"))
                })?;
                if !matches!(next.scheme(), "http" | "https") {
                    return Err(RemoteError::Upstream(format!(
                        "Zotero redirected to an unsupported address ({}://).",
                        next.scheme()
                    )));
                }
                redirects += 1;
                current = next;
                continue;
            }
            if !status.is_success() {
                return Err(http::status_error("Zotero", status));
            }
            return http::read_download(response, "Zotero file");
        }
    }

    fn list(&self, query: Option<&str>) -> RemoteResult<Vec<RemoteItem>> {
        if !self.is_configured() {
            return Err(RemoteError::NotConfigured(
                "Add your Zotero user id and API key in Settings.".to_owned(),
            ));
        }
        let mut target = format!(
            "{}/users/{}/items?format=json&limit=100",
            self.base_url,
            url::path_escape(&self.user_id)
        );
        if let Some(query) = query {
            target.push_str("&q=");
            target.push_str(&url::query_escape(query));
        }
        let client = http::client()?;
        let response = client
            .get(&target)
            .header(ACCEPT, "application/json")
            .header(ZOTERO_API_KEY_HEADER, self.api_key.as_str())
            .header("Zotero-API-Version", ZOTERO_API_VERSION)
            .send()
            .map_err(|error| RemoteError::Upstream(format!("Could not reach Zotero: {error}")))?;
        if !response.status().is_success() {
            return Err(http::status_error("Zotero", response.status()));
        }
        let bytes = http::read_feed(response, "Zotero library")?;
        let body = String::from_utf8_lossy(&bytes);
        let items = parse_zotero_items(&body)?;
        Ok(page_from_zotero_items(
            &items,
            &self.user_id,
            &self.base_url,
        ))
    }
}

impl RemoteLibrarySource for ZoteroSource {
    fn id(&self) -> &'static str {
        ZOTERO_SOURCE
    }

    fn is_configured(&self) -> bool {
        ZoteroSource::is_configured(self)
    }

    fn browse(&self, catalog_url: Option<&str>) -> RemoteResult<Vec<RemoteItem>> {
        ZoteroSource::browse(self, catalog_url)
    }

    fn search(&self, query: &str) -> RemoteResult<Vec<RemoteItem>> {
        ZoteroSource::search(self, query)
    }

    fn download(&self, item: &RemoteItem) -> RemoteResult<RemoteDownload> {
        ZoteroSource::download(self, item)
    }
}

fn authority(url: &Url) -> (Option<String>, Option<u16>) {
    (
        url.host_str().map(str::to_ascii_lowercase),
        url.port_or_known_default(),
    )
}

/// One creator as the Zotero API returns it (single-field `name` or
/// `firstName`/`lastName`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoteroCreator {
    pub name: String,
    pub first_name: String,
    pub last_name: String,
}

/// The `data` object of a Zotero item; only the fields the library lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoteroItemData {
    pub item_type: String,
    pub title: String,
    pub filename: String,
    pub content_type: String,
    pub creators: Vec<ZoteroCreator>,
}

/// One Zotero item with its `key` and `data`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoteroItem {
    pub key: String,
    pub data: ZoteroItemData,
}

/// Parses the `/items?format=json` array strictly: wrong JSON types fail rather
/// than silently dropping fields. `null` or a missing field is an empty string.
pub fn parse_zotero_items(body: &str) -> RemoteResult<Vec<ZoteroItem>> {
    let root: Value = serde_json::from_str(body).map_err(|error| {
        RemoteError::Upstream(format!("Could not parse the Zotero library: {error}"))
    })?;
    parse_zotero_value(&root).map_err(|message| {
        RemoteError::Upstream(format!("Could not parse the Zotero library: {message}"))
    })
}

fn parse_zotero_value(root: &Value) -> Result<Vec<ZoteroItem>, String> {
    if root.is_null() {
        return Ok(Vec::new());
    }
    let array = root
        .as_array()
        .ok_or_else(|| "library is not an array".to_owned())?;
    let mut items = Vec::with_capacity(array.len());
    for raw in array {
        items.push(parse_zotero_item(raw)?);
    }
    Ok(items)
}

fn parse_zotero_item(raw: &Value) -> Result<ZoteroItem, String> {
    if raw.is_null() {
        return Ok(ZoteroItem::default());
    }
    let object = raw
        .as_object()
        .ok_or_else(|| "item is not an object".to_owned())?;
    let key = string_field(object, "key", "item")?;
    let empty = serde_json::Map::new();
    let data = match object.get("data") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return Err("item data is not an object".to_owned()),
    };
    let creators = parse_creators(data.get("creators"))?;
    Ok(ZoteroItem {
        key,
        data: ZoteroItemData {
            item_type: string_field(data, "itemType", "item.data")?,
            title: string_field(data, "title", "item.data")?,
            filename: string_field(data, "filename", "item.data")?,
            content_type: string_field(data, "contentType", "item.data")?,
            creators,
        },
    })
}

fn string_field(
    object: &serde_json::Map<String, Value>,
    name: &str,
    context: &str,
) -> Result<String, String> {
    match object.get(name) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(format!("{context}: {name} is not a string")),
    }
}

fn parse_creators(value: Option<&Value>) -> Result<Vec<ZoteroCreator>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    let array = value
        .as_array()
        .ok_or_else(|| "creators is not an array".to_owned())?;
    let mut creators = Vec::with_capacity(array.len());
    for entry in array {
        if entry.is_null() {
            creators.push(ZoteroCreator::default());
            continue;
        }
        let object = entry
            .as_object()
            .ok_or_else(|| "creator is not an object".to_owned())?;
        creators.push(ZoteroCreator {
            name: string_field(object, "name", "creator")?,
            first_name: string_field(object, "firstName", "creator")?,
            last_name: string_field(object, "lastName", "creator")?,
        });
    }
    Ok(creators)
}

/// Turns parsed Zotero items into attachment rows: PDF/EPUB attachments only,
/// with a title fallback, a creator name, and the `/file` download URL.
pub fn page_from_zotero_items(
    items: &[ZoteroItem],
    user_id: &str,
    base_url: &str,
) -> Vec<RemoteItem> {
    let base_url = base_url.trim().trim_end_matches('/');
    let base_url = if base_url.is_empty() {
        ZOTERO_DEFAULT_BASE_URL
    } else {
        base_url
    };
    let mut out = Vec::new();
    for item in items {
        if !item.data.item_type.eq_ignore_ascii_case("attachment") {
            continue;
        }
        let Some(format) = format_from_name(&item.data.filename, &item.data.content_type) else {
            continue;
        };
        let title = attachment_title(&item.data.title, &item.data.filename, &item.key);
        let author = creator_name(item.data.creators.first());
        let download_url = format!(
            "{base_url}/users/{}/items/{}/file",
            url::path_escape(user_id),
            url::path_escape(&item.key)
        );
        out.push(RemoteItem {
            source: ZOTERO_SOURCE.to_owned(),
            remote_id: item.key.clone(),
            title,
            author,
            format: Some(format),
            download_url: Some(download_url),
            catalog_url: None,
            summary: None,
        });
    }
    out
}

/// The book format for a Zotero attachment's filename or content type.
fn format_from_name(filename: &str, content_type: &str) -> Option<DocumentFormat> {
    let content_type = content_type.trim().to_ascii_lowercase();
    let filename = filename.trim().to_ascii_lowercase();
    if content_type.starts_with("application/epub+zip") || filename.ends_with(".epub") {
        return Some(DocumentFormat::Epub);
    }
    if content_type.starts_with("application/pdf") || filename.ends_with(".pdf") {
        return Some(DocumentFormat::Pdf);
    }
    None
}

fn attachment_title(title: &str, filename: &str, key: &str) -> String {
    let title = title.trim();
    if !title.is_empty() {
        return title.to_owned();
    }
    let base = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .trim();
    let stem = match base.rfind('.') {
        Some(index) if index > 0 => &base[..index],
        _ => base,
    };
    let stem = stem.trim();
    if !stem.is_empty() {
        return stem.to_owned();
    }
    let key = key.trim();
    if key.is_empty() {
        "Untitled".to_owned()
    } else {
        key.to_owned()
    }
}

fn creator_name(creator: Option<&ZoteroCreator>) -> String {
    let Some(creator) = creator else {
        return String::new();
    };
    let name = creator.name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    format!("{} {}", creator.first_name.trim(), creator.last_name.trim())
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::remote::test_support::{MockReply, MockServer};

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    const ZOTERO_ITEMS: &str = r#"[
      {
        "key": "PDFKEY1",
        "data": {
          "itemType": "attachment",
          "title": "Inference Engineering (PDF)",
          "filename": "inference.pdf",
          "contentType": "application/pdf",
          "creators": [{"firstName": "Ada", "lastName": "Lovelace"}]
        }
      },
      {
        "key": "EPUBKEY1",
        "data": {
          "itemType": "attachment",
          "title": "",
          "filename": "meditations.epub",
          "contentType": "application/epub+zip",
          "creators": []
        }
      },
      {
        "key": "NOTE1",
        "data": {"itemType": "note", "title": "A note", "filename": "", "creators": []}
      }
    ]"#;

    fn start_storage() -> MockServer {
        MockServer::start(|request| match request.route() {
            "/storage/PDFKEY1" => MockReply::new(200, "OK", "application/pdf", PDF),
            _ => MockReply::error(404, "Not Found"),
        })
    }

    fn start_api(storage_base: String) -> MockServer {
        MockServer::start(move |request| match request.route() {
            "/users/123/items" => MockReply::json(ZOTERO_ITEMS),
            "/users/123/items/PDFKEY1/file" => MockReply::redirect(
                302,
                "Found",
                &format!("{storage_base}/storage/PDFKEY1?sig=abc"),
            ),
            "/users/123/items/DIRECT/file" => MockReply::new(200, "OK", "application/pdf", PDF),
            "/users/123/items/FAIL/file" => MockReply::error(500, "Internal Server Error"),
            "/users/123/items/BROKEN/file" => MockReply::new(200, "OK", "text/plain", "not a pdf"),
            _ => MockReply::error(404, "Not Found"),
        })
    }

    #[test]
    fn browses_and_searches_attachment_rows_with_the_api_key_header() {
        let storage = start_storage();
        let api = start_api(storage.base_url().to_owned());
        let source =
            ZoteroSource::with_base_url(format!("{}/", api.base_url()), "123", "secret-key");
        assert_eq!(source.id(), "zotero");
        assert_eq!(source.base_url(), api.base_url());
        assert!(source.is_configured());

        let items = source.browse(None).expect("browse");
        assert_eq!(items.len(), 2);
        let pdf = &items[0];
        assert_eq!(pdf.source, "zotero");
        assert_eq!(pdf.remote_id, "PDFKEY1");
        assert_eq!(pdf.title, "Inference Engineering (PDF)");
        assert_eq!(pdf.author, "Ada Lovelace");
        assert_eq!(pdf.format, Some(DocumentFormat::Pdf));
        assert_eq!(
            pdf.download_url,
            Some(api.url("/users/123/items/PDFKEY1/file"))
        );
        assert!(!pdf.is_catalog());
        let epub = &items[1];
        assert_eq!(epub.remote_id, "EPUBKEY1");
        assert_eq!(epub.title, "meditations");
        assert_eq!(epub.author, "");
        assert_eq!(epub.format, Some(DocumentFormat::Epub));

        let request = &api.requests()[0];
        assert_eq!(request.route(), "/users/123/items");
        assert_eq!(request.query(), Some("format=json&limit=100"));
        assert_eq!(request.header("zotero-api-key"), Some("secret-key"));
        assert_eq!(request.header("zotero-api-version"), Some("3"));
        assert_eq!(request.header("accept"), Some("application/json"));

        let searched = source.search("a b&c").expect("search");
        assert_eq!(searched.len(), 2);
        let last = api.requests().last().expect("last request").clone();
        assert_eq!(last.route(), "/users/123/items");
        assert_eq!(last.query(), Some("format=json&limit=100&q=a+b%26c"));
        assert_eq!(last.header("zotero-api-key"), Some("secret-key"));
    }

    #[test]
    fn download_follows_the_redirect_without_leaking_the_key() {
        let storage = start_storage();
        let api = start_api(storage.base_url().to_owned());
        let source = ZoteroSource::with_base_url(api.base_url(), "123", "secret-key");
        let items = source.browse(None).expect("browse");
        let pdf_item = items
            .iter()
            .find(|item| item.remote_id == "PDFKEY1")
            .expect("PDF row");

        let download = source.download(pdf_item).expect("download via redirect");
        assert_eq!(download.title, "Inference Engineering (PDF)");
        assert_eq!(download.format, DocumentFormat::Pdf);
        assert_eq!(download.bytes, PDF);

        let api_requests = api.requests();
        assert_eq!(api_requests.len(), 2);
        assert_eq!(api_requests[1].route(), "/users/123/items/PDFKEY1/file");
        assert_eq!(api_requests[1].header("zotero-api-key"), Some("secret-key"));
        let storage_requests = storage.requests();
        assert_eq!(storage_requests.len(), 1);
        assert_eq!(storage_requests[0].path, "/storage/PDFKEY1?sig=abc");
        assert_eq!(storage_requests[0].header("zotero-api-key"), None);
        assert_eq!(storage_requests[0].header("zotero-api-version"), None);

        let direct_item = RemoteItem {
            source: "zotero".to_owned(),
            remote_id: "DIRECT".to_owned(),
            title: "Direct PDF".to_owned(),
            author: String::new(),
            format: Some(DocumentFormat::Pdf),
            download_url: Some(api.url("/users/123/items/DIRECT/file")),
            catalog_url: None,
            summary: None,
        };
        let direct = source.download(&direct_item).expect("direct download");
        assert_eq!(direct.bytes, PDF);
        let last = api.requests().last().expect("last request").clone();
        assert_eq!(last.route(), "/users/123/items/DIRECT/file");
        assert_eq!(last.header("zotero-api-key"), Some("secret-key"));

        let failing = RemoteItem {
            download_url: Some(api.url("/users/123/items/FAIL/file")),
            ..direct_item.clone()
        };
        let error = source.download(&failing).expect_err("500");
        assert!(matches!(error, RemoteError::Upstream(_)));
        assert!(format!("{error}").contains("500"));

        let broken = RemoteItem {
            download_url: Some(api.url("/users/123/items/BROKEN/file")),
            ..direct_item.clone()
        };
        let error = source.download(&broken).expect_err("not a book");
        assert_eq!(error, RemoteError::NotABook);

        let no_url = RemoteItem {
            download_url: None,
            ..direct_item.clone()
        };
        let error = source.download(&no_url).expect_err("no URL");
        assert!(format!("{error}").contains("no downloadable file"));
    }

    #[test]
    fn reports_unconfigured_sources_and_parse_or_upstream_errors() {
        let no_user = ZoteroSource::new("", "key");
        assert!(!no_user.is_configured());
        let no_key = ZoteroSource::new("123", "");
        assert!(!no_key.is_configured());
        for error in [
            no_user.browse(None).expect_err("browse without user"),
            no_key.search("x").expect_err("search without key"),
        ] {
            assert!(matches!(error, RemoteError::NotConfigured(_)));
            assert!(format!("{error}").contains("Zotero user id and API key"));
        }

        assert_eq!(
            ZoteroSource::new("123", "key").base_url(),
            "https://api.zotero.org"
        );
        assert_eq!(
            ZoteroSource::with_base_url("  ", "123", "key").base_url(),
            "https://api.zotero.org"
        );

        let api = MockServer::start(|request| match request.route() {
            "/users/123/items" => MockReply::new(200, "OK", "application/json", "not json"),
            "/users/123/items/FAIL/file" => MockReply::error(500, "Internal Server Error"),
            _ => MockReply::error(404, "Not Found"),
        });
        let source = ZoteroSource::with_base_url(api.base_url(), "123", "secret-key");
        let error = source.browse(None).expect_err("malformed library");
        assert!(matches!(error, RemoteError::Upstream(_)));
        assert!(format!("{error}").contains("Could not parse the Zotero library"));
        let error = source
            .fetch_bytes(&api.url("/users/123/items/FAIL/file"))
            .expect_err("500");
        assert!(format!("{error}").contains("500"));
        let error = source
            .fetch_bytes("ftp://example.org/book.pdf")
            .expect_err("unsupported scheme");
        assert!(format!("{error}").contains("http"));
    }

    #[test]
    fn parses_items_strictly_and_builds_attachment_rows() {
        assert!(parse_zotero_items("null").expect("null").is_empty());
        assert!(parse_zotero_items("[]").expect("empty array").is_empty());
        assert!(parse_zotero_items("{}").is_err());
        assert!(parse_zotero_items("[\"string\"]").is_err());
        assert!(
            parse_zotero_items(r#"[{"key":"K","data":{"itemType":"attachment","title":5}}]"#)
                .is_err()
        );
        assert!(parse_zotero_items(
            r#"[{"key":"K","data":{"itemType":"attachment","creators":"Ada"}}]"#
        )
        .is_err());

        let parsed = parse_zotero_items(
            r#"[
              {
                "key": "K1",
                "data": {
                  "itemType": "attachment",
                  "title": "  ",
                  "filename": "dir/My Book.pdf",
                  "contentType": "",
                  "creators": [{"name": "  ", "firstName": "Ada", "lastName": "Lovelace"}]
                }
              },
              {
                "key": "K2",
                "data": {
                  "itemType": "attachment",
                  "title": "",
                  "filename": "notes.txt",
                  "contentType": "application/pdf",
                  "creators": [{"name": "Lecturo", "firstName": "", "lastName": ""}]
                }
              },
              {"key": "K3", "data": {"itemType": "note", "title": "A note"}}
            ]"#,
        )
        .expect("valid items");
        let page = page_from_zotero_items(&parsed, "123", "https://api.zotero.org");
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].remote_id, "K1");
        assert_eq!(page[0].title, "My Book");
        assert_eq!(page[0].format, Some(DocumentFormat::Pdf));
        assert_eq!(page[0].author, "Ada Lovelace");
        assert_eq!(
            page[0].download_url.as_deref(),
            Some("https://api.zotero.org/users/123/items/K1/file")
        );
        assert_eq!(page[1].remote_id, "K2");
        assert_eq!(page[1].title, "notes");
        assert_eq!(page[1].format, Some(DocumentFormat::Pdf));
        assert_eq!(page[1].author, "Lecturo");

        assert_eq!(format_from_name("book.pdf", ""), Some(DocumentFormat::Pdf));
        assert_eq!(format_from_name("BOOK.PDF", ""), Some(DocumentFormat::Pdf));
        assert_eq!(
            format_from_name("book.epub", ""),
            Some(DocumentFormat::Epub)
        );
        assert_eq!(
            format_from_name("book.txt", "application/pdf"),
            Some(DocumentFormat::Pdf)
        );
        assert_eq!(
            format_from_name("book", "application/epub+zip"),
            Some(DocumentFormat::Epub)
        );
        assert_eq!(format_from_name("book.txt", "text/plain"), None);
    }
}
