//! Small pure helpers shared by the GPUI screens.

use chrono::{DateTime, Local, Utc};

use crate::models::Document;

/// Truncates `text` to `limit` characters, appending an ellipsis when cut.
pub fn preview(text: &str, limit: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = collapsed.chars().take(limit).collect();
    if collapsed.chars().count() > limit {
        out.push('…');
    }
    out
}

/// "11:39" in the reader's local time.
pub fn time_label(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local).format("%H:%M").to_string()
}

/// "M/D/YY, h:mm AM/PM" for list metadata.
pub fn date_label(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local)
        .format("%-m/%-d/%y, %-I:%M %p")
        .to_string()
}

/// "~800", "~4.2k", "~12k" — the compact token counter used by the panel.
pub fn format_tokens(tokens: u64) -> String {
    match tokens {
        0..=999 => format!("~{tokens}"),
        1_000..=9_999 => format!("~{:.1}k", tokens as f64 / 1_000.0),
        _ => format!("~{}k", tokens / 1_000),
    }
}

/// Display name for a provider id; falls back to the id itself.
pub fn provider_label(provider_id: &str) -> String {
    lecturo_domain::find_provider(provider_id)
        .map(|provider| provider.label.to_owned())
        .unwrap_or_else(|| provider_id.to_owned())
}

/// Whether a provider can actually answer a chat right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderReadiness {
    Ready,
    NeedsKey,
    Unsupported,
}

/// Pure readiness rule: unsupported providers are never ready; providers that
/// require a key are ready only once one is stored; keyless providers (Lecturo
/// Cloud) are always ready.
pub fn provider_readiness(provider_id: &str, has_key: bool) -> ProviderReadiness {
    match lecturo_domain::find_provider(provider_id) {
        None => ProviderReadiness::Unsupported,
        Some(info) if !info.supported => ProviderReadiness::Unsupported,
        Some(info) if info.requires_key && !has_key => ProviderReadiness::NeedsKey,
        Some(_) => ProviderReadiness::Ready,
    }
}

/// Local-library ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    Recent,
    Title,
}

impl LibrarySort {
    pub fn label(self) -> &'static str {
        match self {
            LibrarySort::Recent => "Recent",
            LibrarySort::Title => "Title A–Z",
        }
    }
}

/// Case-insensitive query match against any haystack. Every whitespace-separated
/// term must appear somewhere in the combined text (title, author, message…).
pub fn text_matches(query: &str, haystacks: &[&str]) -> bool {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .collect();
    if terms.is_empty() {
        return true;
    }
    let haystack = haystacks.join("\n").to_lowercase();
    terms.iter().all(|term| haystack.contains(term))
}

/// Filters the local library by title/format and sorts it.
pub fn filter_and_sort_documents(
    documents: &[Document],
    query: &str,
    sort: LibrarySort,
) -> Vec<Document> {
    let mut filtered: Vec<Document> = documents
        .iter()
        .filter(|document| {
            text_matches(
                query,
                &[
                    &document.title,
                    document.format.label(),
                    document.format.as_str(),
                ],
            )
        })
        .cloned()
        .collect();
    match sort {
        LibrarySort::Recent => filtered.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        }),
        LibrarySort::Title => filtered.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        }),
    }
    filtered
}

/// A rough token estimate for a passage, matching the chat panel's ~4 chars
/// per token rule. Used to show the cost of asking about a whole chapter.
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    chars.div_ceil(4).max(1)
}

/// Clamps a desired window rectangle `(x, y, width, height)` to the visible
/// work area, shrinking it when the display is smaller than the desired size
/// and keeping it fully on screen.
pub fn clamp_window_bounds(
    desired: (f32, f32, f32, f32),
    work: (f32, f32, f32, f32),
    min: (f32, f32),
) -> (f32, f32, f32, f32) {
    let (dx, dy, dw, dh) = desired;
    let (wx, wy, ww, wh) = work;
    let min_w = min.0.min(ww);
    let min_h = min.1.min(wh);
    let width = dw.clamp(min_w, ww.max(min_w));
    let height = dh.clamp(min_h, wh.max(min_h));
    let max_x = wx + (ww - width).max(0.0);
    let max_y = wy + (wh - height).max(0.0);
    let x = dx.clamp(wx.min(max_x), max_x);
    let y = dy.clamp(wy.min(max_y), max_y);
    (x, y, width, height)
}

