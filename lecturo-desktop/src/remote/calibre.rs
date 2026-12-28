//! Calibre's Content Server, over its OPDS (Atom/XML) catalog.
//!
//! Browse starts at `<base>/opds` and follows sub-catalog links. Search uses
//! the catalog's OpenSearch description template when it declares one, and
//! falls back to `/opds/search/<query>` when it does not.

use reqwest::header::ACCEPT;

use crate::models::DocumentFormat;

use super::http;
use super::url;
use super::xml::{self, XmlNode};
use super::{
    sniff_download, RemoteDownload, RemoteError, RemoteItem, RemoteLibrarySource, RemoteResult,
    CALIBRE_SOURCE,
};

const OPDS_ACCEPT: &str = "application/atom+xml, application/xml";
const OPENSEARCH_ACCEPT: &str = "application/opensearchdescription+xml, application/xml";

/// Calibre's OPDS content server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalibreSource {
    base_url: String,
    username: String,
    password: String,
}

impl CalibreSource {
    /// `base_url` is the Content Server root; `username`/`password` enable
    /// HTTP Basic auth (sent whenever a username is configured).
    pub fn new(
        base_url: impl Into<String>,
        username: Option<&str>,
        password: Option<&str>,
    ) -> Self {
        let base_url = base_url.into();
        Self {
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            username: username.unwrap_or_default().trim().to_owned(),
            password: password.unwrap_or_default().to_owned(),
        }
    }

    pub fn id(&self) -> &'static str {
        CALIBRE_SOURCE
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn is_configured(&self) -> bool {
        !self.base_url.is_empty()
    }

    /// Lists a catalog: the root feed when `catalog_url` is `None`, otherwise a
    /// sub-catalog URL or path relative to the base URL. The result includes
    /// acquisition rows (one per supported format) and catalog rows.
    pub fn browse(&self, catalog_url: Option<&str>) -> RemoteResult<Vec<RemoteItem>> {
        let target = match catalog_url.map(str::trim).filter(|url| !url.is_empty()) {
            Some(url) if is_http_url(url) => url.to_owned(),
            Some(path) => format!("{}/{}", self.require_base()?, path.trim_start_matches('/')),
            None => format!("{}/opds", self.require_base()?),
        };
        let (xml_text, final_url) = self.get_xml(&target, OPDS_ACCEPT)?;
        parse_opds_feed(&xml_text, &final_url)
    }

    /// Searches through the OPDS search link's OpenSearch template. When the
    /// feed declares no usable template the `/opds/search/<escaped query>`
    /// endpoint is tried.
    pub fn search(&self, query: &str) -> RemoteResult<Vec<RemoteItem>> {
        let base = self.require_base()?.to_owned();
        let root_url = format!("{base}/opds");
        let (root_xml, root_final_url) = self.get_xml(&root_url, OPDS_ACCEPT)?;
        let root = xml::parse(&root_xml).map_err(parse_error)?;
        let search_href = root
            .children_named("link")
            .find(|link| {
                link.attribute("rel")
                    .is_some_and(|rel| rel.trim().eq_ignore_ascii_case("search"))
            })
            .and_then(|link| link.attribute("href"))
            .map(str::trim)
            .filter(|href| !href.is_empty())
            .map(str::to_owned);

        let mut search_url = None;
        if let Some(href) = search_href {
            if href.contains("{searchTerms}") {
                search_url = Some(url::resolve_url(
                    &root_final_url,
                    &substitute_search_terms(&href, query),
                ));
            } else {
                let descriptor_url = url::resolve_url(&root_final_url, &href);
                if let Some((template, template_base)) = self.fetch_search_template(&descriptor_url)
                {
                    search_url = Some(url::resolve_url(
                        &template_base,
                        &substitute_search_terms(&template, query),
                    ));
                }
            }
        }
        let search_url =
            search_url.unwrap_or_else(|| format!("{base}/opds/search/{}", url::path_escape(query)));
        let (xml_text, final_url) = self.get_xml(&search_url, OPDS_ACCEPT)?;
        parse_opds_feed(&xml_text, &final_url)
    }

