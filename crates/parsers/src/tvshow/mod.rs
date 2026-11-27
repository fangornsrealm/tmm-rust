//! TV show parsing module

use thiserror::Error;
use quick_xml::Reader;
use quick_xml::events::Event;

/// TV show NFO parser error
#[derive(Error, Debug)]
pub enum TvShowParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("Parse error at line {line}, column {col}: {msg}")]
    InvalidFormat { line: usize, col: usize, msg: String },

    #[error("Missing required field: {0}")]
    MissingField(&'static str),
}

/// Result type alias
pub type TvShowParseResult<T> = std::result::Result<T, TvShowParseError>;

/// TV show entity
#[derive(Debug, Clone, Default)]
pub struct TvShow {
    pub title: String,
    pub year: Option<i32>,
    pub plot: Option<String>,
    pub id: Option<String>,
}

/// TV show NFO parser
pub struct TvShowNfoParser {
    content: String,
}

impl TvShowNfoParser {
    /// Create a new TvShowNfoParser
    pub fn new(content: String) -> Self {
        Self { content }
    }

    /// Parse the TV show NFO and return a TvShow object
    pub fn parse(&self) -> TvShowParseResult<TvShow> {
        let mut reader = Reader::from_str(&self.content);
        let mut buf = Vec::new();

        let mut tvshow = TvShow::default();
        let mut in_title = false;
        let mut in_year = false;
        let mut in_plot = false;
        let mut in_tvshow_id = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    match e.name().as_ref() {
                        b"title" => in_title = true,
                        b"year" => in_year = true,
                        b"plot" => in_plot = true,
                        b"showid" => in_tvshow_id = true,
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if in_title {
                        tvshow.title = e.unescape()?.to_string();
                        in_title = false;
                    } else if in_year {
                        tvshow.year = e.unescape()?.to_string().parse().ok();
                        in_year = false;
                    } else if in_plot {
                        tvshow.plot = Some(e.unescape()?.to_string());
                        in_plot = false;
                    } else if in_tvshow_id {
                        tvshow.id = Some(e.unescape()?.to_string());
                        in_tvshow_id = false;
                    }
                }
                Ok(Event::End(e)) => {
                    if e.name().as_ref() == b"tvshow" {
                        break;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(TvShowParseError::Xml(e)),
                _ => {}
            }
        }

        Ok(tvshow)
    }
}

/// TV show season NFO parser
pub struct TvShowSeasonNfoParser {
    content: String,
}

impl TvShowSeasonNfoParser {
    /// Create a new TvShowSeasonNfoParser
    pub fn new(content: String) -> Self {
        Self { content }
    }

    /// Parse the TV show season NFO and return a TvShowSeason object
    pub fn parse(&self) -> TvShowParseResult<TvShowSeason> {
        let mut reader = Reader::from_str(&self.content);
        let mut buf = Vec::new();

        let mut season = TvShowSeason::default();
        let mut in_season_number = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    match e.name().as_ref() {
                        b"season" => in_season_number = true,
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if in_season_number {
                        season.season_number = e.unescape()?.to_string().parse().ok();
                        in_season_number = false;
                    }
                }
                Ok(Event::End(e)) => {
                    if e.name().as_ref() == b"season" {
                        break;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(TvShowParseError::Xml(e)),
                _ => {}
            }
        }

        Ok(season)
    }
}

/// TV show season
#[derive(Debug, Clone, Default)]
pub struct TvShowSeason {
    pub season_number: Option<i32>,
}

/// TV show episode NFO parser
pub struct TvShowEpisodeNfoParser {
    content: String,
}

impl TvShowEpisodeNfoParser {
    /// Create a new TvShowEpisodeNfoParser
    pub fn new(content: String) -> Self {
        Self { content }
    }

    /// Parse the TV show episode NFO and return a TvShowEpisode object
    pub fn parse(&self) -> TvShowParseResult<TvShowEpisode> {
        let mut reader = Reader::from_str(&self.content);
        let mut buf = Vec::new();

        let mut episode = TvShowEpisode::default();
        let mut in_title = false;
        let mut in_season = false;
        let mut in_episode = false;
        let mut in_plot = false;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    match e.name().as_ref() {
                        b"title" => in_title = true,
                        b"season" => in_season = true,
                        b"episode" => in_episode = true,
                        b"plot" => in_plot = true,
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if in_title {
                        episode.title = e.unescape()?.to_string();
                        in_title = false;
                    } else if in_season {
                        episode.season_number = e.unescape()?.to_string().parse().ok();
                        in_season = false;
                    } else if in_episode {
                        episode.episode_number = e.unescape()?.to_string().parse().ok();
                        in_episode = false;
                    } else if in_plot {
                        episode.plot = Some(e.unescape()?.to_string());
                        in_plot = false;
                    }
                }
                Ok(Event::End(e)) => {
                    if e.name().as_ref() == b"episode" {
                        break;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(TvShowParseError::Xml(e)),
                _ => {}
            }
        }

        Ok(episode)
    }
}

/// TV show episode
#[derive(Debug, Clone, Default)]
pub struct TvShowEpisode {
    pub title: String,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub plot: Option<String>,
}
