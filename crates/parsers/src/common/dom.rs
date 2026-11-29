//! Minimal DOM built on quick-xml, mirroring the jsoup element model used by
//! the original Java NFO parsers (single/direct children, attribute access,
//! `ownText` / `wholeText`).

use quick_xml::events::Event;
use quick_xml::Reader;

/// One parsed element.
#[derive(Debug, Clone, Default)]
pub struct Element {
    pub name: String,
    /// Attribute order preserved.
    pub attrs: Vec<(String, String)>,
    /// Direct children (elements and text in document order).
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub enum Node {
    Element(Element),
    /// Decoded text (whitespace kept; callers trim where needed).
    Text(String),
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), attrs: Vec::new(), children: Vec::new() }
    }

    /// Value of an attribute, or `""` (jsoup `attr()` semantics).
    pub fn attr(&self, name: &str) -> String {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }

    /// Direct child elements with the given tag, in document order
    /// (jsoup `parent.select(parent + " > tag")` semantics).
    pub fn child_elements(&self, tag: &str) -> Vec<&Element> {
        self.children
            .iter()
            .filter_map(|n| match n {
                Node::Element(e) if e.name == tag => Some(e),
                _ => None,
            })
            .collect()
    }

    /// The single direct child element with the given tag, if exactly one
    /// (jsoup `getSingleElement` semantics: 0 or >1 → None).
    pub fn single_child(&self, tag: &str) -> Option<&Element> {
        let mut it = self.child_elements(tag).into_iter();
        let first = it.next()?;
        if it.next().is_some() {
            return None;
        }
        Some(first)
    }

    /// All direct child elements.
    pub fn children(&self) -> Vec<&Element> {
        self.children
            .iter()
            .filter_map(|n| match n {
                Node::Element(e) => Some(e),
                _ => None,
            })
            .collect()
    }

    /// `true` if there is at least one direct child element.
    pub fn has_children(&self) -> bool {
        self.children.iter().any(|n| matches!(n, Node::Element(_)))
    }

    /// Concatenated text of *direct* text nodes, trimmed (jsoup `ownText()`).
    pub fn own_text(&self) -> String {
        self.children
            .iter()
            .filter_map(|n| match n {
                Node::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect::<String>()
            .trim()
            .to_string()
    }

    /// All text in the subtree, trimmed (jsoup `wholeText()`).
    pub fn whole_text(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            match child {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => out.push_str(&e.whole_text()),
            }
        }
        out.trim().to_string()
    }

    /// Re-serialize to XML (used for the "unsupported elements" list).
    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        if self.attrs.is_empty() {
            out.push_str(&format!("<{}", self.name));
        } else {
            let attrs: Vec<String> = self
                .attrs
                .iter()
                .map(|(k, v)| format!("{k}=\"{v}\""))
                .collect();
            out.push_str(&format!("<{} {}", self.name, attrs.join(" ")));
        }
        if !self.has_children() {
            out.push_str(&format!(">{}</{}>", self.own_text(), self.name));
        } else {
            out.push('>');
            for child in &self.children {
                match child {
                    Node::Text(t) => out.push_str(t),
                    Node::Element(e) => out.push_str(&e.to_xml()),
                }
            }
            out.push_str(&format!("</{}>", self.name));
        }
        out
    }
}

impl Node {
    /// Convenience: text content of a node.
    pub fn text(&self) -> String {
        match self {
            Node::Text(t) => t.trim().to_string(),
            Node::Element(e) => e.own_text(),
        }
    }
}

/// A parsed document.
#[derive(Debug, Default)]
pub struct Document {
    pub root: Option<Element>,
}

/// Parse XML content into a DOM.
///
/// Tolerant: malformed input yields an empty document, mirroring the Java
/// code's per-tag error suppression.
pub fn parse(content: &str) -> Document {
    let mut reader = Reader::from_str(content);
    let mut buf = Vec::new();
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let mut attrs = Vec::new();
                if let Ok(list) = e.attributes().collect::<Result<Vec<_>, _>>() {
                    for a in list {
                        attrs.push((
                            String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned(),
                            String::from_utf8_lossy(&a.value).into_owned(),
                        ));
                    }
                }
                stack.push(Element { name, attrs, children: Vec::new() });
            }
            Ok(Event::Empty(e)) => {
                // Self-closing tag: `<x .../>`. Create the element and attach
                // it to the current parent immediately (no matching End comes).
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let mut attrs = Vec::new();
                if let Ok(list) = e.attributes().collect::<Result<Vec<_>, _>>() {
                    for a in list {
                        attrs.push((
                            String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned(),
                            String::from_utf8_lossy(&a.value).into_owned(),
                        ));
                    }
                }
                let elem = Element { name, attrs, children: Vec::new() };
                if stack.is_empty() {
                    if root.is_none() {
                        root = Some(elem);
                    }
                } else {
                    stack.last_mut().unwrap().children.push(Node::Element(elem));
                }
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    if !t.trim().is_empty() {
                        let text = t.into_owned();
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(Node::Text(text));
                        }
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Node::Text(String::from_utf8_lossy(&e).into_owned()));
                }
            }
            Ok(Event::End(_)) => {
                if let Some(elem) = stack.pop() {
                    if stack.is_empty() {
                        if root.is_none() {
                            root = Some(elem);
                        }
                    } else {
                        stack.last_mut().unwrap().children.push(Node::Element(elem));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    Document { root }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_nested() {
        let doc = parse("<movie><title>A</title><ratings><rating name=\"x\"><value>1</value></rating></ratings></movie>");
        let root = doc.root.unwrap();
        assert_eq!(root.name, "movie");
        assert_eq!(root.whole_text(), "A1");
        assert_eq!(root.single_child("title").unwrap().own_text(), "A");
        let ratings = root.single_child("ratings").unwrap();
        let rating = ratings.child_elements("rating");
        assert_eq!(rating.len(), 1);
        assert_eq!(rating[0].attr("name"), "x");
    }

    #[test]
    fn single_child_semantics() {
        let doc = parse("<a><x>1</x></a>");
        assert!(doc.root.as_ref().unwrap().single_child("x").is_some());
        let doc = parse("<a><x>1</x><x>2</x></a>");
        assert!(doc.root.as_ref().unwrap().single_child("x").is_none());
        let doc = parse("<a></a>");
        assert!(doc.root.as_ref().unwrap().single_child("x").is_none());
    }

    #[test]
    fn self_closing_elements() {
        let xml = r#"<episode_groups><episode id="aired" season="1" episode="1"/><episode id="display" season="2" episode="7"/></episode_groups>"#;
        let doc = parse(xml);
        let root = doc.root.unwrap();
        assert_eq!(root.name, "episode_groups");
        let eps = root.child_elements("episode");
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].attr("id"), "aired");
        assert_eq!(eps[1].attr("season"), "2");
        assert_eq!(eps[1].attr("episode"), "7");
    }

}
