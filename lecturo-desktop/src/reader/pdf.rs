//! PDFium rendering, word boxes, and page rasterization.
//!
//! The library is loaded from a local file (the crate bundles
//! `assets/pdfium/libpdfium.so`); nothing is downloaded at runtime. When the
//! library is absent the engine reports an error instead of panicking, and
//! PDFium tests skip gracefully.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use pdfium_render::prelude::{PdfPage, PdfRenderConfig, Pdfium};

/// One extracted word with a page-normalized box (0..1, top-left origin).
#[derive(Debug, Clone, PartialEq)]
pub struct PdfWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PdfWord {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Selection uses the word's center so a drag picks whole words.
    pub fn overlaps(&self, rect: &super::NormalizedRect) -> bool {
        let (cx, cy) = self.center();
        rect.contains(cx, cy)
    }
}

/// A rendered PDF page and everything the reader surface needs.
#[derive(Debug, Clone)]
pub struct RenderedPage {
    /// Zero-based page index.
    pub page_index: usize,
    pub page_count: usize,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    pub words: Vec<PdfWord>,
}

impl RenderedPage {
    /// A 1-based page locator, as `CONTEXT.md` defines a PDF locator.
    pub fn locator(&self) -> String {
        (self.page_index + 1).to_string()
    }
}

/// Owns the loaded PDFium library and renders pages on demand.
pub struct PdfEngine {
    pdfium: Pdfium,
    library_path: String,
}

impl PdfEngine {
    /// Finds and binds a local PDFium. Search order: `LECTURO_PDFIUM_PATH`,
    /// the crate's bundled `assets/pdfium/`, the C# test output, then the
    /// system library.
    pub fn load() -> Result<Self> {
        let library = discover_library();
        match library {
            Some(path) => Self::load_from(&path),
            None => {
                let bindings = Pdfium::bind_to_system_library().map_err(|error| {
                    anyhow!(
                        "no local libpdfium found (looked for assets/pdfium/libpdfium.so, \
                         LECTURO_PDFIUM_PATH, and the system library): {error}"
                    )
                })?;
                Ok(Self {
                    pdfium: Pdfium::new(bindings),
                    library_path: "system libpdfium".to_owned(),
                })
            }
        }
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let bindings = Pdfium::bind_to_library(path).with_context(|| {
            format!(
                "loading PDFium from {} (is it a valid libpdfium build?)",
                path.display()
            )
        })?;
        Ok(Self {
            pdfium: Pdfium::new(bindings),
            library_path: path.display().to_string(),
        })
    }

    pub fn library_path(&self) -> &str {
        &self.library_path
    }

    /// Renders `page_index` (zero-based) at `target_width` pixels wide,
    /// extracts its words, and returns a PNG plus normalized word boxes.
    pub fn render_page(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        target_width: u32,
    ) -> Result<RenderedPage> {
        anyhow::ensure!(
            target_width > 0,
            "The rendered page width must be greater than zero."
        );
        let document = self
            .pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|error| anyhow!("PDFium could not open this PDF: {error}"))?;
        let pages = document.pages();
        let page_count = pages.len() as usize;
        if page_count == 0 {
            bail!("This PDF has no pages.");
        }
        if page_index >= page_count {
            bail!(
                "Page {} is out of range; the PDF has {page_count} pages.",
                page_index + 1
            );
        }
        let page = pages
            .get(page_index as u16)
            .map_err(|error| anyhow!("PDFium could not load page {}: {error}", page_index + 1))?;

