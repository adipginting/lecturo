//! EPUB reading: container.xml → OPF spine → chapter text, standard metadata,
//! table-of-contents titles, and the cover image.
//!
//! Text extraction from XHTML is deliberately light: no CSS, images, reflow, or
//! pagination. It keeps the reader surface from being PDF-only and gives a real
//! `(excerpt, locator)` source for EPUB documents.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read};

use anyhow::{anyhow, Context, Result};
use quick_xml::events::{BytesRef, BytesStart, BytesText, Event};
use quick_xml::Reader;
use zip::ZipArchive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubChapter {
    /// The table of contents label when the book has one, otherwise a heading
    /// from the XHTML, otherwise "Chapter N".
    pub title: String,
    /// Plain text: paragraphs separated by blank lines.
    pub text: String,
}

/// A cover image carried in the EPUB archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubCover {
    /// Archive entry path, for example `OEBPS/images/cover.jpg`.
    pub href: String,
    /// The manifest's declared media type, or one guessed from the extension.
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubBook {
    pub title: String,
    /// The primary `dc:creator`, when the package carries one.
    pub author: Option<String>,
    pub chapters: Vec<EpubChapter>,
    /// The cover image, when the package declares one or ships a manifest image.
    pub cover: Option<EpubCover>,
}

impl EpubBook {
    /// The whole book as one plain-text string: title, author, chapter titles,
    /// and prose. Used by skills and search.
    pub fn full_text(&self) -> String {
        let mut text = self.title.clone();
        if let Some(author) = self
            .author
            .as_deref()
            .map(str::trim)
            .filter(|author| !author.is_empty())
        {
            text.push_str("\nby ");
            text.push_str(author);
        }
        for chapter in &self.chapters {
            text.push_str("\n\n");
            let title = chapter.title.trim();
            if !title.is_empty() {
                text.push_str(title);
                text.push_str("\n\n");
            }
            text.push_str(&chapter.text);
        }
        text
    }
}

/// Reads an EPUB and returns its whole text via [`EpubBook::full_text`].
pub fn read_epub_text(bytes: &[u8]) -> Result<String> {
    Ok(read_epub(bytes)?.full_text())
}

/// Reads only the cover image from an EPUB, without extracting chapters.
pub fn read_epub_cover(bytes: &[u8]) -> Result<Option<EpubCover>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).context("opening EPUB as a ZIP")?;
    let (package, base_dir) = read_package(&mut archive)?;
    Ok(extract_cover(&mut archive, &package, &base_dir))
}

#[derive(Debug, Clone)]
struct ManifestItem {
    href: String,
    media_type: String,
    properties: String,
}

#[derive(Debug, Default)]
struct OpfPackage {
    title: Option<String>,
    author: Option<String>,
    manifest: HashMap<String, ManifestItem>,
    manifest_order: Vec<String>,
    spine: Vec<String>,
    spine_toc: Option<String>,
    cover_id: Option<String>,
    guide_cover: Option<String>,
}

/// Reads an EPUB from bytes into its metadata, chapters, and cover image.
pub fn read_epub(bytes: &[u8]) -> Result<EpubBook> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).context("opening EPUB as a ZIP")?;
    let (package, base_dir) = read_package(&mut archive)?;
    let toc = chapter_titles(&mut archive, &package, &base_dir);

    let mut chapters = Vec::new();
    for idref in &package.spine {
        let Some(item) = package.manifest.get(idref) else {
            continue;
        };
        let path = resolve_href(&base_dir, &item.href);
        let Ok(Some(entry)) = read_entry_bytes(&mut archive, &path) else {
            // A missing or unreadable spine item must not lose the rest of the book.
            continue;
        };
        let xhtml = String::from_utf8_lossy(&entry);
        let (heading, text) = extract_xhtml_text(&xhtml);
        if text.trim().is_empty() {
            continue;
        }
        chapters.push(chapter_from(&toc, &path, heading, text, chapters.len()));
    }
    if chapters.is_empty() {
        // Some EPUBs have no usable spine; fall back to every XHTML-ish entry.
        let mut names: Vec<String> = archive
            .file_names()
            .filter_map(|name| name.ok().map(|name| name.into_owned()))
            .collect();
        names.sort();
        for name in names {
            let lower = name.to_ascii_lowercase();
            let is_markup =
                lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm");
            if !is_markup {
                continue;
            }
            let Ok(Some(entry)) = read_entry_bytes(&mut archive, &name) else {
                continue;
            };
            let xhtml = String::from_utf8_lossy(&entry);
            let (heading, text) = extract_xhtml_text(&xhtml);
            if text.trim().is_empty() {
                continue;
            }
            chapters.push(chapter_from(&toc, &name, heading, text, chapters.len()));
        }
    }
    if chapters.is_empty() {
        return Err(anyhow!("EPUB contained no readable chapters"));
    }
    let cover = extract_cover(&mut archive, &package, &base_dir);
    Ok(EpubBook {
        title: package.title.unwrap_or_else(|| "Untitled".to_owned()),
        author: package.author,
        chapters,
        cover,
    })
}

