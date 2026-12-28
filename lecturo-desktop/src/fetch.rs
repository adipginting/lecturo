//! URL document import.
//!
//! Fetches a URL and judges the payload by its bytes, never by its URL or
//! Content-Type. When the URL answers with an HTML "download page" instead of
//! the file (meta refresh or a link to a `.pdf`/`.epub`), the page is followed,
//! at most [`MAX_DOWNLOAD_HOPS`] times, and relative links resolve against the
//! page that carried them.

use std::io::Read;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use lecturo_domain::{detect_format, is_web_page, ImportFormat};
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, USER_AGENT};
use reqwest::Url;

use crate::models::DocumentFormat;

/// Per-request timeout for one hop of the download.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
/// How many HTML download pages may be followed before giving up.
pub const MAX_DOWNLOAD_HOPS: usize = 3;
/// The largest document that may be downloaded (256 MiB).
pub const MAX_DOCUMENT_BYTES: usize = 256 * 1024 * 1024;

const USER_AGENT_VALUE: &str = "Lecturo/1.0 (desktop)";

/// What a successful URL fetch produced, after download pages were followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedDocument {
    pub title: String,
    pub format: DocumentFormat,
    pub bytes: Vec<u8>,
    /// The URL that finally answered with the book (after redirects/hops).
    pub final_url: String,
}

/// Fetches a document from `url` with a fresh blocking HTTP client.
pub fn fetch_document(url: &str) -> Result<FetchedDocument> {
    let client = Client::builder()
        .timeout(FETCH_TIMEOUT)
        .connect_timeout(Duration::from_secs(20))
        .build()
        .context("building the download client")?;
    fetch_document_with(&client, url)
}

/// Fetches a document from `url` with a caller-provided client. Each hop uses
/// [`FETCH_TIMEOUT`], whatever timeout the client was built with.
pub fn fetch_document_with(client: &Client, url: &str) -> Result<FetchedDocument> {
    let mut current = parse_http_url(url)?;
    let mut hops_followed = 0usize;

    loop {
        let response = client
            .get(current.clone())
            .timeout(FETCH_TIMEOUT)
            .header(USER_AGENT, USER_AGENT_VALUE)
            .send()
            .map_err(|error| anyhow!("Could not download {current}: {error}"))?;

        let status = response.status();
        if !status.is_success() {
            bail!("The server answered HTTP {status} for {current}.");
        }
        let final_url = response.url().clone();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let content_disposition = response
            .headers()
            .get(CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);

        if let Some(length) = response.content_length() {
            if length > MAX_DOCUMENT_BYTES as u64 {
                bail!(
                    "The download is too large ({} MiB; the limit is {} MiB).",
                    length / (1024 * 1024),
                    MAX_DOCUMENT_BYTES / (1024 * 1024)
                );
            }
        }
        let mut bytes = Vec::new();
        response
            .take(MAX_DOCUMENT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| anyhow!("Could not read the download from {final_url}: {error}"))?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            bail!(
                "The download is too large (the limit is {} MiB).",
                MAX_DOCUMENT_BYTES / (1024 * 1024)
            );
        }

        let title = title_from_url(&final_url, content_disposition.as_deref());
        if let Some(format) = format_from_bytes(&bytes) {
            return Ok(FetchedDocument {
                title,
                format,
                bytes,
                final_url: final_url.to_string(),
            });
        }

        let looks_like_html = content_type
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().contains("html"))
            || is_web_page(&bytes);
        if looks_like_html {
            if let Some(next) = find_download_link(&bytes, &final_url) {
                if hops_followed >= MAX_DOWNLOAD_HOPS {
                    bail!(
                        "\u{201c}{title}\u{201d} is not a PDF or EPUB \u{2014} the download page still \
                         pointed elsewhere after {MAX_DOWNLOAD_HOPS} hops."
                    );
                }
                hops_followed += 1;
                current = next;
                continue;
            }
            bail!(
                "\u{201c}{title}\u{201d} is not a PDF or EPUB \u{2014} the URL returned a web page, \
                 not a document."
            );
        }
        bail!(
            "\u{201c}{title}\u{201d} is not a PDF or EPUB (the downloaded bytes are not a book)."
        );
    }
}

