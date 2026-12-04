//! NFO parsing and serialization for movies and TV shows
//!
//! Port of the tinyMediaManager `MovieNfoParser` / `TvShowNfoParser` connectors:
//! event-based XML parsing of the Kodi-style NFO format (movies and TV
//! shows), plus serialization back to XML.

pub mod episode;
pub mod movie;
pub mod movieset;
pub mod tvshow;

use chrono::{DateTime, Utc};
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::writer::Writer;
use thiserror::Error;

/// Errors that can occur while parsing or writing NFO files.
#[derive(Error, Debug)]
pub enum NfoError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("XML error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("invalid NFO: {0}")]
    Invalid(String),
}

/// A minimal XML document builder used to serialize NFO files.
///
/// Output is kept on a single line (whitespace is insignificant for NFO
/// consumers such as Kodi) to avoid the writer's empty-tag line-breaking.
/// Text content and attribute values are entity-escaped by `quick-xml`.
pub struct NfoBuf {
    writer: Writer<Vec<u8>>,
}

impl NfoBuf {
    pub fn new() -> Self {
        Self { writer: Writer::new(Vec::new()) }
    }

    /// `<name>`
    pub fn start(&mut self, name: &str) {
        self.writer.write_event(Event::Start(BytesStart::new(name))).ok();
    }

    /// `<name attr1="v1" ...>`
    pub fn start_with_attrs(&mut self, name: &str, attrs: Vec<(&str, &str)>) {
        self.writer
            .write_event(Event::Start(BytesStart::new(name).with_attributes(attrs)))
            .ok();
    }

    /// `</name>`
    pub fn end(&mut self, name: &str) {
        self.writer.write_event(Event::End(BytesEnd::new(name))).ok();
    }

    /// `<name>escaped-text</name>`
    pub fn text(&mut self, name: &str, content: &str) {
        self.start(name);
        self.writer.write_event(Event::Text(BytesText::new(content))).ok();
        self.end(name);
    }

    /// Writes `<name/>` when `value` is `None`, otherwise `<name>value</name>`.
    pub fn opt(&mut self, name: &str, value: Option<&str>) {
        match value {
            Some(v) => self.text(name, v),
            None => {
                self.start(name);
                self.end(name);
            }
        }
    }

    pub fn into_string(self) -> String {
        String::from_utf8(self.writer.into_inner()).unwrap_or_default()
    }
}

/// Parse a date as it commonly appears in NFO files:
/// `YYYY`, `YYYY-MM-DD`, `YYYY-MM-DD HH:MM[:SS]` or ISO-8601.
pub fn parse_nfo_date(input: &str) -> Option<DateTime<Utc>> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }

    // Try a set of common shapes, longest first.
    const DATETIME_FMTS: [&str; 4] = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
    ];
    for fmt in DATETIME_FMTS {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt.and_utc());
        }
    }

    // Date only (Kodi "YYYY-MM-DD").
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        if let Some(dt) = d.and_hms_opt(0, 0, 0) {
            return Some(dt.and_utc());
        }
    }

    // Bare year ("YYYY") - chrono's strict parser won't fill in month/day for us.
    if let Ok(year) = s.parse::<i32>() {
        if let Some(d) = chrono::NaiveDate::from_ymd_opt(year, 1, 1) {
            if let Some(dt) = d.and_hms_opt(0, 0, 0) {
                return Some(dt.and_utc());
            }
        }
    }
    None
}

/// Format a date for NFO output (Kodi style).
pub fn format_nfo_date(dt: &DateTime<Utc>) -> String {
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Parse an int-ish token from NFO text (returns None on garbage).
pub fn parse_i32(s: &str) -> Option<i32> {
    s.trim().parse::<i32>().ok()
}

/// Parse an f32 from NFO text.
pub fn parse_f32(s: &str) -> Option<f32> {
    s.trim().parse::<f32>().ok()
}

/// XML-escape a value for embedding in an NFO document.
pub fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Validate that an NFO string is well-formed enough to be an NFO document.
pub fn looks_like_nfo(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    lower.contains("<movie") || lower.contains("<tvshow") || lower.contains("<episodedetails") || lower.contains("<season")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_nfo_date() {
        assert!(parse_nfo_date("2020").is_some());
        assert!(parse_nfo_date("2020-05-01").is_some());
        assert!(parse_nfo_date("2020-05-01 12:30").is_some());
        assert!(parse_nfo_date("2020-05-01T12:30:45").is_some());
        assert!(parse_nfo_date("").is_none());
        assert!(parse_nfo_date("garbage").is_none());
    }

    #[test]
    fn test_xml_escape() {
        assert_eq!(xml_escape("A & B <c>"), "A &amp; B &lt;c&gt;");
    }

    #[test]
    fn test_looks_like_nfo() {
        assert!(looks_like_nfo("<movie><title>X</title></movie>"));
        assert!(!looks_like_nfo("hello world"));
    }
}
