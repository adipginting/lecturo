//! Conversation naming and renaming rules.
//!
//! Pinned by `spec/fixtures/conversation-title.json`.

/// What a conversation is called until someone or something names it.
pub const UNTITLED: &str = "New conversation";
/// The longest stored conversation name, in Unicode scalar values.
pub const MAX_LENGTH: usize = 60;
/// The longest name taken from a first message, in Unicode scalar values.
pub const FROM_MESSAGE_LENGTH: usize = 40;

/// Collapse whitespace, trim, bound, trim trailing whitespace, and return
/// `None` when nothing remains. Length is counted in Unicode scalar values so
/// an emoji is never split.
fn shorten(input: &str, max_length: usize) -> Option<String> {
    let collapsed = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }

    let bounded: String = collapsed.chars().take(max_length).collect();
    let name = bounded.trim_end();
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

/// A name typed by the reader, bounded to [`MAX_LENGTH`].
pub fn normalize_title(input: &str) -> Option<String> {
    shorten(input, MAX_LENGTH)
}

/// The name a conversation takes from its first message, bounded to
/// [`FROM_MESSAGE_LENGTH`].
pub fn title_from_message(message: &str) -> Option<String> {
    shorten(message, FROM_MESSAGE_LENGTH)
}
