//! URL escaping and link resolution for the remote-library sources.

use reqwest::Url;

/// Query escaping: unreserved characters stay, spaces become `+`, and
/// `! ' ( ) *` are escaped (matching `encodeURIComponent` plus the extras).
pub(crate) fn query_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(byte as char);
            }
            b' ' => output.push('+'),
            other => output.push_str(&format!("%{other:02X}")),
        }
    }
    output
}

/// Path-segment escaping: unreserved characters plus `$ & + : = @` stay, and
/// everything else (including space) is percent-encoded.
pub(crate) fn path_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'$'
            | b'&'
            | b'+'
            | b':'
            | b'='
            | b'@' => output.push(byte as char),
            other => output.push_str(&format!("%{other:02X}")),
        }
    }
    output
}

/// Resolves `href` against `base`: absolute http(s) links pass through, other
/// links resolve with URL semantics, and unusable input is returned unchanged
/// for the caller's error handling.
pub(crate) fn resolve_url(base: &str, href: &str) -> String {
    let href = href.trim();
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return href.to_owned();
    }
    match Url::parse(base).and_then(|base| base.join(href)) {
        Ok(url) => url.to_string(),
        Err(_) => href.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_queries_and_paths_like_the_web_client() {
        assert_eq!(query_escape("a b&c"), "a+b%26c");
        assert_eq!(query_escape("meditations"), "meditations");
        assert_eq!(query_escape("a/b?c=d"), "a%2Fb%3Fc%3Dd");
        assert_eq!(path_escape("a b"), "a%20b");
        assert_eq!(path_escape("user@example.org"), "user@example.org");
        assert_eq!(path_escape("a/b"), "a%2Fb");
    }

    #[test]
    fn resolves_relative_links_against_the_feed_url() {
        assert_eq!(
            resolve_url("http://calibre.test/opds", "files/book.pdf"),
            "http://calibre.test/files/book.pdf"
        );
        assert_eq!(
            resolve_url("http://calibre.test/opds/", "/get/pdf/1"),
            "http://calibre.test/get/pdf/1"
        );
        assert_eq!(
            resolve_url("http://calibre.test/opds", "https://other.test/book.epub"),
            "https://other.test/book.epub"
        );
    }
}