fn parse_http_url(raw: &str) -> Result<Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        bail!("Enter a URL to download.");
    }
    let url =
        Url::parse(raw).with_context(|| format!("\u{201c}{raw}\u{201d} is not a valid URL."))?;
    ensure_http_url(&url)?;
    Ok(url)
}

fn ensure_http_url(url: &Url) -> Result<()> {
    match url.scheme() {
        "http" | "https" => Ok(()),
        scheme => bail!("Only http:// and https:// addresses can be downloaded (got {scheme}://)."),
    }
}

fn format_from_bytes(bytes: &[u8]) -> Option<DocumentFormat> {
    match detect_format(bytes)? {
        ImportFormat::Pdf => Some(DocumentFormat::Pdf),
        ImportFormat::Epub => Some(DocumentFormat::Epub),
    }
}

/// Finds the next link on an HTML download page. A meta refresh wins over a
/// `.pdf`/`.epub` link; relative links resolve against `base`.
fn find_download_link(bytes: &[u8], base: &Url) -> Option<Url> {
    let html = String::from_utf8_lossy(bytes);
    let mut refresh_candidates = Vec::new();
    let mut link_candidates = Vec::new();

    for tag in html_tags(&html) {
        let Some((name, attributes)) = parse_tag(tag) else {
            continue;
        };
        match name.as_str() {
            "meta" => {
                let http_equiv = attribute_value(&attributes, "http-equiv").unwrap_or_default();
                let content = attribute_value(&attributes, "content").unwrap_or_default();
                if http_equiv.trim().eq_ignore_ascii_case("refresh") {
                    if let Some(href) = refresh_url(content) {
                        if let Some(url) = resolve_http_link(base, &href) {
                            refresh_candidates.push(url);
                        }
                    }
                } else if is_book_href(content) {
                    if let Some(url) = resolve_http_link(base, content) {
                        link_candidates.push(url);
                    }
                }
            }
            "a" => {
                if let Some(href) = attribute_value(&attributes, "href") {
                    if is_book_href(href) {
                        if let Some(url) = resolve_http_link(base, href) {
                            link_candidates.push(url);
                        }
                    }
                }
            }
            "link" => {
                let href = attribute_value(&attributes, "href");
                let media_type = attribute_value(&attributes, "type").unwrap_or_default();
                let is_book_type = media_type
                    .to_ascii_lowercase()
                    .starts_with("application/pdf")
                    || media_type
                        .to_ascii_lowercase()
                        .starts_with("application/epub+zip");
                if let Some(href) = href {
                    if is_book_href(href) || is_book_type {
                        if let Some(url) = resolve_http_link(base, href) {
                            link_candidates.push(url);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    refresh_candidates
        .into_iter()
        .next()
        .or_else(|| link_candidates.into_iter().next())
}

fn resolve_http_link(base: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let resolved = base.join(href).ok()?;
    if matches!(resolved.scheme(), "http" | "https") {
        Some(resolved)
    } else {
        None
    }
}

fn is_book_href(href: &str) -> bool {
    let without_query = href.trim().split(['?', '#']).next().unwrap_or_default();
    let lower = without_query.to_ascii_lowercase();
    lower.ends_with(".pdf") || lower.ends_with(".epub")
}

/// The `url=` target of a meta refresh `content` value, if it has one.
fn refresh_url(content: &str) -> Option<String> {
    let lower = content.to_ascii_lowercase();
    let mut from = 0;
    while let Some(position) = lower[from..].find("url") {
        let start = from + position;
        let boundary = start == 0
            || !content[..start]
                .chars()
                .next_back()
                .is_some_and(|character| character.is_ascii_alphanumeric());
        let after = start + 3;
        if boundary {
            let rest = content[after..].trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let rest = rest.trim_start();
                let value = match rest.chars().next() {
                    Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or_default(),
                    _ => rest
                        .split([';', ' ', '\t', '\r', '\n', '>'])
                        .next()
                        .unwrap_or_default(),
                };
                let value = value
                    .trim()
                    .trim_matches(|character| character == '"' || character == '\'');
                if !value.is_empty() {
                    return Some(html_unescape(value));
                }
            }
        }
        from = after;
        if from >= lower.len() {
            break;
        }
    }
    None
}

/// Yields the text between `<` and `>` of each start/self-closing tag, skipping
/// comments, closing tags, doctype declarations, and processing instructions.
fn html_tags(html: &str) -> Vec<&str> {
    let bytes = html.as_bytes();
    let mut tags = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let Some(offset) = bytes[index..].iter().position(|byte| *byte == b'<') else {
            break;
        };
        let start = index + offset;
        if start + 1 >= bytes.len() {
            break;
        }
        let next = bytes[start + 1];
        if next == b'!' || next == b'?' || next == b'/' {
            index = start + 2;
            continue;
        }
        let mut end = start + 1;
        let mut quote: Option<u8> = None;
        while end < bytes.len() {
            let byte = bytes[end];
            match quote {
                Some(active) if byte == active => quote = None,
                Some(_) => {}
                None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                None if byte == b'>' => break,
                None => {}
            }
            end += 1;
        }
        if end >= bytes.len() {
            break;
        }
        tags.push(&html[start + 1..end]);
        index = end + 1;
    }
    tags
}

fn parse_tag(tag: &str) -> Option<(String, Vec<(String, String)>)> {
    let tag = tag.trim_start();
    let name_end = tag
        .find(|character: char| character.is_whitespace() || character == '/')
        .unwrap_or(tag.len());
    let name = tag[..name_end].to_ascii_lowercase();
    if name.is_empty() {
        return None;
    }
    let bytes = tag.as_bytes();
    let mut attributes = Vec::new();
    let mut index = name_end;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let attribute_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let attribute_name = tag[attribute_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = html_unescape(&tag[value_start..index]);
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                {
                    index += 1;
                }
                value = html_unescape(&tag[value_start..index]);
            }
        }
        if !attribute_name.is_empty() {
            attributes.push((attribute_name, value));
        }
        if index == attribute_start {
            index += 1;
        }
    }
    Some((name, attributes))
}

fn attribute_value<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn html_unescape(raw: &str) -> String {
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        if let Some(end) = after.find(';') {
            let entity = &after[..end];
            let replacement = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(replacement) = replacement {
                output.push(replacement);
                rest = &after[end + 1..];
                continue;
            }
        }
        output.push('&');
        rest = after;
    }
    output.push_str(rest);
    output
}

/// The document title: Content-Disposition's filename first, then the final
/// URL's last path segment, then "Untitled".
pub fn title_from_url(url: &Url, content_disposition: Option<&str>) -> String {
    if let Some(disposition) = content_disposition {
        if let Some(filename) = filename_from_content_disposition(disposition) {
            if let Some(title) = filename_to_title(&filename) {
                return title;
            }
        }
    }
    let path = percent_decode(url.path());
    let segment = path.rsplit('/').next().unwrap_or_default();
    if let Some(title) = filename_to_title(segment) {
        return title;
    }
    "Untitled".to_owned()
}

fn filename_to_title(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    if base.is_empty() {
        return None;
    }
    let stem = match base.rfind('.') {
        Some(index) if index > 0 => &base[..index],
        _ => base,
    };
    let stem = stem.trim();
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_owned())
    }
}