        let words = extract_words(&page)?;
        let config = PdfRenderConfig::new().set_target_width(target_width as i32);
        let bitmap = page
            .render_with_config(&config)
            .map_err(|error| anyhow!("PDFium could not render page {}: {error}", page_index + 1))?;
        let image = bitmap.as_image();
        let width = image.width();
        let height = image.height();
        let mut png = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .context("encoding rendered page as PNG")?;
        Ok(RenderedPage {
            page_index,
            page_count,
            width,
            height,
            png,
            words,
        })
    }

    /// Renders a cover image for the PDF: the first page at `target_width`
    /// pixels wide, encoded as PNG.
    pub fn render_cover(&self, pdf_bytes: &[u8], target_width: u32) -> Result<Vec<u8>> {
        Ok(self.render_page(pdf_bytes, 0, target_width)?.png)
    }

    /// Reads every page's text and joins the non-empty pages with blank lines.
    /// Used by skills and search; the image-only pages are simply skipped.
    pub fn extract_text(&self, pdf_bytes: &[u8]) -> Result<String> {
        let document = self
            .pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|error| anyhow!("PDFium could not open this PDF: {error}"))?;
        let pages = document.pages();
        let page_count = pages.len() as usize;
        if page_count == 0 {
            bail!("This PDF has no pages.");
        }
        let mut text = String::new();
        for index in 0..page_count {
            let page = pages
                .get(index as u16)
                .map_err(|error| anyhow!("PDFium could not load page {}: {error}", index + 1))?;
            let page_text = page
                .text()
                .map_err(|error| {
                    anyhow!("PDFium could not read text on page {}: {error}", index + 1)
                })?
                .all();
            let page_text = page_text.trim();
            if page_text.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(page_text);
        }
        Ok(text)
    }

    pub fn page_count(&self, pdf_bytes: &[u8]) -> Result<usize> {
        let document = self
            .pdfium
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|error| anyhow!("PDFium could not open this PDF: {error}"))?;
        Ok(document.pages().len() as usize)
    }
}

/// The path to a local PDFium library, if one exists.
pub fn discover_library() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LECTURO_PDFIUM_PATH")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }
    let name = if cfg!(target_os = "windows") {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut candidates = vec![
        manifest_dir.join("assets").join("pdfium").join(name),
        manifest_dir
            .join("Tests/bin/Debug/net10.0/runtimes/linux-x64/native")
            .join(name),
    ];
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join("pdfium").join(name));
            candidates.push(directory.join("assets").join("pdfium").join(name));
            candidates.push(
                directory
                    .join("..")
                    .join("assets")
                    .join("pdfium")
                    .join(name),
            );
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

struct WordBuilder {
    text: String,
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
}

impl WordBuilder {
    fn new(character: char, bounds: &pdfium_render::prelude::PdfRect) -> Self {
        Self {
            text: character.to_string(),
            left: bounds.left().value,
            right: bounds.right().value,
            bottom: bounds.bottom().value,
            top: bounds.top().value,
        }
    }

    fn extend(&mut self, character: char, bounds: &pdfium_render::prelude::PdfRect) {
        self.text.push(character);
        self.left = self.left.min(bounds.left().value);
        self.right = self.right.max(bounds.right().value);
        self.bottom = self.bottom.min(bounds.bottom().value);
        self.top = self.top.max(bounds.top().value);
    }
}

fn finish_word(builder: WordBuilder, page_width: f32, page_height: f32) -> Option<PdfWord> {
    let text = builder.text.trim().to_owned();
    if text.is_empty() || page_width <= 0.0 || page_height <= 0.0 {
        return None;
    }
    Some(PdfWord {
        text,
        x: (builder.left / page_width).clamp(0.0, 1.0),
        y: ((page_height - builder.top) / page_height).clamp(0.0, 1.0),
        width: ((builder.right - builder.left).max(0.0) / page_width).clamp(0.0, 1.0),
        height: ((builder.top - builder.bottom).max(0.0) / page_height).clamp(0.0, 1.0),
    })
}

struct PreviousChar {
    right: f32,
    bottom: f32,
    top: f32,
}

fn flush(
    current: &mut Option<WordBuilder>,
    words: &mut Vec<PdfWord>,
    page_width: f32,
    page_height: f32,
) {
    if let Some(builder) = current.take() {
        if let Some(word) = finish_word(builder, page_width, page_height) {
            words.push(word);
        }
    }
}