    /// Downloads `item`'s file and sniffs it into format + title.
    pub fn download(&self, item: &RemoteItem) -> RemoteResult<RemoteDownload> {
        let url = item
            .download_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .ok_or_else(|| {
                RemoteError::Upstream("This catalog entry has nothing to download.".to_owned())
            })?;
        let bytes = self.fetch_bytes(url)?;
        sniff_download(item, bytes)
    }

    /// Fetches raw bytes from a Calibre catalog URL, with Basic auth when
    /// configured.
    pub fn fetch_bytes(&self, target: &str) -> RemoteResult<Vec<u8>> {
        let client = http::client()?;
        let mut request = client.get(target);
        if !self.username.is_empty() {
            request = request.basic_auth(&self.username, Some(&self.password));
        }
        let response = request.send().map_err(|error| {
            RemoteError::Upstream(format!("Could not reach the Calibre server: {error}"))
        })?;
        if !response.status().is_success() {
            return Err(http::status_error("Calibre", response.status()));
        }
        http::read_download(response, "Calibre file")
    }

    fn require_base(&self) -> RemoteResult<&str> {
        if self.base_url.is_empty() {
            Err(RemoteError::NotConfigured(
                "Set the Calibre Content Server URL in Settings.".to_owned(),
            ))
        } else {
            Ok(&self.base_url)
        }
    }

    fn get_xml(&self, target: &str, accept: &str) -> RemoteResult<(String, String)> {
        let client = http::client()?;
        let mut request = client.get(target).header(ACCEPT, accept);
        if !self.username.is_empty() {
            request = request.basic_auth(&self.username, Some(&self.password));
        }
        let response = request.send().map_err(|error| {
            RemoteError::Upstream(format!("Could not reach the Calibre server: {error}"))
        })?;
        if !response.status().is_success() {
            return Err(http::status_error("Calibre", response.status()));
        }
        let final_url = response.url().to_string();
        let bytes = http::read_feed(response, "Calibre catalog")?;
        Ok((String::from_utf8_lossy(&bytes).into_owned(), final_url))
    }

    /// Fetches the OpenSearch description at `descriptor_url` and returns its
    /// first Atom/XML `<Url template>` (with the descriptor's final URL as the
    /// base to resolve against). Any failure is `None` so search can fall back.
    fn fetch_search_template(&self, descriptor_url: &str) -> Option<(String, String)> {
        let (xml_text, final_url) = self.get_xml(descriptor_url, OPENSEARCH_ACCEPT).ok()?;
        let root = xml::parse(&xml_text).ok()?;
        let mut fallback = None;
        for url_node in root.children_named("Url") {
            let Some(template) = url_node
                .attribute("template")
                .map(str::trim)
                .filter(|template| template.contains("{searchTerms}"))
            else {
                continue;
            };
            let media_type = url_node.attribute("type").unwrap_or_default();
            let media_type = media_type.to_ascii_lowercase();
            if media_type.contains("atom") || media_type.contains("xml") {
                return Some((template.to_owned(), final_url));
            }
            if fallback.is_none() {
                fallback = Some((template.to_owned(), final_url.clone()));
            }
        }
        fallback
    }
}

impl RemoteLibrarySource for CalibreSource {
    fn id(&self) -> &'static str {
        CALIBRE_SOURCE
    }

    fn is_configured(&self) -> bool {
        CalibreSource::is_configured(self)
    }

    fn browse(&self, catalog_url: Option<&str>) -> RemoteResult<Vec<RemoteItem>> {
        CalibreSource::browse(self, catalog_url)
    }

    fn search(&self, query: &str) -> RemoteResult<Vec<RemoteItem>> {
        CalibreSource::search(self, query)
    }

    fn download(&self, item: &RemoteItem) -> RemoteResult<RemoteDownload> {
        CalibreSource::download(self, item)
    }
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn substitute_search_terms(template: &str, query: &str) -> String {
    template.replace("{searchTerms}", &url::query_escape(query))
}

fn parse_error(error: String) -> RemoteError {
    RemoteError::Upstream(format!("Could not parse the Calibre catalog: {error}"))
}

