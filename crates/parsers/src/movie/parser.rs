//! Movie parsing module

use quick_xml::Reader;
use quick_xml::events::Event;
use thiserror::Error;

/// Movie NFO parser error
#[derive(Error, Debug)]
pub enum MovieParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),
}

/// Result type alias
pub type MovieParseResult<T> = std::result::Result<T, MovieParseError>;

/// Movie NFO parser
pub struct MovieNfoParser {
    content: String,
}

impl MovieNfoParser {
    /// Create a new MovieNfoParser
    pub fn new(content: String) -> Self {
        Self { content }
    }

    /// Parse the movie NFO and return a Movie object
    pub fn parse(&self) -> MovieParseResult<Movie> {
        let mut reader = Reader::from_str(&self.content);
        let mut buf = Vec::new();
        
        let mut movie = Movie::default();
        let mut in_title = false;
        let mut in_year = false;
        let mut in_plot = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    match e.name().as_ref() {
                        b"title" => in_title = true,
                        b"year" => in_year = true,
                        b"plot" => in_plot = true,
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if in_title {
                        movie.title = e.unescape()?.to_string();
                        in_title = false;
                    } else if in_year {
                        movie.year = e.unescape()?.to_string().parse().ok();
                        in_year = false;
                    } else if in_plot {
                        movie.plot = Some(e.unescape()?.to_string());
                        in_plot = false;
                    }
                }
                Ok(Event::End(e)) => {
                    if e.name().as_ref() == b"movie" {
                        break;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(MovieParseError::Xml(e)),
                _ => {}
            }
        }

        Ok(movie)
    }
}

/// Movie entity
#[derive(Debug, Clone, Default)]
pub struct Movie {
    pub title: String,
    pub year: Option<i32>,
    pub plot: Option<String>,
}
