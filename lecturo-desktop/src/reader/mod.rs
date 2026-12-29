//! Reading surfaces: PDFium pages with selectable word boxes, EPUB chapter
//! extraction, and crop geometry. Selection/crop math is pure so it can be
//! tested without a window.

pub mod epub;
pub mod pdf;

pub use epub::{read_epub, read_epub_cover, read_epub_text, EpubBook, EpubChapter, EpubCover};
pub use pdf::{PdfEngine, PdfWord, RenderedPage};

use anyhow::{Context, Result};

/// A rectangle in page-normalized coordinates (0..1, top-left origin).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    /// Builds the rect spanning two dragged points, regardless of drag direction.
    pub fn from_points(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        let left = x0.min(x1);
        let top = y0.min(y1);
        Self {
            x: left,
            y: top,
            width: (x1 - x0).abs(),
            height: (y1 - y0).abs(),
        }
    }

    pub fn clamped(self) -> Self {
        let x = self.x.clamp(0.0, 1.0);
        let y = self.y.clamp(0.0, 1.0);
        let width = self.width.max(0.0).min(1.0 - x);
        let height = self.height.max(0.0).min(1.0 - y);
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// A drag smaller than this is treated as a click, not a selection/crop.
    pub fn is_meaningful(&self) -> bool {
        self.width > 0.004 && self.height > 0.004
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

/// A selectable word with its page-normalized bounding box (top-left origin).
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedWords {
    pub indices: Vec<usize>,
    pub text: String,
}

/// The words whose centers fall inside `rect`, in document (PDFium) order.
pub fn words_in_rect(words: &[PdfWord], rect: &NormalizedRect) -> Vec<usize> {
    let rect = rect.clamped();
    words
        .iter()
        .enumerate()
        .filter(|(_, word)| word.overlaps(&rect))
        .map(|(index, _)| index)
        .collect()
}

/// Joins the selected words with spaces, starting a new line when the words
/// move to a different text line.
pub fn selection_text(words: &[PdfWord], rect: &NormalizedRect) -> String {
    let rect = rect.clamped();
    let mut lines: Vec<(f32, Vec<&str>)> = Vec::new();
    for word in words.iter().filter(|word| word.overlaps(&rect)) {
        let center_y = word.y + word.height / 2.0;
        let same_line = lines
            .last()
            .is_some_and(|(line_y, _)| (center_y - *line_y).abs() <= word.height.max(0.004) * 0.6);
        if same_line {
            if let Some((_, parts)) = lines.last_mut() {
                parts.push(word.text.as_str());
            }
        } else {
            lines.push((center_y, vec![word.text.as_str()]));
        }
    }
    lines
        .into_iter()
        .map(|(_, parts)| parts.join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Selects words inside the rect and returns both the indices (for painting)
/// and the text to ask the AI about.
pub fn select_words(words: &[PdfWord], rect: &NormalizedRect) -> SelectedWords {
    SelectedWords {
        indices: words_in_rect(words, rect),
        text: selection_text(words, rect),
    }
}

/// Crops a page-normalized region out of a rendered page PNG and returns PNG
/// bytes. Used by drag-to-crop to make a frozen image excerpt.
pub fn crop_png(png: &[u8], rect: &NormalizedRect) -> Result<Vec<u8>> {
    let image = image::load_from_memory(png).context("decoding rendered page PNG")?;
    let (image_width, image_height) = (image.width(), image.height());
    anyhow::ensure!(image_width > 0 && image_height > 0, "empty page image");
    let rect = rect.clamped();
    let x = ((rect.x * image_width as f32).round() as u32).min(image_width - 1);
    let y = ((rect.y * image_height as f32).round() as u32).min(image_height - 1);
    let width = ((rect.width * image_width as f32).round() as u32)
        .max(1)
        .min(image_width - x);
    let height = ((rect.height * image_height as f32).round() as u32)
        .max(1)
        .min(image_height - y);
    let cropped = image.crop_imm(x, y, width, height);
    let mut output = Vec::new();
    cropped
        .write_to(
            &mut std::io::Cursor::new(&mut output),
            image::ImageFormat::Png,
        )
        .context("encoding cropped PNG")?;
    Ok(output)
}

/// Word indices on a rendered PDF page that match an in-document search query.
/// Every whitespace-separated term must appear somewhere on the page; all words
/// containing any term are highlighted.
pub fn search_word_indices(words: &[PdfWord], query: &str) -> Vec<usize> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let page_text = words
        .iter()
        .map(|word| word.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    if !terms.iter().all(|term| page_text.contains(term)) {
        return Vec::new();
    }
    words
        .iter()
        .enumerate()
        .filter(|(_, word)| {
            let lower = word.text.to_lowercase();
            terms.iter().any(|term| lower.contains(term))
        })
        .map(|(index, _)| index)
        .collect()
}

/// Splits an EPUB chapter into readable paragraphs (one per blank-line block,
/// trimming and joining wrapped lines).
pub fn chapter_paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|paragraph| {
            paragraph
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|paragraph| !paragraph.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f32, y: f32) -> PdfWord {
        PdfWord {
            text: text.to_owned(),
            x,
            y,
            width: 0.1,
            height: 0.02,
        }
    }

    #[test]
    fn search_matches_terms_on_the_page_and_ignores_missing_terms() {
        let words = vec![
            word("Knowledge", 0.1, 0.1),
            word("is", 0.2, 0.1),
            word("power", 0.3, 0.1),
            word("knowledge", 0.1, 0.2),
        ];
        assert_eq!(search_word_indices(&words, "knowledge"), vec![0, 3]);
        assert_eq!(
            search_word_indices(&words, "KNOWLEDGE power"),
            vec![0, 2, 3]
        );
        assert!(search_word_indices(&words, "knowledge zebra").is_empty());
        assert!(search_word_indices(&words, "   ").is_empty());
    }

    #[test]
    fn chapter_paragraphs_split_blocks_and_join_wrapped_lines() {
        let text = "First line\ncontinued line.\n\n  Second paragraph.\n\n\nThird.  \n";
        assert_eq!(
            chapter_paragraphs(text),
            vec![
                "First line continued line.".to_owned(),
                "Second paragraph.".to_owned(),
                "Third.".to_owned()
            ]
        );
    }
}