/// Turns a raw internal error chain into plain user-facing copy. Technical
/// detail stays out of primary UI; callers may keep the raw chain behind a
/// Details disclosure.
pub fn user_error(raw: &str) -> String {
    let first = raw.lines().next().unwrap_or("").trim();
    let lower = first.to_ascii_lowercase();
    if lower.is_empty() {
        return "Something went wrong. Please try again.".to_owned();
    }
    if lower.contains("pdfium") || lower.contains("could not open this pdf") {
        return "PDF rendering isn't available on this system.".to_owned();
    }
    if lower.contains("error sending request")
        || lower.contains("connection refused")
        || lower.contains("dns error")
        || lower.contains("failed to lookup address")
        || lower.contains("timed out")
        || lower.contains("network")
        || lower.contains("unexpected eof")
    {
        return "Couldn't reach the server. Check your connection and try again.".to_owned();
    }
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("incorrect api key")
        || lower.contains("invalid api key")
        || lower.contains("authentication")
    {
        return "The provider rejected the credentials. Check the API key in Settings.".to_owned();
    }
    if lower.contains("429") || lower.contains("rate limit") || lower.contains("quota") {
        return "The provider is limiting requests right now. Wait a moment and try again."
            .to_owned();
    }
    if lower.contains("404") || lower.contains("not found") {
        return "The server couldn't find what was requested.".to_owned();
    }
    if lower.contains("no such file") || lower.contains("missing") {
        return "That file couldn't be found.".to_owned();
    }
    // Drop a trailing technical chain (`context: detail: detail`) when it is
    // long; keep a short, human sentence as-is.
    let cleaned = first.trim_end_matches('.');
    let mut out: String = cleaned.chars().take(160).collect();
    if cleaned.chars().count() > 160 {
        out.push('…');
    } else {
        out.push('.');
    }
    out
}

/// Where the reader's chat button should go: newest draft for the document,
/// else the sent conversation it was engaged with most recently, else the
/// Chats screen (the C# `MainViewModel.OpenReaderChat` rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelTarget {
    Draft(String),
    ActiveConversation(String),
    ChatsList,
}

pub fn choose_panel_target(draft_id: Option<String>, active_id: Option<String>) -> PanelTarget {
    if let Some(id) = draft_id {
        PanelTarget::Draft(id)
    } else if let Some(id) = active_id {
        PanelTarget::ActiveConversation(id)
    } else {
        PanelTarget::ChatsList
    }
}

/// ADR 0005: while a sent conversation for the current document is open and
/// visible in the panel, a newly captured excerpt joins it rather than
/// starting a draft. The panel must be open, on a conversation (not a draft),
/// and on the same document.
pub fn should_append_to_open_conversation(
    panel_open: bool,
    panel_is_sent_conversation: bool,
    panel_document_id: Option<&str>,
    reader_document_id: &str,
) -> bool {
    panel_open && panel_is_sent_conversation && panel_document_id == Some(reader_document_id)
}

/// A light heuristic for whether a status line should use the error style.
pub fn looks_like_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("fail")
        || lower.contains("could not")
        || lower.contains("error")
        || lower.contains("not valid")
        || lower.contains("only http")
        || lower.contains("missing")
        || lower.contains("not a pdf")
        || lower.contains("no api key")
        || lower.contains("unknown provider")
        || lower.contains("not configured")
}