/// Parses an OPDS (Atom) feed into rows: one row per supported acquisition
/// format, or one catalog row for an entry that links to a sub-catalog.
pub fn parse_opds_feed(xml_text: &str, feed_url: &str) -> RemoteResult<Vec<RemoteItem>> {
    let root = xml::parse(xml_text).map_err(parse_error)?;
    Ok(items_from_feed(&root, feed_url))
}

fn items_from_feed(root: &XmlNode, feed_url: &str) -> Vec<RemoteItem> {
    let mut items = Vec::new();
    for entry in root.children_named("entry") {
        let title = entry
            .child("title")
            .map(XmlNode::text_trimmed)
            .filter(|title| !title.is_empty())
            .unwrap_or("Untitled");
        let author = entry
            .child("author")
            .and_then(|author| author.child("name"))
            .map(XmlNode::text_trimmed)
            .unwrap_or("");
        let id = entry
            .child("id")
            .map(XmlNode::text_trimmed)
            .filter(|id| !id.is_empty())
            .unwrap_or(title);
        let summary = entry
            .child("content")
            .map(XmlNode::text_trimmed)
            .filter(|summary| !summary.is_empty())
            .or_else(|| {
                entry
                    .child("summary")
                    .map(XmlNode::text_trimmed)
                    .filter(|summary| !summary.is_empty())
            })
            .map(str::to_owned);

        let links: Vec<&XmlNode> = entry.children_named("link").collect();
        let mut formats: Vec<DocumentFormat> = Vec::new();
        let mut produced = 0usize;
        let mut catalog_href: Option<&str> = None;
        for link in &links {
            let rel = link.attribute("rel").unwrap_or_default();
            let rel_lower = rel.to_ascii_lowercase();
            let media_type = link.attribute("type").unwrap_or_default();
            let Some(href) = link
                .attribute("href")
                .map(str::trim)
                .filter(|href| !href.is_empty())
            else {
                continue;
            };
            if rel_lower.contains("acquisition") {
                let Some(format) = format_from_link(media_type, href) else {
                    continue;
                };
                if formats.contains(&format) {
                    continue;
                }
                formats.push(format);
                items.push(RemoteItem {
                    source: CALIBRE_SOURCE.to_owned(),
                    remote_id: format!("{id}#{}", format.as_str()),
                    title: title.to_owned(),
                    author: author.to_owned(),
                    format: Some(format),
                    download_url: Some(url::resolve_url(feed_url, href)),
                    catalog_url: None,
                    summary: summary.clone(),
                });
                produced += 1;
                continue;
            }
            if catalog_href.is_none() {
                let is_subsection = rel_lower.contains("subsection");
                let is_related_feed = (media_type.to_ascii_lowercase().contains("atom+xml"))
                    && (rel_lower.is_empty() || rel_lower == "related" || rel_lower == "alternate");
                if is_subsection || is_related_feed {
                    catalog_href = Some(href);
                }
            }
        }
        if produced > 0 {
            continue;
        }
        let catalog_href = catalog_href.or_else(|| {
            links
                .iter()
                .find(|link| {
                    let media_type = link.attribute("type").unwrap_or_default();
                    let rel = link.attribute("rel").unwrap_or_default();
                    media_type.to_ascii_lowercase().contains("atom+xml")
                        && !rel.to_ascii_lowercase().contains("acquisition")
                })
                .and_then(|link| link.attribute("href"))
                .map(str::trim)
                .filter(|href| !href.is_empty())
        });
        if let Some(href) = catalog_href {
            items.push(RemoteItem {
                source: CALIBRE_SOURCE.to_owned(),
                remote_id: id.to_owned(),
                title: title.to_owned(),
                author: author.to_owned(),
                format: None,
                download_url: None,
                catalog_url: Some(url::resolve_url(feed_url, href)),
                summary,
            });
        }
    }
    items
}