/// Groups PDFium characters into words using character bounds and whitespace.
fn extract_words(page: &PdfPage<'_>) -> Result<Vec<PdfWord>> {
    let page_width = page.width().value;
    let page_height = page.height().value;
    if page_width <= 0.0 || page_height <= 0.0 {
        return Ok(Vec::new());
    }
    let text = page
        .text()
        .map_err(|error| anyhow!("PDFium could not read page text: {error}"))?;
    let mut words = Vec::new();
    let mut current: Option<WordBuilder> = None;
    let mut previous: Option<PreviousChar> = None;

    for character in text.chars().iter() {
        let Some(unicode) = character.unicode_char() else {
            flush(&mut current, &mut words, page_width, page_height);
            previous = None;
            continue;
        };
        if unicode.is_whitespace() {
            flush(&mut current, &mut words, page_width, page_height);
            previous = None;
            continue;
        }
        let Ok(bounds) = character.loose_bounds() else {
            continue;
        };
        let left = bounds.left().value;
        let right = bounds.right().value;
        let height = (bounds.top().value - bounds.bottom().value).max(1.0);
        let previous_height = previous
            .as_ref()
            .map(|previous| (previous.top - previous.bottom).max(1.0))
            .unwrap_or(height);
        let line_changed = previous.as_ref().is_some_and(|previous| {
            (bounds.bottom().value - previous.bottom).abs() > height.max(previous_height) * 0.6
        });
        let big_gap = previous
            .as_ref()
            .is_some_and(|previous| left - previous.right > height.max(previous_height) * 0.35);
        let starts_new_word = current.is_none() || line_changed || big_gap;
        if starts_new_word {
            flush(&mut current, &mut words, page_width, page_height);
            current = Some(WordBuilder::new(unicode, &bounds));
        } else if let Some(builder) = current.as_mut() {
            builder.extend(unicode, &bounds);
        }
        previous = Some(PreviousChar {
            right,
            bottom: bounds.bottom().value,
            top: bounds.top().value,
        });
    }
    flush(&mut current, &mut words, page_width, page_height);
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf() -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdf");
        std::fs::read(path).expect("read sample pdf")
    }

    fn engine_or_skip() -> Option<PdfEngine> {
        match PdfEngine::load() {
            Ok(engine) => Some(engine),
            Err(error) => {
                eprintln!("Skipping PDFium test: {error:#}");
                None
            }
        }
    }

    #[test]
    fn extracts_all_page_text_and_reports_page_count() {
        let Some(engine) = engine_or_skip() else {
            return;
        };
        let bytes = sample_pdf();
        assert_eq!(engine.page_count(&bytes).expect("page count"), 2);
        let text = engine.extract_text(&bytes).expect("extract text");
        assert!(text.contains("Hello Lecturo PDF reader"), "{text:?}");
        assert!(text.contains("Second page of the sample"), "{text:?}");
        assert!(
            text.find("Hello").unwrap_or(usize::MAX) < text.find("Second").unwrap_or(0),
            "pages must stay in order: {text:?}"
        );
        assert!(
            text.contains("\n\n"),
            "pages should be separated by a blank line: {text:?}"
        );
    }

    #[test]
    fn renders_the_first_page_as_a_cover_png() {
        let Some(engine) = engine_or_skip() else {
            return;
        };
        let bytes = sample_pdf();
        let cover = engine.render_cover(&bytes, 320).expect("render cover");
        assert!(cover.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded = image::load_from_memory(&cover).expect("decode cover png");
        assert!(decoded.width() > 0 && decoded.height() > 0);
        assert!(decoded.width() <= 321, "width was {}", decoded.width());
        assert!(decoded.width() >= 319, "width was {}", decoded.width());
        let direct = engine
            .render_page(&bytes, 0, 320)
            .expect("render first page");
        assert_eq!(cover, direct.png);
    }

    #[test]
    fn invalid_pdf_and_out_of_range_pages_return_errors() {
        let Some(engine) = engine_or_skip() else {
            return;
        };
        let bytes = sample_pdf();
        assert!(engine.extract_text(b"not a pdf").is_err());
        assert!(engine.render_cover(b"not a pdf", 320).is_err());
        let error = engine
            .render_page(&bytes, 99, 320)
            .expect_err("page 100 must be out of range");
        assert!(format!("{error:#}").contains("out of range"));
        let error = engine
            .render_page(&bytes, 0, 0)
            .expect_err("zero width must be refused");
        assert!(format!("{error:#}").contains("greater than zero"));
    }
}