/// Validates the user-typed URL import field before spawning the fetch.
pub fn validate_http_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a URL to download from.".to_owned());
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| "That URL is not valid. Include http:// or https://.".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// URLs can be downloaded.".to_owned());
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_target_prefers_the_draft_then_the_active_conversation_then_chats() {
        assert_eq!(
            choose_panel_target(Some("draft".into()), Some("sent".into())),
            PanelTarget::Draft("draft".into())
        );
        assert_eq!(
            choose_panel_target(None, Some("sent".into())),
            PanelTarget::ActiveConversation("sent".into())
        );
        assert_eq!(choose_panel_target(None, None), PanelTarget::ChatsList);
    }

    #[test]
    fn append_rule_matches_adr_0005() {
        assert!(should_append_to_open_conversation(
            true,
            true,
            Some("doc"),
            "doc"
        ));
        assert!(!should_append_to_open_conversation(
            false,
            true,
            Some("doc"),
            "doc"
        ));
        assert!(!should_append_to_open_conversation(
            true,
            false,
            Some("doc"),
            "doc"
        ));
        assert!(!should_append_to_open_conversation(
            true,
            true,
            Some("other"),
            "doc"
        ));
        assert!(!should_append_to_open_conversation(true, true, None, "doc"));
    }

    #[test]
    fn preview_collapses_whitespace_and_truncates() {
        assert_eq!(preview("  hello   world\nagain ", 8), "hello wo…");
        assert_eq!(preview("short", 10), "short");
    }

    #[test]
    fn error_heuristic_catches_common_failures() {
        assert!(looks_like_error("Download failed: no network"));
        assert!(looks_like_error("That URL is not valid"));
        assert!(!looks_like_error("Downloaded “Book”."));
        assert!(!looks_like_error("Imported 2 document(s)."));
    }

    #[test]
    fn token_counter_formats_compactly() {
        assert_eq!(format_tokens(800), "~800");
        assert_eq!(format_tokens(4_200), "~4.2k");
        assert_eq!(format_tokens(12_000), "~12k");
    }

    #[test]
    fn url_validation_accepts_only_http_and_https() {
        assert!(validate_http_url("https://example.com/a.pdf").is_ok());
        assert!(validate_http_url("  http://example.com ").is_ok());
        assert!(validate_http_url("file:///tmp/a.pdf").is_err());
        assert!(validate_http_url("not a url").is_err());
        assert!(validate_http_url(" ").is_err());
    }

    #[test]
    fn readiness_requires_a_key_only_when_the_catalogue_does() {
        assert_eq!(
            provider_readiness("openai", false),
            ProviderReadiness::NeedsKey
        );
        assert_eq!(provider_readiness("openai", true), ProviderReadiness::Ready);
        // Lecturo Cloud is keyless.
        assert_eq!(
            provider_readiness(lecturo_domain::LECTURO_PROVIDER_ID, false),
            ProviderReadiness::Ready
        );
        assert_eq!(
            provider_readiness("not-a-provider", true),
            ProviderReadiness::Unsupported
        );
    }

    #[test]
    fn local_library_search_and_sort_behave_predictably() {
        use crate::models::DocumentFormat;
        use chrono::TimeZone;

        let doc = |id: &str, title: &str, format: DocumentFormat, day: u32| Document {
            id: id.to_owned(),
            title: title.to_owned(),
            format,
            file_name: format!("{id}.bin"),
            last_locator: None,
            updated_at: Utc.with_ymd_and_hms(2026, 1, day, 12, 0, 0).unwrap(),
        };
        let documents = vec![
            doc("1", "Zeta Book", DocumentFormat::Pdf, 1),
            doc("2", "Alpha Notes", DocumentFormat::Epub, 3),
            doc("3", "Middle PDF", DocumentFormat::Pdf, 2),
        ];
        let recent = filter_and_sort_documents(&documents, "", LibrarySort::Recent);
        assert_eq!(
            recent.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["2", "3", "1"]
        );
        let by_title = filter_and_sort_documents(&documents, "", LibrarySort::Title);
        assert_eq!(
            by_title.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["2", "3", "1"]
        );
        let pdfs = filter_and_sort_documents(&documents, "PDF", LibrarySort::Recent);
        assert_eq!(
            pdfs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["3", "1"]
        );
        assert!(filter_and_sort_documents(&documents, "missing", LibrarySort::Recent).is_empty());
    }

    #[test]
    fn window_bounds_are_clamped_to_the_work_area() {
        // Desired larger than a small screen: shrinks to fit.
        assert_eq!(
            clamp_window_bounds(
                (0.0, 0.0, 1440.0, 900.0),
                (0.0, 0.0, 1280.0, 720.0),
                (960.0, 640.0)
            ),
            (0.0, 0.0, 1280.0, 720.0)
        );
        // Off-screen desired position is pulled back inside.
        assert_eq!(
            clamp_window_bounds(
                (5000.0, -300.0, 1200.0, 800.0),
                (100.0, 50.0, 1920.0, 1080.0),
                (960.0, 640.0)
            ),
            (820.0, 50.0, 1200.0, 800.0)
        );
        // Smaller than the minimum grows to the minimum when it fits.
        assert_eq!(
            clamp_window_bounds(
                (10.0, 10.0, 400.0, 300.0),
                (0.0, 0.0, 1920.0, 1080.0),
                (960.0, 640.0)
            ),
            (10.0, 10.0, 960.0, 640.0)
        );
    }

    #[test]
    fn errors_become_plain_language() {
        assert_eq!(
            user_error("error sending request for url (https://api.example)"),
            "Couldn't reach the server. Check your connection and try again."
        );
        assert_eq!(
            user_error("HTTP 401 Unauthorized: incorrect api key"),
            "The provider rejected the credentials. Check the API key in Settings."
        );
        assert_eq!(
            user_error("PDFium could not load the library"),
            "PDF rendering isn't available on this system."
        );
        assert_eq!(
            user_error("A prompt needs a title."),
            "A prompt needs a title."
        );
        assert_eq!(user_error(""), "Something went wrong. Please try again.");
        // Raw chains never keep more than one bounded line.
        let long = format!("The server said no: {}", "x".repeat(400));
        assert!(user_error(&long).chars().count() <= 161);
        assert!(!user_error(&long).contains('\n'));
    }

    #[test]
    fn token_estimate_rounds_up_from_characters() {
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens(""), 1);
    }
    #[test]
    fn text_matches_requires_every_search_term() {
        assert!(text_matches("", &["anything"]));
        assert!(text_matches("attention", &["The Attention Economy"]));
        assert!(text_matches(
            "attention economy",
            &["The Attention Economy"]
        ));
        assert!(!text_matches("attention zebra", &["The Attention Economy"]));
    }
}
