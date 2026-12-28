//! Small pure helpers shared by the GPUI screens.

use chrono::{DateTime, Local, Utc};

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
    let parsed =
        reqwest::Url::parse(trimmed).map_err(|error| format!("That URL is not valid: {error}"))?;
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
}
