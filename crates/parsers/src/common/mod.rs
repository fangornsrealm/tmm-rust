pub mod errors;
pub mod parsing;

pub use errors::{ParseError, ParseResult};
pub use parsing::{extract_text, is_supported_extension};
