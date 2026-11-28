//! TvShow entity module

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use std::path::PathBuf;

/// External provider identifiers for a TV show (IMDb, TMDB, TVDB).
///
/// Reuses the same shape as [`crate::movie::MediaIds`] so both entity types
/// share the same external-id concepts.
pub use crate::movie::MediaIds;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    pub role: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rating {
    pub value: f32,
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Season {
    pub season_number: u32,
    pub episode_count: u32,
    pub artwork_path: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Episode {
    pub episode_number: u32,
    pub season_number: u32,
    pub title: String,
    pub plot: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub rating: Option<Rating>,
    pub directors: Vec<Person>,
    pub writers: Vec<Person>,
    pub guest_stars: Vec<Person>,
    pub media_files: Vec<Uuid>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TvShow {
    pub id: Uuid,
    pub title: String,
    pub sort_title: String,
    pub original_title: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub year: Option<i32>,
    pub rating: Option<Rating>,
    pub genres: Vec<String>,
    pub actors: Vec<Person>,
    pub creators: Vec<Person>,
    pub studio: Option<String>,
    pub plot: Option<String>,
    pub tagline: Option<String>,
    pub media_files: Vec<Uuid>,
    pub watched: bool,
    pub play_count: u32,
    pub last_played: Option<DateTime<Utc>>,
    pub date_added: DateTime<Utc>,
    pub last_modified: DateTime<Utc>,
    pub file_path: Option<PathBuf>,
    pub artwork_path: Option<PathBuf>,
    pub nfo_path: Option<PathBuf>,
    pub seasons: Vec<Season>,
    pub episodes: Vec<Episode>,
    /// External provider IDs (TMDB/IMDb/TVDB). `#[serde(default)]` keeps
    /// previously-saved JSON files (without this field) loadable.
    #[serde(default)]
    pub ids: MediaIds,
}

impl TvShow {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            title: String::new(),
            sort_title: String::new(),
            original_title: None,
            release_date: None,
            year: None,
            rating: None,
            genres: Vec::new(),
            actors: Vec::new(),
            creators: Vec::new(),
            studio: None,
            plot: None,
            tagline: None,
            media_files: Vec::new(),
            watched: false,
            play_count: 0,
            last_played: None,
            date_added: Utc::now(),
            last_modified: Utc::now(),
            file_path: None,
            artwork_path: None,
            nfo_path: None,
            seasons: Vec::new(),
            episodes: Vec::new(),
            ids: MediaIds::default(),
        }
    }

    /// Parse this TV show from a Kodi/tvdb NFO XML document.
    pub fn from_nfo(xml: &str) -> Result<Self, NfoError> {
        crate::nfo::tvshow::parse_nfo(xml)
    }

    /// Serialize this TV show to a Kodi/tvdb NFO XML document.
    pub fn to_nfo(&self) -> String {
        crate::nfo::tvshow::to_nfo(self)
    }
}

/// NFO parse/serialize errors (shared with the movie NFO module).
pub use crate::nfo::NfoError;
use crate::nfo::parse_nfo_date;

/// Parse a Kodi `<episodedetails>` NFO document into an [`Episode`].
pub fn parse_episode_nfo(content: &str) -> Result<Episode, NfoError> {
    let mut reader = quick_xml::Reader::from_str(content);
    reader.trim_text(true);
    let mut buf = Vec::new();

    let mut ep = Episode {
        episode_number: 0,
        season_number: 0,
        title: String::new(),
        plot: None,
        release_date: None,
        rating: None,
        directors: Vec::new(),
        writers: Vec::new(),
        guest_stars: Vec::new(),
        media_files: Vec::new(),
    };

    #[derive(PartialEq, Eq)]
    enum T { None, Title, Plot, Season, Episode, Aired, RatingValue }

    let mut t = T::None;

    macro_rules! text_body {
        ($text:expr) => {
            let text = $text;
            if !text.is_empty() {
                match t {
                    T::Title => ep.title = text,
                    T::Plot => ep.plot = Some(text),
                    T::Season => ep.season_number = text.parse().unwrap_or(0),
                    T::Episode => ep.episode_number = text.parse().unwrap_or(0),
                    T::Aired => ep.release_date = parse_nfo_date(&text),
                    T::RatingValue => {
                        if let Ok(v) = text.parse::<f32>() {
                            ep.rating = Some(Rating { value: v, source: "NFO".to_string() });
                        }
                    },
                    T::None => {}
                }
            }
        };
    }

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => match e.local_name().into_inner() {
                b"title" => t = T::Title,
                b"plot" => t = T::Plot,
                b"season" => t = T::Season,
                b"episode" => t = T::Episode,
                b"aired" => t = T::Aired,
                b"rating" => t = T::RatingValue,
                _ => {}
            },
            Ok(quick_xml::events::Event::Text(e)) => {
                text_body!(e.unescape()?.to_string());
            }
            Ok(quick_xml::events::Event::CData(e)) => {
                text_body!(String::from_utf8_lossy(&e).into_owned());
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let n = e.local_name().into_inner();
                if n == b"episodedetails" { break; }
                if n == b"rating" { t = T::None; }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(err) => return Err(NfoError::Xml(err)),
            _ => {}
        }
        buf.clear();
    }

    Ok(ep)
}

impl Default for TvShow {
    fn default() -> Self {
        Self::new()
    }
}
