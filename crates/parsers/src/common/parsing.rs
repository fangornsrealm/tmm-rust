//! Common parsing utilities

use quick_xml::Reader;
use quick_xml::events::Event;
use std::io::BufRead;
use thiserror::Error;

/// Error types for NFO parsing
#[derive(Error, Debug)]
pub enum NfoParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("Parse error at line {line}, column {col}: {msg}")]
    InvalidFormat { line: usize, col: usize, msg: String },

    #[error("Missing required field: {0}")]
    MissingField(&'static str),
}

/// Parse result type alias
pub type NfoParseResult<T> = std::result::Result<T, NfoParseError>;

/// Extract text content from XML element
pub fn extract_text<'a, R: BufRead>(reader: &mut Reader<R>, buf: &'a mut Vec<u8>) -> Option<String> {
    loop {
        match reader.read_event_into(buf) {
            Ok(Event::Text(e)) => {
                return Some(e.unescape().unwrap_or_default().to_string());
            }
            Ok(Event::End(_)) => return None,
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

/// Check if a file path has a supported extension
pub fn is_supported_extension(path: &std::path::Path, extensions: &[&str]) -> bool {
    path.extension()
        .map(|e| {
            extensions.iter()
                .any(|ext| e.to_string_lossy().to_lowercase() == *ext)
        })
        .unwrap_or(false)
}