fn chapter_from(
    toc: &HashMap<String, String>,
    path: &str,
    heading: Option<String>,
    text: String,
    index: usize,
) -> EpubChapter {
    let title = toc
        .get(path)
        .cloned()
        .or_else(|| heading.filter(|title| !title.trim().is_empty()))
        .unwrap_or_else(|| format!("Chapter {}", index + 1));
    EpubChapter { title, text }
}

fn read_package(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<(OpfPackage, String)> {
    let container = read_entry_string(archive, "META-INF/container.xml")?
        .ok_or_else(|| anyhow!("EPUB is missing META-INF/container.xml"))?;
    let opf_path = rootfile_path(&container)?
        .ok_or_else(|| anyhow!("EPUB container.xml has no rootfile full-path"))?;
    let opf_path = normalize_archive_path(&opf_path);
    let opf_text = read_entry_string(archive, &opf_path)?
        .ok_or_else(|| anyhow!("EPUB package document {opf_path} is missing"))?;
    let package = parse_opf(&opf_text)?;
    let base_dir = directory_of(&opf_path).to_owned();
    Ok((package, base_dir))
}

fn normalize_archive_path(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .trim_start_matches("./")
        .to_owned()
}

fn directory_of(path: &str) -> &str {
    path.rsplit_once('/')
        .map(|(directory, _)| directory)
        .unwrap_or("")
}

fn has_token(value: &str, token: &str) -> bool {
    value
        .split_whitespace()
        .any(|part| part.eq_ignore_ascii_case(token))
}

fn unescape_xml(raw: &str) -> String {
    quick_xml::escape::unescape(raw)
        .map(Cow::into_owned)
        .unwrap_or_else(|_| raw.to_owned())
}

fn decode_text(text: &BytesText<'_>) -> String {
    let decoded = text.decode().map(Cow::into_owned).unwrap_or_default();
    unescape_xml(&decoded)
}

fn decode_reference(reference: &BytesRef<'_>) -> String {
    match reference.resolve_char_ref() {
        Ok(Some(character)) => character.to_string(),
        Ok(None) => {
            let name = reference.decode().map(Cow::into_owned).unwrap_or_default();
            quick_xml::escape::resolve_predefined_entity(&name)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("&{name};"))
        }
        Err(_) => String::new(),
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn read_entry_bytes(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Option<Vec<u8>>> {
    let cleaned = name.trim().replace('\\', "/");
    let cleaned = cleaned.trim_start_matches('/').trim_start_matches("./");
    let mut candidates = vec![cleaned.to_owned()];
    let decoded = percent_decode(cleaned);
    if decoded != cleaned {
        candidates.push(decoded);
    }

    let mut actual: Option<String> = None;
    for candidate in &candidates {
        if archive.by_name(candidate).is_ok() {
            actual = Some(candidate.clone());
            break;
        }
    }
    if actual.is_none() {
        let lowercase: Vec<String> = candidates
            .iter()
            .map(|candidate| candidate.to_ascii_lowercase())
            .collect();
        for file_name in archive.file_names() {
            let Ok(file_name) = file_name else {
                continue;
            };
            let lower = file_name.as_ref().to_ascii_lowercase();
            if lowercase.iter().any(|candidate| candidate == &lower) {
                actual = Some(file_name.into_owned());
                break;
            }
        }
    }
    let Some(actual) = actual else {
        return Ok(None);
    };
    match archive.by_name(&actual) {
        Ok(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .with_context(|| format!("reading EPUB entry {actual}"))?;
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(error).with_context(|| format!("opening EPUB entry {actual}")),
    }
}

fn read_entry_string(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Option<String>> {
    Ok(read_entry_bytes(archive, name)?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|byte| *byte == b':') {
        Some(index) => &raw[index + 1..],
        None => raw,
    }
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    for attribute in element.attributes().with_checks(false).flatten() {
        if !local_name(attribute.key.as_ref()).eq_ignore_ascii_case(name.as_bytes()) {
            continue;
        }
        let raw = String::from_utf8_lossy(attribute.value.as_ref());
        return Some(unescape_xml(&raw));
    }
    None
}

fn rootfile_path(container_xml: &str) -> Result<Option<String>> {
    let mut reader = Reader::from_str(container_xml);
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                if local_name(element.name().as_ref()) == b"rootfile" {
                    if let Some(path) = attribute(&element, "full-path") {
                        return Ok(Some(path));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(error).context("parsing container.xml"),
            _ => {}
        }
        buffer.clear();
    }
    Ok(None)
}

fn add_manifest_item(element: &BytesStart<'_>, package: &mut OpfPackage) {
    let Some(id) = attribute(element, "id") else {
        return;
    };
    let Some(href) = attribute(element, "href") else {
        return;
    };
    let media_type = attribute(element, "media-type").unwrap_or_default();
    let properties = attribute(element, "properties").unwrap_or_default();
    let replaced = package.manifest.insert(
        id.clone(),
        ManifestItem {
            href,
            media_type,
            properties,
        },
    );
    if replaced.is_none() {
        package.manifest_order.push(id);
    }
}

fn read_cover_meta(element: &BytesStart<'_>, package: &mut OpfPackage) {
    let name = attribute(element, "name").unwrap_or_default();
    if !name.trim().eq_ignore_ascii_case("cover") || package.cover_id.is_some() {
        return;
    }
    if let Some(content) = attribute(element, "content") {
        let content = content.trim();
        if !content.is_empty() {
            package.cover_id = Some(content.to_owned());
        }
    }
}

fn read_guide_reference(element: &BytesStart<'_>, package: &mut OpfPackage) {
    let kind = attribute(element, "type")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if package.guide_cover.is_some() || (kind != "cover" && kind != "cover-image") {
        return;
    }
    if let Some(href) = attribute(element, "href") {
        let href = href.trim();
        if !href.is_empty() {
            package.guide_cover = Some(href.to_owned());
        }
    }
}

#[derive(Clone, Copy)]
enum Capture {
    Title,
    Creator,
}

fn parse_opf(opf: &str) -> Result<OpfPackage> {
    let mut reader = Reader::from_str(opf);
    let mut buffer = Vec::new();
    let mut package = OpfPackage::default();
    let mut capture: Option<Capture> = None;
    let mut captured = String::new();
    let mut creator_role: Option<String> = None;
    let mut first_creator: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => match local_name(element.name().as_ref()) {
                b"item" => add_manifest_item(&element, &mut package),
                b"itemref" => {
                    if let Some(idref) = attribute(&element, "idref") {
                        package.spine.push(idref);
                    }
                }
                b"spine" => {
                    if let Some(toc) = attribute(&element, "toc") {
                        package.spine_toc = Some(toc);
                    }
                }
                b"meta" => read_cover_meta(&element, &mut package),
                b"reference" => read_guide_reference(&element, &mut package),
                b"title" if capture.is_none() && package.title.is_none() => {
                    capture = Some(Capture::Title);
                    captured.clear();
                }
                b"creator" if capture.is_none() => {
                    capture = Some(Capture::Creator);
                    captured.clear();
                    creator_role = attribute(&element, "role");
                }
                _ => {}
            },
            Ok(Event::Empty(element)) => match local_name(element.name().as_ref()) {
                b"item" => add_manifest_item(&element, &mut package),
                b"itemref" => {
                    if let Some(idref) = attribute(&element, "idref") {
                        package.spine.push(idref);
                    }
                }
                b"spine" => {
                    if let Some(toc) = attribute(&element, "toc") {
                        package.spine_toc = Some(toc);
                    }
                }
                b"meta" => read_cover_meta(&element, &mut package),
                b"reference" => read_guide_reference(&element, &mut package),
                _ => {}
            },
            Ok(Event::Text(text)) if capture.is_some() => {
                captured.push_str(&decode_text(&text));
            }
            Ok(Event::CData(data)) if capture.is_some() => {
                captured.push_str(&String::from_utf8_lossy(data.as_ref()));
            }
            Ok(Event::GeneralRef(reference)) if capture.is_some() => {
                captured.push_str(&decode_reference(&reference));
            }
            Ok(Event::End(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                match capture {
                    Some(Capture::Title) if name.as_slice() == b"title" => {
                        package.title = non_empty(&captured);
                        capture = None;
                        captured.clear();
                    }
                    Some(Capture::Creator) if name.as_slice() == b"creator" => {
                        if let Some(value) = non_empty(&captured) {
                            let role = creator_role.take().unwrap_or_default().to_ascii_lowercase();
                            if package.author.is_none() && (role.is_empty() || role == "aut") {
                                package.author = Some(value.clone());
                            }
                            if first_creator.is_none() {
                                first_creator = Some(value);
                            }
                        } else {
                            creator_role = None;
                        }
                        capture = None;
                        captured.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(error).context("parsing OPF package document"),
            _ => {}
        }
        buffer.clear();
    }
    if package.author.is_none() {
        package.author = first_creator;
    }
    package.title = package
        .title
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty());
    package.author = package
        .author
        .map(|author| author.trim().to_owned())
        .filter(|author| !author.is_empty());
    Ok(package)
}

fn is_markup_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
}

fn is_image_href(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn is_image_item(item: &ManifestItem) -> bool {
    item.media_type
        .trim()
        .to_ascii_lowercase()
        .starts_with("image/")
        || is_image_href(&item.href)
}

fn guess_media_type(path: &str) -> String {
    let extension = path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let media_type = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    };
    media_type.to_owned()
}

fn read_cover_item(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    base_dir: &str,
    href: &str,
    declared_media_type: Option<&str>,
) -> Option<EpubCover> {
    let path = resolve_href(base_dir, href);
    let bytes = read_entry_bytes(archive, &path).ok().flatten()?;
    let declared = declared_media_type.map(str::trim).filter(|media_type| {
        !media_type.is_empty() && !media_type.eq_ignore_ascii_case("application/octet-stream")
    });
    let media_type = declared
        .map(str::to_owned)
        .unwrap_or_else(|| guess_media_type(&path));
    Some(EpubCover {
        href: path,
        media_type,
        bytes,
    })
}

fn first_image_reference(markup: &str) -> Option<String> {
    let mut reader = Reader::from_str(markup);
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                let reference = match name.as_slice() {
                    b"img" => attribute(&element, "src"),
                    b"image" => attribute(&element, "href").or_else(|| attribute(&element, "src")),
                    b"object" => attribute(&element, "data"),
                    _ => None,
                };
                if let Some(reference) = reference {
                    let reference = reference.trim();
                    if !reference.is_empty() && !reference.to_ascii_lowercase().starts_with("data:")
                    {
                        return Some(reference.to_owned());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    None
}

fn cover_from_page(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    base_dir: &str,
    page_href: &str,
) -> Option<EpubCover> {
    let page_path = resolve_href(base_dir, page_href);
    let markup_bytes = read_entry_bytes(archive, &page_path).ok().flatten()?;
    let markup = String::from_utf8_lossy(&markup_bytes);
    let image_reference = first_image_reference(&markup)?;
    let page_dir = directory_of(&page_path).to_owned();
    let image_path = resolve_href(&page_dir, &image_reference);
    let bytes = read_entry_bytes(archive, &image_path).ok().flatten()?;
    Some(EpubCover {
        media_type: guess_media_type(&image_path),
        href: image_path,
        bytes,
    })
}

fn cover_for_manifest_item(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    base_dir: &str,
    item: &ManifestItem,
) -> Option<EpubCover> {
    if is_markup_path(&item.href) {
        cover_from_page(archive, base_dir, &item.href)
    } else {
        read_cover_item(archive, base_dir, &item.href, Some(&item.media_type))
    }
}

fn cover_from_guide(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    base_dir: &str,
    guide_href: &str,
) -> Option<EpubCover> {
    let resolved = resolve_href(base_dir, guide_href);
    if is_markup_path(&resolved) {
        cover_from_page(archive, base_dir, guide_href)
    } else if is_image_href(&resolved) {
        read_cover_item(archive, base_dir, guide_href, None)
    } else {
        cover_from_page(archive, base_dir, guide_href)
            .or_else(|| read_cover_item(archive, base_dir, guide_href, None))
    }
}

/// Finds the cover: EPUB3 `properties="cover-image"`, EPUB2
/// `<meta name="cover">`, a guide/reference cover (image or cover page), then a
/// cover-named manifest image, then the first manifest image.
fn extract_cover(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    package: &OpfPackage,
    base_dir: &str,
) -> Option<EpubCover> {
    for id in &package.manifest_order {
        let Some(item) = package.manifest.get(id) else {
            continue;
        };
        if has_token(&item.properties, "cover-image") {
            if let Some(cover) = cover_for_manifest_item(archive, base_dir, item) {
                return Some(cover);
            }
        }
    }
    if let Some(cover_id) = &package.cover_id {
        if let Some(item) = package.manifest.get(cover_id) {
            if let Some(cover) = cover_for_manifest_item(archive, base_dir, item) {
                return Some(cover);
            }
        }
    }
    if let Some(guide_href) = &package.guide_cover {
        if let Some(cover) = cover_from_guide(archive, base_dir, guide_href) {
            return Some(cover);
        }
    }
    let mut images: Vec<&ManifestItem> = package
        .manifest_order
        .iter()
        .filter_map(|id| package.manifest.get(id))
        .filter(|item| is_image_item(item))
        .collect();
    images.sort_by_key(|item| !item.href.to_ascii_lowercase().contains("cover"));
    for item in images {
        if let Some(cover) = read_cover_item(archive, base_dir, &item.href, Some(&item.media_type))
        {
            return Some(cover);
        }
    }
    None
}

fn chapter_titles(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    package: &OpfPackage,
    base_dir: &str,
) -> HashMap<String, String> {
    let titles = nav_titles(archive, package, base_dir);
    if !titles.is_empty() {
        return titles;
    }
    ncx_titles(archive, package, base_dir)
}

fn nav_titles(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    package: &OpfPackage,
    base_dir: &str,
) -> HashMap<String, String> {
    let Some(nav) = package
        .manifest_order
        .iter()
        .filter_map(|id| package.manifest.get(id))
        .find(|item| has_token(&item.properties, "nav"))
    else {
        return HashMap::new();
    };
    let nav_path = resolve_href(base_dir, &nav.href);
    let Ok(Some(bytes)) = read_entry_bytes(archive, &nav_path) else {
        return HashMap::new();
    };
    let markup = String::from_utf8_lossy(&bytes);
    let links = parse_nav_links(&markup, directory_of(&nav_path));
    let has_toc_nav = links.iter().any(|link| link.0);
    let mut titles = HashMap::new();
    for (is_toc, path, label) in links {
        if has_toc_nav && !is_toc {
            continue;
        }
        titles.entry(path).or_insert(label);
    }
    titles
}

struct ActiveLink {
    href: String,
    text: String,
    toc: bool,
}

fn parse_nav_links(markup: &str, base_dir: &str) -> Vec<(bool, String, String)> {
    let mut reader = Reader::from_str(markup);
    let mut buffer = Vec::new();
    let mut nav_stack: Vec<bool> = Vec::new();
    let mut active: Option<ActiveLink> = None;
    let mut links = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"nav" => {
                        let kind = attribute(&element, "type").unwrap_or_default();
                        let role = attribute(&element, "role").unwrap_or_default();
                        let is_toc = has_token(&kind, "toc") || has_token(&role, "doc-toc");
                        nav_stack.push(is_toc);
                    }
                    b"a" if !nav_stack.is_empty() && active.is_none() => {
                        if let Some(href) = attribute(&element, "href") {
                            let href = href.trim().to_owned();
                            if !href.is_empty() {
                                active = Some(ActiveLink {
                                    href,
                                    text: String::new(),
                                    toc: nav_stack.last().copied().unwrap_or(false),
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(text)) => {
                if let Some(link) = active.as_mut() {
                    link.text.push_str(&decode_text(&text));
                }
            }
            Ok(Event::CData(data)) => {
                if let Some(link) = active.as_mut() {
                    link.text.push_str(&String::from_utf8_lossy(data.as_ref()));
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if let Some(link) = active.as_mut() {
                    link.text.push_str(&decode_reference(&reference));
                }
            }
            Ok(Event::End(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"a" => {
                        if let Some(link) = active.take() {
                            let label = collapse(&link.text);
                            if !label.is_empty() {
                                links.push((link.toc, resolve_href(base_dir, &link.href), label));
                            }
                        }
                    }
                    b"nav" => {
                        nav_stack.pop();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    links
}

fn ncx_titles(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    package: &OpfPackage,
    base_dir: &str,
) -> HashMap<String, String> {
    let mut candidate_ids: Vec<&str> = Vec::new();
    if let Some(id) = package.spine_toc.as_deref() {
        if package.manifest.contains_key(id) {
            candidate_ids.push(id);
        }
    }
    for id in &package.manifest_order {
        if let Some(item) = package.manifest.get(id) {
            let lower = item.href.to_ascii_lowercase();
            let is_ncx = item
                .media_type
                .trim()
                .eq_ignore_ascii_case("application/x-dtbncx+xml")
                || lower.ends_with(".ncx");
            if is_ncx && !candidate_ids.contains(&id.as_str()) {
                candidate_ids.push(id.as_str());
            }
        }
    }
    for id in candidate_ids {
        let Some(item) = package.manifest.get(id) else {
            continue;
        };
        let path = resolve_href(base_dir, &item.href);
        let Ok(Some(bytes)) = read_entry_bytes(archive, &path) else {
            continue;
        };
        let markup = String::from_utf8_lossy(&bytes);
        let titles = parse_ncx(&markup, directory_of(&path));
        if !titles.is_empty() {
            return titles;
        }
    }
    HashMap::new()
}

fn parse_ncx(markup: &str, base_dir: &str) -> HashMap<String, String> {
    let mut reader = Reader::from_str(markup);
    let mut buffer = Vec::new();
    let mut in_label = false;
    let mut in_text = false;
    let mut label_text = String::new();
    let mut pending_label: Option<String> = None;
    let mut titles = HashMap::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                if name.eq_ignore_ascii_case(b"navLabel") {
                    in_label = true;
                    label_text.clear();
                } else if name.eq_ignore_ascii_case(b"text") && in_label {
                    in_text = true;
                    label_text.clear();
                } else if name.eq_ignore_ascii_case(b"content") {
                    record_ncx_target(&element, base_dir, &mut pending_label, &mut titles);
                }
            }
            Ok(Event::Empty(element)) => {
                if local_name(element.name().as_ref()).eq_ignore_ascii_case(b"content") {
                    record_ncx_target(&element, base_dir, &mut pending_label, &mut titles);
                }
            }
            Ok(Event::Text(text)) if in_text => label_text.push_str(&decode_text(&text)),
            Ok(Event::CData(data)) if in_text => {
                label_text.push_str(&String::from_utf8_lossy(data.as_ref()));
            }
            Ok(Event::GeneralRef(reference)) if in_text => {
                label_text.push_str(&decode_reference(&reference));
            }
            Ok(Event::End(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                if name.eq_ignore_ascii_case(b"text") && in_text {
                    in_text = false;
                } else if name.eq_ignore_ascii_case(b"navLabel") && in_label {
                    in_label = false;
                    let label = collapse(&label_text);
                    pending_label = if label.is_empty() { None } else { Some(label) };
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    titles
}

fn record_ncx_target(
    element: &BytesStart<'_>,
    base_dir: &str,
    pending_label: &mut Option<String>,
    titles: &mut HashMap<String, String>,
) {
    let Some(label) = pending_label.take() else {
        return;
    };
    let Some(src) = attribute(element, "src") else {
        return;
    };
    let src = src.trim();
    if src.is_empty() {
        return;
    }
    titles.entry(resolve_href(base_dir, src)).or_insert(label);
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

fn resolve_href(base_dir: &str, href: &str) -> String {
    let without_fragment = href.split('#').next().unwrap_or(href);
    let decoded = percent_decode(without_fragment);
    let path = decoded.split('?').next().unwrap_or(decoded.as_str());
    let mut parts: Vec<&str> = Vec::new();
    for part in base_dir.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_block(name: &[u8]) -> bool {
    matches!(
        name,
        b"p" | b"div"
            | b"section"
            | b"article"
            | b"li"
            | b"ul"
            | b"ol"
            | b"h1"
            | b"h2"
            | b"h3"
            | b"h4"
            | b"h5"
            | b"h6"
            | b"blockquote"
            | b"tr"
            | b"table"
            | b"br"
            | b"hr"
            | b"pre"
            | b"figcaption"
            | b"header"
            | b"footer"
            | b"nav"
            | b"main"
            | b"aside"
            | b"dl"
            | b"dt"
            | b"dd"
    )
}

fn is_heading(name: &[u8]) -> bool {
    matches!(name, b"h1" | b"h2" | b"h3")
}

fn is_skipped(name: &[u8]) -> bool {
    matches!(name, b"head" | b"script" | b"style")
}

fn flush_block(blocks: &mut Vec<String>, current: &mut String) {
    let text = collapse(current);
    current.clear();
    if !text.is_empty() {
        blocks.push(text);
    }
}

/// Extracts (first heading, plain text) from an XHTML chapter.
fn extract_xhtml_text(xhtml: &str) -> (Option<String>, String) {
    let mut reader = Reader::from_str(xhtml);
    let mut buffer = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut skip_depth = 0usize;
    let mut heading: Option<String> = None;
    let mut capturing_heading: Option<String> = None;
    let mut heading_depth = 0usize;

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                if is_skipped(&name) {
                    skip_depth += 1;
                } else if skip_depth == 0 {
                    if is_block(&name) {
                        flush_block(&mut blocks, &mut current);
                    } else if !current.is_empty() && !current.ends_with(char::is_whitespace) {
                        current.push(' ');
                    }
                    if heading.is_none() && is_heading(&name) {
                        heading_depth += 1;
                        if capturing_heading.is_none() {
                            capturing_heading = Some(String::new());
                        }
                    }
                }
            }
            Ok(Event::Empty(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                if skip_depth == 0 && is_block(&name) {
                    flush_block(&mut blocks, &mut current);
                }
            }
            Ok(Event::End(element)) => {
                let name = local_name(element.name().as_ref()).to_vec();
                if is_skipped(&name) {
                    skip_depth = skip_depth.saturating_sub(1);
                } else if skip_depth == 0 {
                    if is_block(&name) {
                        flush_block(&mut blocks, &mut current);
                    } else if !current.is_empty() && !current.ends_with(char::is_whitespace) {
                        current.push(' ');
                    }
                    if is_heading(&name) && heading_depth > 0 {
                        heading_depth -= 1;
                        if let Some(captured) = capturing_heading.take() {
                            if heading.is_none() {
                                let normalized = collapse(&captured);
                                if !normalized.is_empty() {
                                    heading = Some(normalized);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(text)) => {
                if skip_depth == 0 {
                    let decoded = decode_text(&text);
                    if let Some(captured) = capturing_heading.as_mut() {
                        captured.push_str(&decoded);
                    }
                    current.push_str(&decoded);
                }
            }
            Ok(Event::CData(data)) => {
                if skip_depth == 0 {
                    let decoded = String::from_utf8_lossy(data.as_ref()).into_owned();
                    if let Some(captured) = capturing_heading.as_mut() {
                        captured.push_str(&decoded);
                    }
                    current.push_str(&decoded);
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if skip_depth == 0 {
                    let decoded = decode_reference(&reference);
                    if let Some(captured) = capturing_heading.as_mut() {
                        captured.push_str(&decoded);
                    }
                    current.push_str(&decoded);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                // Malformed XHTML should not lose the text read so far.
                break;
            }
            _ => {}
        }
        buffer.clear();
    }
    flush_block(&mut blocks, &mut current);
    (heading, blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::Path;

    use zip::write::SimpleFileOptions;

    const PNG_A: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
    const PNG_B: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 5, 6, 7, 8];

    fn container(opf_path: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{opf_path}" media-type="application/oebps-package+xml"/></rootfiles></container>"#
        )
    }

    fn build_epub(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            writer
                .start_file("mimetype", options)
                .expect("start mimetype");
            writer
                .write_all(b"application/epub+zip")
                .expect("write mimetype");
            for (name, bytes) in files {
                writer.start_file(name, options).expect("start entry");
                writer.write_all(bytes).expect("write entry");
            }
            writer.finish().expect("finish epub");
        }
        buffer.into_inner()
    }

    #[test]
    fn reads_the_spec_fixture_and_uses_its_nav_title() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../spec/fixtures/files/minimal.epub");
        let bytes = std::fs::read(path).expect("read minimal epub");
        let book = read_epub(&bytes).expect("read minimal epub");
        assert_eq!(book.title, "Spec Fixture");
        assert!(!book.chapters.is_empty());
        assert_eq!(book.chapters[0].title, "Start");
        assert!(book.cover.is_none());
        assert!(read_epub_cover(&bytes).expect("read cover").is_none());
        assert!(book.full_text().contains("Spec Fixture"));
    }

    #[test]
    fn reads_epub3_metadata_toc_cover_and_whole_text() {
        let container_xml = container("OEBPS/package.opf");
        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Crafted &amp; Bound</dc:title>
    <dc:creator>Ada Lovelace</dc:creator>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="other" href="images/other.png" media-type="image/png"/>
    <item id="cover-img" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="ch1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/>
    <item id="missing" href="text/missing.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
    <itemref idref="missing"/>
    <itemref idref="ch2"/>
  </spine>
</package>"#;
        let nav = r#"<?xml version="1.0"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
  <nav epub:type="landmarks"><ol><li><a href="text/chapter2.xhtml">Wrong Landmark</a></li></ol></nav>
  <nav epub:type="toc"><ol>
    <li><a href="text/chapter1.xhtml#start">Opening &amp; First</a></li>
    <li><a href="text/chapter2.xhtml">Second Chapter</a></li>
  </ol></nav>
</body></html>"#;
        let chapter1 = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Ignored Heading</h1><p>First chapter prose.</p></body></html>"#;
        let chapter2 = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Second chapter prose.</p></body></html>"#;
        let bytes = build_epub(&[
            ("META-INF/container.xml", container_xml.as_bytes()),
            ("OEBPS/package.opf", opf.as_bytes()),
            ("OEBPS/nav.xhtml", nav.as_bytes()),
            ("OEBPS/text/chapter1.xhtml", chapter1.as_bytes()),
            ("OEBPS/text/chapter2.xhtml", chapter2.as_bytes()),
            ("OEBPS/images/other.png", PNG_A),
            ("OEBPS/images/cover.png", PNG_B),
        ]);

        let book = read_epub(&bytes).expect("read epub3");
        assert_eq!(book.title, "Crafted & Bound");
        assert_eq!(book.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(
            book.chapters
                .iter()
                .map(|chapter| chapter.title.as_str())
                .collect::<Vec<_>>(),
            ["Opening & First", "Second Chapter"]
        );
        assert!(book.chapters[0].text.contains("First chapter prose"));
        assert!(book.chapters[1].text.contains("Second chapter prose"));
        let cover = book.cover.as_ref().expect("cover");
        assert_eq!(cover.bytes, PNG_B);
        assert_eq!(cover.href, "OEBPS/images/cover.png");
        assert_eq!(cover.media_type, "image/png");
        assert_eq!(
            read_epub_cover(&bytes)
                .expect("cover only")
                .expect("cover")
                .bytes,
            PNG_B
        );
        let full_text = read_epub_text(&bytes).expect("whole text");
        assert_eq!(full_text, book.full_text());
        for expected in [
            "Crafted & Bound",
            "Ada Lovelace",
            "Opening & First",
            "First chapter prose",
            "Second Chapter",
            "Second chapter prose",
        ] {
            assert!(full_text.contains(expected), "missing {expected:?}");
        }
    }

    #[test]
    fn reads_epub2_meta_cover_ncx_titles_and_guide_cover() {
        let container_xml = container("OEBPS/content.opf");
        let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Older Book</dc:title>
    <dc:creator>Grace Hopper</dc:creator>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="first-img" href="images/first.png" media-type="image/png"/>
    <item id="cover-img" href="images/chosen.png" media-type="image/png"/>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="ch1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
  </spine>
</package>"#;
        let ncx = r#"<?xml version="1.0"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="p1"><navLabel><text>NCX &amp; One</text></navLabel><content src="text/chapter1.xhtml"/></navPoint>
    <navPoint id="p2"><navLabel><text>NCX Two</text></navLabel><content src="text/chapter2.xhtml"/></navPoint>
  </navMap>
</ncx>"#;
        let chapter = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Inline Heading</h1><p>Readable despite &amp; entities.</p></body></html>"#;
        let bytes = build_epub(&[
            ("META-INF/container.xml", container_xml.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/toc.ncx", ncx.as_bytes()),
            ("OEBPS/text/chapter1.xhtml", chapter.as_bytes()),
            ("OEBPS/text/chapter2.xhtml", chapter.as_bytes()),
            ("OEBPS/images/first.png", PNG_A),
            ("OEBPS/images/chosen.png", PNG_B),
        ]);

        let book = read_epub(&bytes).expect("read epub2");
        assert_eq!(book.title, "Older Book");
        assert_eq!(book.author.as_deref(), Some("Grace Hopper"));
        assert_eq!(
            book.chapters
                .iter()
                .map(|chapter| chapter.title.as_str())
                .collect::<Vec<_>>(),
            ["NCX & One", "NCX Two"]
        );
        assert!(book.chapters[0]
            .text
            .contains("Readable despite & entities."));
        assert_eq!(book.cover.as_ref().expect("cover").bytes, PNG_B);

        // Without the EPUB2 meta cover the guide's cover page picks the image.
        let opf_guide = opf
            .replace(r#"<meta name="cover" content="cover-img"/>"#, "")
            .replace(
                "</spine>",
                r#"</spine><guide><reference type="cover" title="Cover" href="cover.xhtml"/></guide>"#,
            );
        let cover_page = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><img src="images/chosen.png"/></body></html>"#;
        let bytes = build_epub(&[
            ("META-INF/container.xml", container_xml.as_bytes()),
            ("OEBPS/content.opf", opf_guide.as_bytes()),
            ("OEBPS/cover.xhtml", cover_page.as_bytes()),
            ("OEBPS/toc.ncx", ncx.as_bytes()),
            ("OEBPS/text/chapter1.xhtml", chapter.as_bytes()),
            ("OEBPS/text/chapter2.xhtml", chapter.as_bytes()),
            ("OEBPS/images/first.png", PNG_A),
            ("OEBPS/images/chosen.png", PNG_B),
        ]);
        let book = read_epub(&bytes).expect("read guided epub");
        assert_eq!(book.cover.as_ref().expect("guide cover").bytes, PNG_B);
    }

    #[test]
    fn falls_back_to_the_first_manifest_image_and_survives_missing_entries() {
        let container_xml = container("OEBPS/content.opf");
        let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Imageless Metadata</dc:title></metadata>
  <manifest>
    <item id="ch1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="missing" href="text/missing.xhtml" media-type="application/xhtml+xml"/>
    <item id="img1" href="images/plate-a.png" media-type="image/png"/>
    <item id="img2" href="images/plate-b.png" media-type="image/png"/>
  </manifest>
  <spine><itemref idref="ch1"/><itemref idref="missing"/></spine>
</package>"#;
        let chapter = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Only chapter.</p></body></html>"#;
        let bytes = build_epub(&[
            ("META-INF/container.xml", container_xml.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/text/chapter1.xhtml", chapter.as_bytes()),
            ("OEBPS/images/plate-a.png", PNG_A),
            ("OEBPS/images/plate-b.png", PNG_B),
        ]);
        let book = read_epub(&bytes).expect("read epub");
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title, "Chapter 1");
        assert_eq!(book.cover.as_ref().expect("cover").bytes, PNG_A);
    }

    #[test]
    fn malformed_or_missing_package_entries_return_clear_errors() {
        let only_mimetype = build_epub(&[]);
        let error = read_epub(&only_mimetype).expect_err("container.xml is required");
        assert!(format!("{error:#}").contains("container.xml"));

        let container_xml = container("OEBPS/content.opf");
        let missing_opf = build_epub(&[("META-INF/container.xml", container_xml.as_bytes())]);
        let error = read_epub(&missing_opf).expect_err("package document is required");
        assert!(format!("{error:#}").contains("content.opf"));

        let not_zip = read_epub(b"not an epub at all").expect_err("not a ZIP");
        assert!(format!("{not_zip:#}").contains("ZIP"));
    }
}
