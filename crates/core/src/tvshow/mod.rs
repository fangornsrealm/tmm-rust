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

impl Default for TvShow {
    fn default() -> Self {
        Self::new()
    }
}