fn format_from_link(media_type: &str, href: &str) -> Option<DocumentFormat> {
    let media_type = media_type.trim().to_ascii_lowercase();
    if !media_type.is_empty() {
        if media_type.contains("epub") {
            return Some(DocumentFormat::Epub);
        }
        if media_type.contains("pdf") {
            return Some(DocumentFormat::Pdf);
        }
        return None;
    }
    let path = href
        .split(['?', '#'])
        .next()
        .unwrap_or(href)
        .to_ascii_lowercase();
    if path.ends_with(".epub") {
        Some(DocumentFormat::Epub)
    } else if path.ends_with(".pdf") {
        Some(DocumentFormat::Pdf)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    use crate::remote::test_support::{MockReply, MockServer};

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    const ROOT_FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Calibre Library</title>
  <link rel="search" type="application/atom+xml" href="/opds/search?q={searchTerms}"/>
  <entry>
    <title>Inference Engineering</title>
    <id>book:1</id>
    <author><name>Ada Lovelace</name></author>
    <content type="text">A book about inference.</content>
    <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/1"/>
    <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/1"/>
    <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/1-copy"/>
    <link rel="subsection" type="application/atom+xml" href="/opds/series/1"/>
  </entry>
  <entry>
    <title>Series: Talks</title>
    <id>cat:1</id>
    <link rel="subsection" type="application/atom+xml" href="/opds/series/1"/>
  </entry>
  <entry>
    <title>Unsupported format</title>
    <id>book:3</id>
    <link rel="http://opds-spec.org/acquisition" type="application/x-mobipocket-ebook" href="/get/mobi/3"/>
  </entry>
</feed>"#;

    const SEARCH_FEED: &str = r#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Search results</title>
  <entry>
    <title>Meditations</title>
    <id>book:2</id>
    <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/2"/>
  </entry>
</feed>"#;

    const SERIES_FEED: &str = r#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Series: Talks</title>
  <entry>
    <title>Talk One</title>
    <id>book:9</id>
    <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/9"/>
  </entry>
</feed>"#;

    fn source(server: &MockServer) -> CalibreSource {
        CalibreSource::new(format!("{}/", server.base_url()), None, None)
    }

    #[test]
    fn browses_formats_and_catalog_rows_with_relative_links() {
        let epub_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../spec/fixtures/files/minimal.epub");
        let epub = std::fs::read(epub_path).expect("read minimal epub");
        let server = MockServer::start(move |request| match request.route() {
            "/opds" => MockReply::xml(ROOT_FEED),
            "/opds/series/1" => MockReply::xml(SERIES_FEED),
            "/get/epub/1" => MockReply::new(200, "OK", "application/epub+zip", epub.clone()),
            "/get/pdf/1" => MockReply::new(200, "OK", "application/pdf", PDF),
            _ => MockReply::error(404, "Not Found"),
        });
        let source = source(&server);
        assert_eq!(source.id(), "calibre");
        assert!(source.is_configured());

        let items = source.browse(None).expect("browse root");
        assert_eq!(items.len(), 3);
        let epub = &items[0];
        assert_eq!(epub.source, "calibre");
        assert_eq!(epub.remote_id, "book:1#epub");
        assert_eq!(epub.title, "Inference Engineering");
        assert_eq!(epub.author, "Ada Lovelace");
        assert_eq!(epub.format, Some(DocumentFormat::Epub));
        assert_eq!(
            epub.download_url.as_deref(),
            Some(server.url("/get/epub/1").as_str())
        );
        assert_eq!(epub.catalog_url, None);
        assert_eq!(epub.summary.as_deref(), Some("A book about inference."));
        assert!(!epub.is_catalog());
        assert_eq!(epub.format_label(), "EPUB");
        assert_eq!(epub.meta(), "Ada Lovelace \u{00b7} EPUB");
        assert_eq!(epub.initial(), "I");

        let pdf = &items[1];
        assert_eq!(pdf.remote_id, "book:1#pdf");
        assert_eq!(pdf.format, Some(DocumentFormat::Pdf));
        assert_eq!(
            pdf.download_url.as_deref(),
            Some(server.url("/get/pdf/1").as_str())
        );

        let catalog = &items[2];
        assert_eq!(catalog.remote_id, "cat:1");
        assert_eq!(catalog.title, "Series: Talks");
        assert_eq!(catalog.format, None);
        assert_eq!(catalog.download_url, None);
        assert_eq!(
            catalog.catalog_url.as_deref(),
            Some(server.url("/opds/series/1").as_str())
        );
        assert!(catalog.is_catalog());
        assert_eq!(catalog.format_label(), "Catalog");
        assert_eq!(catalog.meta(), "Catalog");
        assert!(!items.iter().any(|item| item.title == "Unsupported format"));

        let requests = server.requests();
        assert_eq!(requests[0].path, "/opds");
        assert_eq!(
            requests[0].header("accept"),
            Some("application/atom+xml, application/xml")
        );
        assert_eq!(requests[0].header("authorization"), None);

        let relative = source
            .browse(Some("/opds/series/1"))
            .expect("relative sub-catalog");
        assert_eq!(relative.len(), 1);
        assert_eq!(relative[0].title, "Talk One");
        assert_eq!(relative[0].format, Some(DocumentFormat::Pdf));
        assert_eq!(
            relative[0].download_url.as_deref(),
            Some(server.url("/get/pdf/9").as_str())
        );

        let absolute_url = server.url("/opds/series/1");
        let absolute = source
            .browse(Some(&absolute_url))
            .expect("absolute sub-catalog");
        assert_eq!(absolute.len(), 1);
        assert_eq!(absolute[0].remote_id, "book:9#pdf");
        assert_eq!(
            server.paths(),
            ["/opds", "/opds/series/1", "/opds/series/1"]
        );
    }

    #[test]
    fn search_uses_a_direct_template_and_encodes_the_query() {
        let server = MockServer::start(|request| match request.route() {
            "/opds" => MockReply::xml(ROOT_FEED),
            "/opds/search" => MockReply::xml(SEARCH_FEED),
            _ => MockReply::error(404, "Not Found"),
        });
        let items = source(&server).search("a b&c").expect("search");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Meditations");
        assert_eq!(items[0].remote_id, "book:2#epub");
        assert_eq!(server.paths(), ["/opds", "/opds/search?q=a+b%26c"]);
    }

    #[test]
    fn search_fetches_the_open_search_descriptor_and_falls_back_without_one() {
        let root_no_template = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
          <title>Calibre</title>
          <link rel="search" type="application/atom+xml" href="/opds/search"/>
        </feed>"#;
        let descriptor = r#"<?xml version="1.0"?>
<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
  <ShortName>Calibre</ShortName>
  <Url type="application/atom+xml" template="/opds/search?q={searchTerms}"/>
</OpenSearchDescription>"#;
        let server = MockServer::start(move |request| match (request.route(), request.query()) {
            ("/opds", _) => MockReply::xml(root_no_template),
            ("/opds/search", Some(_)) => MockReply::xml(SEARCH_FEED),
            ("/opds/search", None) => MockReply::xml(descriptor),
            _ => MockReply::error(404, "Not Found"),
        });
        let items = source(&server).search("a b").expect("descriptor search");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Meditations");
        assert_eq!(
            server.paths(),
            ["/opds", "/opds/search", "/opds/search?q=a+b"]
        );
        assert_eq!(
            server.requests()[1].header("accept"),
            Some("application/opensearchdescription+xml, application/xml")
        );

        let root_without_search = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
          <title>Calibre</title>
        </feed>"#;
        let fallback_server = MockServer::start(move |request| match request.route() {
            "/opds" => MockReply::xml(root_without_search),
            "/opds/search/a%20b" => MockReply::xml(SEARCH_FEED),
            _ => MockReply::error(404, "Not Found"),
        });
        let items = source(&fallback_server)
            .search("a b")
            .expect("fallback search");
        assert_eq!(items.len(), 1);
        assert_eq!(fallback_server.paths(), ["/opds", "/opds/search/a%20b"]);
    }

    #[test]
    fn sends_basic_auth_downloads_bytes_and_maps_errors() {
        let expected_auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode("reader:secret")
        );
        let expected_for_server = expected_auth.clone();
        let private_feed = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
          <title>Private</title>
          <entry><title>Private Book</title><id>book:4</id>
            <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/1"/>
          </entry>
        </feed>"#;
        let server = MockServer::start(move |request| match request.route() {
            "/private/opds" | "/get/pdf/1" => {
                if request.header("authorization") != Some(expected_for_server.as_str()) {
                    return MockReply::error(401, "Unauthorized");
                }
                if request.route() == "/get/pdf/1" {
                    MockReply::new(200, "OK", "application/pdf", PDF)
                } else {
                    MockReply::xml(private_feed)
                }
            }
            "/notabook" => MockReply::new(200, "OK", "text/html", "<html></html>"),
            "/bad" => MockReply::error(500, "Internal Server Error"),
            "/broken" => MockReply::xml("<feed><title>broken"),
            _ => MockReply::error(404, "Not Found"),
        });
        let source = CalibreSource::new(server.base_url(), Some("reader"), Some("secret"));
        let items = source
            .browse(Some("/private/opds"))
            .expect("authenticated browse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Private Book");

        let item = RemoteItem {
            source: "calibre".to_owned(),
            remote_id: "book:4#pdf".to_owned(),
            title: "Private Book".to_owned(),
            author: String::new(),
            format: Some(DocumentFormat::Pdf),
            download_url: Some(server.url("/get/pdf/1")),
            catalog_url: None,
            summary: None,
        };
        let download = source.download(&item).expect("download");
        assert_eq!(download.title, "Private Book");
        assert_eq!(download.format, DocumentFormat::Pdf);
        assert_eq!(download.bytes, PDF);
        let requests = server.requests();
        assert_eq!(
            requests[0].header("authorization"),
            Some(expected_auth.as_str())
        );
        assert_eq!(
            requests[1].header("authorization"),
            Some(expected_auth.as_str())
        );

        let no_url = RemoteItem {
            download_url: None,
            ..item.clone()
        };
        let error = source.download(&no_url).expect_err("no download URL");
        assert!(format!("{error}").contains("nothing to download"));

        let not_a_book = RemoteItem {
            download_url: Some(server.url("/notabook")),
            ..item.clone()
        };
        let error = source.download(&not_a_book).expect_err("not a book");
        assert_eq!(error, RemoteError::NotABook);

        let unauthenticated = CalibreSource::new(server.base_url(), None, None);
        let error = unauthenticated
            .browse(Some("/private/opds"))
            .expect_err("401");
        assert!(matches!(error, RemoteError::Upstream(_)));
        assert!(format!("{error}").contains("401"));
        assert_eq!(
            server.requests().last().unwrap().header("authorization"),
            None
        );

        let error = unauthenticated.browse(Some("/bad")).expect_err("500");
        assert!(format!("{error}").contains("500"));
        let error = unauthenticated.browse(Some("/missing")).expect_err("404");
        assert!(format!("{error}").contains("404"));
        let error = unauthenticated
            .browse(Some("/broken"))
            .expect_err("malformed feed");
        assert!(format!("{error}").contains("Could not parse the Calibre catalog"));
    }

    #[test]
    fn reports_an_unconfigured_source_with_a_clear_message() {
        let unconfigured = CalibreSource::new("", None, None);
        assert!(!unconfigured.is_configured());
        for error in [
            unconfigured.browse(None).expect_err("browse"),
            unconfigured.search("x").expect_err("search"),
        ] {
            assert!(matches!(error, RemoteError::NotConfigured(_)));
            assert!(format!("{error}").contains("Calibre Content Server URL"));
        }
    }

    #[test]
    fn parses_namespace_prefixed_feeds_and_decodes_entities() {
        let feed = r#"<?xml version="1.0"?>
        <atom:feed xmlns:atom="http://www.w3.org/2005/Atom">
          <atom:title>Prefixed</atom:title>
          <atom:entry>
            <atom:title>Tom &amp; Jerry</atom:title>
            <atom:id>book:7</atom:id>
            <atom:author><atom:name>Grace Hopper</atom:name></atom:author>
            <atom:link rel="http://opds-spec.org/acquisition" type="application/pdf; charset=binary" href="files/book.pdf"/>
          </atom:entry>
        </atom:feed>"#;
        let items = parse_opds_feed(feed, "http://calibre.test/opds").expect("parse feed");
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.remote_id, "book:7#pdf");
        assert_eq!(item.title, "Tom & Jerry");
        assert_eq!(item.author, "Grace Hopper");
        assert_eq!(item.format, Some(DocumentFormat::Pdf));
        assert_eq!(
            item.download_url.as_deref(),
            Some("http://calibre.test/files/book.pdf")
        );
        assert_eq!(item.source, "calibre");
    }
}
