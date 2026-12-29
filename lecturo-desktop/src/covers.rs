//! Document covers: a PDF's first page via PDFium, or an EPUB's declared cover
//! image, normalised to PNG and cached under a deterministic file name.
//!
//! A document without a determinable cover returns `None`; the library UI shows
//! the document's initial tile instead (PRD F7).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::models::DocumentFormat;
use crate::reader::epub::read_epub_cover;
use crate::reader::PdfEngine;

/// Default pixel width for a rendered PDF cover.
pub const DEFAULT_COVER_WIDTH: u32 = 320;

/// The deterministic cache file name for a document's cover.
///
/// Document ids are UUIDv7 strings in production; anything outside
/// `[A-Za-z0-9._-]` is replaced so the result is always a single safe path
/// component.
pub fn cover_file_name(document_id: &str) -> String {
    let mut safe = String::with_capacity(document_id.len() + 4);
    for character in document_id.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            safe.push(character);
        } else {
            safe.push('_');
        }
    }
    let safe = safe.trim_matches('.');
    if safe.is_empty() {
        "document.png".to_owned()
    } else {
        format!("{safe}.png")
    }
}

/// The deterministic cache path for a document's cover inside `covers_dir`.
pub fn cover_path(covers_dir: &Path, document_id: &str) -> PathBuf {
    covers_dir.join(cover_file_name(document_id))
}

/// Marker file recording that a document has no determinable cover (or that
/// cover extraction failed), so the library never re-runs PDFium work for it.
pub fn negative_cover_path(covers_dir: &Path, document_id: &str) -> PathBuf {
    covers_dir.join(format!("{}.no-cover", cover_file_name(document_id)))
}

/// Whether a negative cover result is cached for this document.
pub fn has_negative_cover(covers_dir: &Path, document_id: &str) -> bool {
    negative_cover_path(covers_dir, document_id).is_file()
}

/// Caches a negative cover result for this document.
pub fn mark_negative_cover(covers_dir: &Path, document_id: &str) -> Result<()> {
    fs::create_dir_all(covers_dir)
        .with_context(|| format!("creating cover directory {}", covers_dir.display()))?;
    fs::write(negative_cover_path(covers_dir, document_id), b"no-cover")
        .with_context(|| format!("writing negative cover marker for {document_id}"))?;
    Ok(())
}

/// Reads a cached cover when one exists and is non-empty.
pub fn load_cached_cover(cache_path: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(cache_path).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

/// Builds cover PNG bytes for a document without touching the disk.
///
/// - **PDF**: renders page one with PDFium (loading the engine when `pdf_engine`
///   is `None`). A PDF with no usable page is an error.
/// - **EPUB**: extracts the package's cover image, or the first manifest image
///   as a fallback, and re-encodes it as PNG. `Ok(None)` when the book has no
///   decodable cover image; the caller should show the initial tile.
pub fn render_cover_png(
    file_bytes: &[u8],
    format: DocumentFormat,
    pdf_engine: Option<&PdfEngine>,
) -> Result<Option<Vec<u8>>> {
    match format {
        DocumentFormat::Pdf => {
            let loaded;
            let engine = match pdf_engine {
                Some(engine) => engine,
                None => {
                    loaded = PdfEngine::load().context("loading PDFium to render a cover")?;
                    &loaded
                }
            };
            let png = engine
                .render_cover(file_bytes, DEFAULT_COVER_WIDTH)
                .context("rendering the PDF cover")?;
            Ok(Some(png))
        }
        DocumentFormat::Epub => {
            let Some(cover) = read_epub_cover(file_bytes).context("reading the EPUB cover")? else {
                return Ok(None);
            };
            Ok(normalize_cover_png(&cover.bytes))
        }
    }
}

/// Decodes the extracted image and encodes it as PNG. A corrupt or unsupported
/// image (for example SVG) simply has no determinable cover.
fn normalize_cover_png(original: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(original).ok()?;
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    if png.is_empty() {
        None
    } else {
        Some(png)
    }
}

/// Returns the cover bytes, generating and caching them at `cache_path` when
/// the cache is absent or empty. Parent directories are created as needed.
/// `Ok(None)` means the document has no determinable cover; nothing is written.
pub fn ensure_cover_at(
    cache_path: &Path,
    file_bytes: &[u8],
    format: DocumentFormat,
    pdf_engine: Option<&PdfEngine>,
) -> Result<Option<Vec<u8>>> {
    if let Some(cached) = load_cached_cover(cache_path) {
        return Ok(Some(cached));
    }
    let Some(png) = render_cover_png(file_bytes, format, pdf_engine)? else {
        return Ok(None);
    };
    if let Some(parent) = cache_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating cover directory {}", parent.display()))?;
        }
    }
    fs::write(cache_path, &png)
        .with_context(|| format!("writing cover cache {}", cache_path.display()))?;
    Ok(Some(png))
}