fn filename_from_content_disposition(header: &str) -> Option<String> {
    let mut filename: Option<String> = None;
    let mut extended: Option<String> = None;
    for (index, part) in split_semicolons(header).into_iter().enumerate() {
        if index == 0 {
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if key == "filename" {
            filename = Some(unquote_header_value(value.trim()));
        } else if key == "filename*" {
            let value = unquote_header_value(value.trim());
            let encoded = value.splitn(3, '\'').nth(2).unwrap_or(&value).to_owned();
            extended = Some(percent_decode(&encoded));
        }
    }
    extended
        .or(filename)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

fn split_semicolons(header: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for character in header.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            '\\' if quoted => {
                current.push(character);
                escaped = true;
            }
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            ';' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(character),
        }
    }
    parts.push(current);
    parts
}

fn unquote_header_value(value: &str) -> String {
    let value = value.trim();
    if let Some(inner) = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    {
        let mut output = String::with_capacity(inner.len());
        let mut characters = inner.chars();
        while let Some(character) = characters.next() {
            if character == '\\' {
                if let Some(next) = characters.next() {
                    output.push(next);
                }
            } else {
                output.push(character);
            }
        }
        output
    } else {
        value.to_owned()
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                output.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    use std::net::SocketAddr;

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    struct Recorded {
        path: String,
    }

    struct MockReply {
        status: u16,
        reason: &'static str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl MockReply {
        fn new(
            status: u16,
            reason: &'static str,
            content_type: &str,
            body: impl Into<Vec<u8>>,
        ) -> Self {
            Self {
                status,
                reason,
                headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
                body: body.into(),
            }
        }

        fn header(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_owned(), value.to_owned()));
            self
        }
    }

    struct MockServer {
        base_url: String,
        requests: Arc<Mutex<Vec<Recorded>>>,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl MockServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(&str) -> MockReply + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
            let address: SocketAddr = listener.local_addr().expect("mock address");
            listener
                .set_nonblocking(true)
                .expect("nonblocking listener");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let thread_requests = Arc::clone(&requests);
            let thread_stop = Arc::clone(&stop);
            let thread = std::thread::spawn(move || {
                while !thread_stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            handle_connection(stream, &handler, &thread_requests);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                base_url: format!("http://{address}"),
                requests,
                stop,
                thread: Some(thread),
            }
        }

        fn url(&self, path: &str) -> String {
            format!("{}{}", self.base_url, path)
        }

        fn request_paths(&self) -> Vec<String> {
            self.requests
                .lock()
                .expect("requests lock")
                .iter()
                .map(|request| request.path.clone())
                .collect()
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn handle_connection<F>(
        mut stream: TcpStream,
        handler: &F,
        requests: &Arc<Mutex<Vec<Recorded>>>,
    ) where
        F: Fn(&str) -> MockReply,
    {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    buffer.extend_from_slice(&chunk[..read]);
                    if buffer.windows(4).any(|window| window == b"\r\n\r\n")
                        || buffer.len() > 64 * 1024
                    {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let text = String::from_utf8_lossy(&buffer);
        let mut lines = text.split("\r\n");
        let request_line = lines.next().unwrap_or_default();
        let path = request_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("/")
            .to_owned();
        requests
            .lock()
            .expect("requests lock")
            .push(Recorded { path: path.clone() });

        let reply = handler(&path);
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
            reply.status,
            reply.reason,
            reply.body.len()
        );
        for (name, value) in &reply.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&reply.body);
        let _ = stream.flush();
    }

    fn pdf_reply() -> MockReply {
        MockReply::new(200, "OK", "application/pdf", PDF)
    }

    fn html_reply(body: &str) -> MockReply {
        MockReply::new(200, "OK", "text/html; charset=utf-8", body)
    }

    #[test]
    fn fetches_pdf_directly_with_disposition_and_url_titles() {
        let server = MockServer::start(|path| match path {
            "/download?id=1" => pdf_reply().header(
                "Content-Disposition",
                "attachment; filename=\"Inference Engineering.pdf\"",
            ),
            _ => pdf_reply(),
        });

        let direct = fetch_document(&server.url("/books/inference.pdf")).expect("direct PDF");
        assert_eq!(direct.title, "inference");
        assert_eq!(direct.format, DocumentFormat::Pdf);
        assert_eq!(direct.bytes, PDF);
        assert_eq!(direct.final_url, server.url("/books/inference.pdf"));

        let named = fetch_document(&server.url("/download?id=1")).expect("named PDF");
        assert_eq!(named.title, "Inference Engineering");
        assert_eq!(named.final_url, server.url("/download?id=1"));

        let encoded = fetch_document(&server.url("/books/My%20Book.pdf")).expect("encoded URL");
        assert_eq!(encoded.title, "My Book");

        assert_eq!(
            server.request_paths(),
            [
                "/books/inference.pdf",
                "/download?id=1",
                "/books/My%20Book.pdf"
            ]
        );
    }

    #[test]
    fn follows_meta_refresh_and_relative_epub_links() {
        let epub_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../spec/fixtures/files/minimal.epub");
        let epub = std::fs::read(epub_path).expect("read minimal epub");
        let server = MockServer::start(move |path| match path {
            "/page" => html_reply(
                "<!doctype html><meta content=\"0; URL='/library/real.pdf'\" \
                 http-equiv=\"Refresh\"><p>Preparing the download.</p>",
            ),
            "/library/real.pdf" => pdf_reply(),
            "/library" => {
                html_reply("<html><body><a href=\"files/book.epub\">Download</a></body></html>")
            }
            "/files/book.epub" => MockReply::new(200, "OK", "application/epub+zip", epub.clone()),
            _ => MockReply::new(404, "Not Found", "text/plain", "missing"),
        });

        let refreshed = fetch_document(&server.url("/page")).expect("meta refresh chain");
        assert_eq!(refreshed.title, "real");
        assert_eq!(refreshed.format, DocumentFormat::Pdf);
        assert_eq!(refreshed.final_url, server.url("/library/real.pdf"));

        let linked = fetch_document(&server.url("/library")).expect("relative EPUB link");
        assert_eq!(linked.title, "book");
        assert_eq!(linked.format, DocumentFormat::Epub);
        assert_eq!(linked.final_url, server.url("/files/book.epub"));
        assert_eq!(
            server.request_paths(),
            ["/page", "/library/real.pdf", "/library", "/files/book.epub"]
        );
    }

    #[test]
    fn stops_after_three_download_page_hops() {
        let server = MockServer::start(|path| match path {
            "/one" => html_reply("<meta http-equiv=\"refresh\" content=\"0; url=/two\">"),
            "/two" => html_reply("<meta http-equiv=\"refresh\" content=\"0; url=/three\">"),
            "/three" => html_reply("<meta http-equiv=\"refresh\" content=\"0; url=/four\">"),
            "/four" => html_reply("<meta http-equiv=\"refresh\" content=\"0; url=/five\">"),
            _ => pdf_reply(),
        });

        let error = fetch_document(&server.url("/one")).expect_err("too many hops");
        let message = format!("{error:#}");
        assert!(message.contains("3 hops"), "{message}");
        assert!(message.contains("not a PDF or EPUB"), "{message}");
        assert_eq!(server.request_paths(), ["/one", "/two", "/three", "/four"]);
    }

    #[test]
    fn refuses_non_book_pages_http_errors_and_explicitly_bad_pages() {
        let server = MockServer::start(|path| match path {
            "/plain" => html_reply("<!doctype html><html><body><p>Nothing here.</p></body></html>"),
            "/text" => MockReply::new(200, "OK", "text/plain", "not a book"),
            "/missing" => MockReply::new(404, "Not Found", "text/plain", "missing"),
            _ => pdf_reply(),
        });

        let error = fetch_document(&server.url("/plain")).expect_err("no link page");
        let message = format!("{error:#}");
        assert!(message.contains("plain"), "{message}");
        assert!(message.contains("not a PDF or EPUB"), "{message}");
        assert!(message.contains("web page"), "{message}");

        let error = fetch_document(&server.url("/text")).expect_err("text payload");
        assert!(format!("{error:#}").contains("not a PDF or EPUB"));

        let error = fetch_document(&server.url("/missing")).expect_err("404");
        let message = format!("{error:#}");
        assert!(message.contains("404"), "{message}");

        let error = fetch_document("ftp://example.org/book.pdf").expect_err("ftp refused");
        assert!(format!("{error:#}").contains("http"));

        let error = fetch_document("not a url").expect_err("invalid URL");
        assert!(format!("{error:#}").contains("not a valid URL"));
    }

    #[test]
    fn reports_transport_failures_in_plain_language() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        drop(listener);
        let error =
            fetch_document(&format!("http://{address}/book.pdf")).expect_err("connection refused");
        let message = format!("{error:#}");
        assert!(message.contains("Could not download"), "{message}");
    }

    #[test]
    fn derives_titles_from_content_disposition_and_urls() {
        let base = Url::parse("https://example.org/books/page").expect("url");
        assert_eq!(
            title_from_url(
                &base,
                Some("attachment; filename=\"Inference Engineering.pdf\"")
            ),
            "Inference Engineering"
        );
        assert_eq!(
            title_from_url(&base, Some("attachment; filename*=UTF-8''My%20Book.epub")),
            "My Book"
        );
        assert_eq!(title_from_url(&base, None), "page");
        let root = Url::parse("https://example.org/").expect("url");
        assert_eq!(title_from_url(&root, None), "Untitled");
    }
}
