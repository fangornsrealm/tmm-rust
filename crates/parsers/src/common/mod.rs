pub mod dom;
pub mod errors;
pub mod parsing;

pub use dom::{Document, Element, Node, parse as parse_dom};
pub use errors::{ParseError, ParseResult};
