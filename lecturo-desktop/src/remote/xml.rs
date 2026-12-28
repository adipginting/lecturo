//! A small namespace-agnostic XML tree for OPDS and OpenSearch documents.
//!
//! OPDS feeds are small metadata documents; building a tree makes the feed and
//! search-description parsers read like the data rather than like events.

use std::borrow::Cow;

use quick_xml::events::{BytesRef, BytesStart, BytesText, Event};
use quick_xml::Reader;

#[derive(Debug, Clone, Default)]
pub(crate) struct XmlNode {
    /// Local element name (namespace prefix removed), preserving case.
    pub name: String,
    /// Attributes by local name, with entities decoded.
    pub attributes: Vec<(String, String)>,
    /// Direct text content of this element, with entities decoded.
    pub text: String,
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children
            .iter()
            .find(|child| child.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn children_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a XmlNode> + 'a {
        self.children
            .iter()
            .filter(move |child| child.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn text_trimmed(&self) -> &str {
        self.text.trim()
    }
}

pub(crate) fn parse(xml: &str) -> Result<XmlNode, String> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) => stack.push(node_from(&element)),
            Ok(Event::Empty(element)) => {
                attach(node_from(&element), &mut stack, &mut root)?;
            }
            Ok(Event::End(_)) => {
                let Some(node) = stack.pop() else {
                    return Err("unexpected closing tag".to_owned());
                };
                if node.name.is_empty() {
                    return Err("unexpected closing tag".to_owned());
                }
                attach(node, &mut stack, &mut root)?;
            }
            Ok(Event::Text(text)) => {
                if let Some(parent) = stack.last_mut() {
                    parent.text.push_str(&decode_text(&text));
                }
            }
            Ok(Event::CData(data)) => {
                if let Some(parent) = stack.last_mut() {
                    parent
                        .text
                        .push_str(&String::from_utf8_lossy(data.as_ref()));
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if let Some(parent) = stack.last_mut() {
                    parent.text.push_str(&decode_reference(&reference));
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(error.to_string()),
            _ => {}
        }
        buffer.clear();
    }
    if !stack.is_empty() {
        return Err("unexpected end of XML".to_owned());
    }
    root.ok_or_else(|| "the XML document is empty".to_owned())
}

fn attach(node: XmlNode, stack: &mut [XmlNode], root: &mut Option<XmlNode>) -> Result<(), String> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    } else {
        return Err("the XML document has more than one root element".to_owned());
    }
    Ok(())
}

fn node_from(element: &BytesStart<'_>) -> XmlNode {
    let name = String::from_utf8_lossy(local_name(element.name().as_ref())).into_owned();
    let mut attributes = Vec::new();
    for attribute in element.attributes().with_checks(false).flatten() {
        let key = String::from_utf8_lossy(local_name(attribute.key.as_ref())).into_owned();
        attributes.push((key, attribute_value(&attribute)));
    }
    XmlNode {
        name,
        attributes,
        text: String::new(),
        children: Vec::new(),
    }
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|byte| *byte == b':') {
        Some(index) => &raw[index + 1..],
        None => raw,
    }
}

fn decode_text(text: &BytesText<'_>) -> String {
    let decoded = text.decode().map(Cow::into_owned).unwrap_or_default();
    quick_xml::escape::unescape(&decoded)
        .map(Cow::into_owned)
        .unwrap_or(decoded)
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

fn attribute_value(attribute: &quick_xml::events::attributes::Attribute<'_>) -> String {
    let raw = String::from_utf8_lossy(attribute.value.as_ref());
    quick_xml::escape::unescape(&raw)
        .map(Cow::into_owned)
        .unwrap_or_else(|_| raw.into_owned())
}
