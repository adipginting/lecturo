//! In-app text editing model for the GPUI shell.
//!
//! GPUI 0.3 ships no text-input element, so the shell owns the editing state
//! itself: a character-indexed caret, an optional selection anchor, clipboard
//! operations and an undo/redo stack. Keeping the model pure makes every
//! cursor, selection and edit rule testable without a window.

/// One undo checkpoint: the text plus the caret/selection it had.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
}

/// A single-line or multi-line text editor with a caret and selection.
///
/// `cursor` and `anchor` are character indices (not bytes), so multi-byte
/// text edits never split a code point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEditor {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
}

impl Default for TextEditor {
    fn default() -> Self {
        Self::new("")
    }
}

impl TextEditor {
    /// A fresh editor with the caret at the end of `text`.
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            cursor: text.chars().count(),
            anchor: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte_index(&self, char_index: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_index)
            .map(|(byte, _)| byte)
            .unwrap_or(self.text.len())
    }

    /// The selected character range `(start, end)` in ascending order, when a
    /// non-empty selection exists.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        let (start, end) = if anchor <= self.cursor {
            (anchor, self.cursor)
        } else {
            (self.cursor, anchor)
        };
        (start < end).then_some((start, end))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        Some(self.text[self.byte_index(start)..self.byte_index(end)].to_owned())
    }

    /// Replaces the whole text without creating an undo step (used when the
    /// stored value changes outside the field).
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_owned();
        self.cursor = self.text.chars().count();
        self.anchor = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    fn record(&mut self) {
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn delete_range(&mut self, start: usize, end: usize) {
        let start_byte = self.byte_index(start);
        let end_byte = self.byte_index(end);
        self.text.replace_range(start_byte..end_byte, "");
    }

    /// Inserts user text. Line breaks are dropped unless `allow_newline` is
    /// set (single-line fields never accept them); control characters are
    /// always dropped. Returns whether anything changed.
    pub fn insert(&mut self, raw: &str, allow_newline: bool) -> bool {
        let cleaned: String = raw
            .chars()
            .filter(|character| {
                *character != '\r'
                    && ((*character == '\n' && allow_newline)
                        || (!character.is_control() && *character != '\n'))
            })
            .collect();
        if cleaned.is_empty() {
            return false;
        }
        self.record();
        if let Some((start, end)) = self.selection() {
            self.delete_range(start, end);
            self.cursor = start;
            self.anchor = None;
        }
        let byte_cursor = self.byte_index(self.cursor);
        self.text.insert_str(byte_cursor, &cleaned);
        self.cursor += cleaned.chars().count();
        self.anchor = None;
        true
    }

    /// Deletes the selection, or the character before the caret.
    pub fn backspace(&mut self) -> bool {
        if let Some((start, end)) = self.selection() {
            self.record();
            self.delete_range(start, end);
            self.cursor = start;
            self.anchor = None;
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        self.record();
        let start = self.cursor - 1;
        let end = self.cursor;
        self.delete_range(start, end);
        self.cursor = start;
        true
    }

    /// Deletes the selection, or the character after the caret.
    pub fn delete(&mut self) -> bool {
        if let Some((start, end)) = self.selection() {
            self.record();
            self.delete_range(start, end);
            self.cursor = start;
            self.anchor = None;
            return true;
        }
        if self.cursor >= self.char_len() {
            return false;
        }
        self.record();
        let start = self.cursor;
        let end = self.cursor + 1;
        self.delete_range(start, end);
        true
    }

    /// Copies the selection, if any.
    pub fn copy(&self) -> Option<String> {
        self.selected_text()
    }

    /// Cuts the selection (returns `None` when nothing is selected).
    pub fn cut(&mut self) -> Option<String> {
        let (start, end) = self.selection()?;
        let selected = self.text[self.byte_index(start)..self.byte_index(end)].to_owned();
        self.record();
        self.delete_range(start, end);
        self.cursor = start;
        self.anchor = None;
        Some(selected)
    }

    pub fn select_all(&mut self) {
        let end = self.char_len();
        if end == 0 {
            self.anchor = None;
            self.cursor = 0;
            return;
        }
        self.anchor = Some(0);
        self.cursor = end;
    }

    fn move_caret(&mut self, next: usize, shift: bool) {
        if shift {
            let anchor = self.anchor.unwrap_or(self.cursor);
            self.anchor = Some(anchor);
            self.cursor = next.min(self.char_len());
            if self.anchor == Some(self.cursor) {
                self.anchor = None;
            }
        } else {
            self.anchor = None;
            self.cursor = next.min(self.char_len());
        }
    }

    pub fn move_left(&mut self, shift: bool) {
        if !shift {
            if let Some((start, _)) = self.selection() {
                self.anchor = None;
                self.cursor = start;
                return;
            }
        }
        let next = self.cursor.saturating_sub(1);
        self.move_caret(next, shift);
    }

    pub fn move_right(&mut self, shift: bool) {
        if !shift {
            if let Some((_, end)) = self.selection() {
                self.anchor = None;
                self.cursor = end;
                return;
            }
        }
        let next = (self.cursor + 1).min(self.char_len());
        self.move_caret(next, shift);
    }

    pub fn move_home(&mut self, shift: bool) {
        self.move_caret(0, shift);
    }

    pub fn move_end(&mut self, shift: bool) {
        let end = self.char_len();
        self.move_caret(end, shift);
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.text = previous.text;
        self.cursor = previous.cursor.min(self.char_len());
        self.anchor = previous.anchor;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.text = next.text;
        self.cursor = next.cursor.min(self.char_len());
        self.anchor = next.anchor;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insertion_happens_at_the_caret_and_respects_single_line_fields() {
        let mut editor = TextEditor::new("hello world");
        editor.move_home(false);
        editor.move_right(false);
        editor.move_right(false);
        assert!(editor.insert("X", true));
        assert_eq!(editor.text(), "heXllo world");
        assert_eq!(editor.cursor(), 3);

        editor.move_end(false);
        assert!(editor.insert("a\nb", false));
        assert_eq!(editor.text(), "heXllo worldab");
        assert!(!editor.insert("\n", false));

        editor.move_home(false);
        editor.insert("line1\nline2", true);
        assert_eq!(editor.text(), "line1\nline2heXllo worldab");
    }

    #[test]
    fn selection_replaces_text_and_backspace_delete_edit_around_the_caret() {
        let mut editor = TextEditor::new("abcdef");
        editor.move_home(false);
        editor.move_right(true);
        editor.move_right(true);
        editor.move_right(true);
        assert_eq!(editor.selection(), Some((0, 3)));
        assert_eq!(editor.selected_text().as_deref(), Some("abc"));
        assert!(editor.insert("Z", true));
        assert_eq!(editor.text(), "Zdef");
        assert_eq!(editor.cursor(), 1);

        editor.move_end(false);
        assert!(editor.backspace());
        assert_eq!(editor.text(), "Zde");
        editor.move_home(false);
        assert!(editor.delete());
        assert_eq!(editor.text(), "de");

        editor.move_end(false);
        assert!(!editor.delete());
    }

    #[test]
    fn home_end_and_shift_selection_follow_platform_conventions() {
        let mut editor = TextEditor::new("hello");
        editor.move_home(false);
        assert_eq!(editor.cursor(), 0);
        editor.move_end(true);
        assert_eq!(editor.selection(), Some((0, 5)));
        editor.move_left(false);
        assert_eq!(editor.selection(), None);
        assert_eq!(editor.cursor(), 0);
        editor.move_end(false);
        editor.move_left(true);
        assert_eq!(editor.selection(), Some((4, 5)));
        editor.move_home(true);
        assert_eq!(editor.selection(), Some((0, 5)));
        editor.move_home(false);
        assert_eq!(editor.cursor(), 0);
        assert_eq!(editor.selection(), None);
    }

    #[test]
    fn select_all_copy_cut_and_undo_redo() {
        let mut editor = TextEditor::new("question");
        editor.select_all();
        assert_eq!(editor.copy().as_deref(), Some("question"));
        assert_eq!(editor.cut().as_deref(), Some("question"));
        assert_eq!(editor.text(), "");
        assert!(editor.undo());
        assert_eq!(editor.text(), "question");
        assert!(editor.redo());
        assert_eq!(editor.text(), "");
        editor.insert("new", true);
        assert!(!editor.redo());
        assert!(editor.undo());
        assert!(editor.undo());
        assert_eq!(editor.text(), "question");
        assert!(!editor.undo());
    }

    #[test]
    fn character_indices_handle_multibyte_text() {
        let mut editor = TextEditor::new("héllo 世界");
        editor.move_left(false);
        editor.backspace();
        assert_eq!(editor.text(), "héllo 界");
        editor.move_home(false);
        editor.move_right(true);
        assert_eq!(editor.selected_text().as_deref(), Some("h"));
        editor.insert("H", true);
        assert_eq!(editor.text(), "Héllo 界");
    }

    #[test]
    fn set_text_resets_caret_and_history() {
        let mut editor = TextEditor::new("a");
        editor.insert("b", true);
        editor.set_text("fresh");
        assert_eq!(editor.cursor(), 5);
        assert_eq!(editor.selection(), None);
        assert!(!editor.undo());
    }
}
