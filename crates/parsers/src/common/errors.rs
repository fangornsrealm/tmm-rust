//! Common error types for parsing

use thiserror::Error;

/// Parse error types
#[derive(Error, Debug)]
pub enum ParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("MediaInfo error: {0}")]
    MediaInfo(#[from] crate::mediainfo::MediaInfoError),

    #[error("Missing required field: {0}")]
    MissingField(&'static str),

    #[error("Invalid value: {0}")]
    InvalidValue(String),
}

/// Parse result type alias
pub type ParseResult<T> = Result<T, ParseError>;
