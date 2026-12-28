//! PDF/EPUB byte sniffing and web-page detection.
//!
//! Pinned by `spec/fixtures/import-sniffing.json` and the sample files in
//! `spec/fixtures/files/`.

use std::io::{Cursor, Read};

use zip::ZipArchive;

const PDF_MAGIC: &[u8] = b"%PDF-";
const EPUB_MIMETYPE: &[u8] = b"application/epub+zip";
const EPUB_CONTAINER: &str = "META-INF/container.xml";

/// What a byte header alone can prove: a PDF, or that the bytes are a ZIP
/// container. EPUB needs the archive entries, so the header cannot confirm it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderFormat {
    Pdf,
    Zip,
}

/// The result of looking at a header/preview of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderSniff {
    pub format: Option<HeaderFormat>,
    pub web_page: bool,
}

/// The book format a complete file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Pdf,
    Epub,
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(PDF_MAGIC)
}

/// A ZIP local-file, empty-archive, or spanned header.
pub fn is_zip(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0x50, 0x4b, 0x03, 0x04])
            | Some([0x50, 0x4b, 0x05, 0x06])
            | Some([0x50, 0x4b, 0x07, 0x08])
    )
}

/// Whether the bytes look like an HTML/XML web page.
///
/// An optional UTF-8 BOM and leading whitespace are trimmed, then the lowercase
/// header must start with `<!doctype html`, `<html`, or `<?xml` and contain
/// `<html`.
pub fn is_web_page(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let mut trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix('\u{feff}') {
        trimmed = rest.trim_start();
    }
    let lowercase = trimmed.to_ascii_lowercase();
    // A doctype or <html> start is enough on its own (the fixture's
    // `<!Doctype html>` download page has no separate `<html` tag); an XML
    // prologue only counts when an `<html` element follows it.
    lowercase.starts_with("<!doctype html")
        || lowercase.starts_with("<html")
        || (lowercase.starts_with("<?xml") && lowercase.contains("<html"))
}

/// Header probe: prove PDF, identify a ZIP container, and detect a web page.
pub fn sniff_header(bytes: &[u8]) -> HeaderSniff {
    let format = if is_pdf(bytes) {
        Some(HeaderFormat::Pdf)
    } else if is_zip(bytes) {
        Some(HeaderFormat::Zip)
    } else {
        None
    };
    HeaderSniff {
        format,
        web_page: is_web_page(bytes),
    }
}

/// Whether `bytes` is a ZIP archive with either a `mimetype` entry whose
/// contents start with `application/epub+zip` or a `META-INF/container.xml`
/// entry.
pub fn is_epub(bytes: &[u8]) -> bool {
    if !is_zip(bytes) {
        return false;
    }

    let Ok(mut archive) = ZipArchive::new(Cursor::new(bytes)) else {
        return false;
    };

    if archive.by_name(EPUB_CONTAINER).is_ok() {
        return true;
    }

    let Ok(mut mimetype) = archive.by_name("mimetype") else {
        return false;
    };
    let mut prefix = [0u8; EPUB_MIMETYPE.len()];
    let mut read = 0;
    while read < prefix.len() {
        match mimetype.read(&mut prefix[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(_) => return false,
        }
    }
    prefix[..read].starts_with(EPUB_MIMETYPE)
}

/// The import format of a complete file, or `None` when it is neither a PDF
/// nor an EPUB (including a plain ZIP that is not an EPUB).
pub fn detect_format(bytes: &[u8]) -> Option<ImportFormat> {
    if is_pdf(bytes) {
        Some(ImportFormat::Pdf)
    } else if is_epub(bytes) {
        Some(ImportFormat::Epub)
    } else {
        None
    }
}