/// Convenience over [`ensure_cover_at`] using the deterministic
/// [`cover_path`] for `document_id`.
pub fn ensure_cover(
    covers_dir: &Path,
    document_id: &str,
    file_bytes: &[u8],
    format: DocumentFormat,
    pdf_engine: Option<&PdfEngine>,
) -> Result<Option<Vec<u8>>> {
    ensure_cover_at(
        &cover_path(covers_dir, document_id),
        file_bytes,
        format,
        pdf_engine,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    use zip::write::SimpleFileOptions;

    fn sample_cover_png() -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(2, 3, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode sample cover");
        png
    }

    fn temp_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("lecturo-covers-test-{name}-{unique}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn epub_with_cover(cover: Option<&[u8]>) -> Vec<u8> {
        let mut files: Vec<(&str, &[u8])> = vec![
            (
                "META-INF/container.xml",
                br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Cover Book</dc:title></metadata><manifest><item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/><item id="c1" href="chapter1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
            ),
            (
                "OEBPS/chapter1.xhtml",
                br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Cover test chapter.</p></body></html>"#,
            ),
        ];
        if let Some(cover) = cover {
            files.push(("OEBPS/images/cover.png", cover));
        }
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            writer.start_file("mimetype", options).unwrap();
            writer.write_all(b"application/epub+zip").unwrap();
            for (name, bytes) in files {
                writer.start_file(name, options).unwrap();
                writer.write_all(bytes).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn cache_keys_are_deterministic_and_safe() {
        assert_eq!(cover_file_name("doc-123"), "doc-123.png");
        assert_eq!(cover_file_name("a/b c"), "a_b_c.png");
        assert_eq!(cover_file_name(""), "document.png");
        assert_eq!(
            cover_path(Path::new("/tmp/covers"), "doc-123"),
            PathBuf::from("/tmp/covers/doc-123.png")
        );
    }

    #[test]
    fn epub_cover_is_extracted_as_png_and_cached() {
        let source_png = sample_cover_png();
        let bytes = epub_with_cover(Some(&source_png));
        let cover = render_cover_png(&bytes, DocumentFormat::Epub, None)
            .expect("render epub cover")
            .expect("epub has a cover");
        assert!(cover.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded = image::load_from_memory(&cover).expect("decode normalized cover");
        assert_eq!((decoded.width(), decoded.height()), (2, 3));

        let dir = temp_dir("epub");
        let covers_dir = dir.join("covers");
        let cached = ensure_cover(&covers_dir, "book-id", &bytes, DocumentFormat::Epub, None)
            .expect("ensure cover")
            .expect("cover bytes");
        assert_eq!(cached, cover);
        let path = cover_path(&covers_dir, "book-id");
        assert_eq!(fs::read(&path).expect("cached cover file"), cover);
        assert_eq!(load_cached_cover(&path), Some(cover));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn epub_without_a_cover_yields_none_and_writes_nothing() {
        let bytes = epub_with_cover(None);
        assert_eq!(
            render_cover_png(&bytes, DocumentFormat::Epub, None).expect("render"),
            None
        );
        let dir = temp_dir("missing");
        let path = cover_path(&dir, "no-cover");
        assert_eq!(
            ensure_cover_at(&path, &bytes, DocumentFormat::Epub, None).expect("ensure"),
            None
        );
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn negative_cover_markers_are_cached_per_document() {
        let dir = temp_dir("negative");
        let covers_dir = dir.join("covers");
        assert!(!has_negative_cover(&covers_dir, "book-a"));
        mark_negative_cover(&covers_dir, "book-a").expect("mark negative");
        assert!(has_negative_cover(&covers_dir, "book-a"));
        assert!(!has_negative_cover(&covers_dir, "book-b"));
        // A negative marker never masquerades as a cover image.
        assert_eq!(load_cached_cover(&cover_path(&covers_dir, "book-a")), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pdf_cover_uses_the_first_page_and_a_cache_hit_needs_no_engine() {
        let engine = match PdfEngine::load() {
            Ok(engine) => engine,
            Err(error) => {
                eprintln!("Skipping PDFium cover test: {error:#}");
                return;
            }
        };
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdf");
        let bytes = fs::read(sample).expect("read sample pdf");
        let cover = render_cover_png(&bytes, DocumentFormat::Pdf, Some(&engine))
            .expect("render pdf cover")
            .expect("pdf always has a cover");
        assert!(cover.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded = image::load_from_memory(&cover).expect("decode pdf cover");
        assert!(decoded.width() > 0 && decoded.height() > 0);
        assert!(decoded.width() <= DEFAULT_COVER_WIDTH + 1);

        let dir = temp_dir("pdf");
        let path = cover_path(&dir, "sample");
        let first = ensure_cover_at(&path, &bytes, DocumentFormat::Pdf, Some(&engine))
            .expect("ensure")
            .expect("cover");
        assert_eq!(first, cover);
        // The cached bytes are returned even when regeneration would fail.
        let cached = ensure_cover_at(&path, b"not a pdf", DocumentFormat::Pdf, None)
            .expect("cache hit")
            .expect("cached cover");
        assert_eq!(cached, cover);
        let _ = fs::remove_dir_all(&dir);
    }
}
