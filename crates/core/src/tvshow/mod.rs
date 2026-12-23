//! TvShow entity module

pub mod renamer;
pub mod theme_download;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// External provider identifiers for a TV show (IMDb, TMDB, TVDB).
///
/// Reuses the same shape as [`crate::movie::MediaIds`] so both entity types
/// share the same external-id concepts.
pub use crate::movie::MediaIds;

use crate::movie::{Artwork, Person as MoviePerson, Rating as CoreRating, Trailer};

/// A person associated with a TV show. Reuses the richer core movie `Person`
/// (crew type, thumb/profile URLs, external ids).
pub type Person = MoviePerson;
pub use crate::movie::PersonType;

/// A rating (alias of the core rating type).
pub type Rating = CoreRating;

/// Aired / production status (mirrors `MediaAiredStatus`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub enum AiredStatus {
    Continuing,
    Ended,
    Cancelled,
    Returning,
    Planned,
    #[default]
    Unknown,
}

/// A season of a TV show. New fields default so old JSON stays loadable.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Season {
    pub season_number: u32,
    pub episode_count: u32,
    pub artwork_path: Option<PathBuf>,
    /// Season title (NFO `<namedseason>`)
    #[serde(default)]
    pub title: Option<String>,
    /// Season plot (NFO `<seasonplot>`)
    #[serde(default)]
    pub plot: Option<String>,
    /// User note (season.nfo `<user_note>`)
    #[serde(default)]
    pub note: Option<String>,
    /// Sort title (season.nfo `<sorttitle>`)
    #[serde(default)]
    pub sort_title: Option<String>,
    /// Season artwork (poster/banner/thumb/fanart)
    #[serde(default)]
    pub artwork: Vec<Artwork>,
}

impl Season {
    pub fn new(season_number: u32) -> Self {
        Self {
            season_number,
            episode_count: 0,
            artwork_path: None,
            title: None,
            plot: None,
            note: None,
            sort_title: None,
            artwork: Vec::new(),
        }
    }
}

/// An episode of a TV show. New fields default so old JSON stays loadable.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Episode {
    pub episode_number: u32,
    pub season_number: u32,
    pub title: String,
    #[serde(default)]
    pub plot: Option<String>,
    #[serde(default)]
    pub release_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub rating: Option<Rating>,
    #[serde(default)]
    pub directors: Vec<Person>,
    #[serde(default)]
    pub writers: Vec<Person>,
    #[serde(default)]
    pub guest_stars: Vec<Person>,
    #[serde(default)]
    pub media_files: Vec<Uuid>,
    /// All ratings from NFO (NFO, user, provider)
    #[serde(default)]
    pub ratings: Vec<Rating>,
    /// Display number (DVD order) from NFO `<displayepisode>`
    #[serde(default)]
    pub display_episode: Option<u32>,
    /// Display season from NFO `<displayseason>`
    #[serde(default)]
    pub display_season: Option<u32>,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub english_title: Option<String>,
    #[serde(default)]
    pub show_title: Option<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
    /// Content rating, e.g. "PG"
    #[serde(default)]
    pub mpaa: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Studio / production company
    #[serde(default)]
    pub studio: Option<String>,
    /// Media source (Blu-ray, DVD, ...)
    #[serde(default)]
    pub source: Option<String>,
    /// Edition string
    #[serde(default)]
    pub edition: Option<String>,
    #[serde(default)]
    pub trailer: Option<String>,
    #[serde(default)]
    pub top250: i32,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub outline: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub watched: bool,
    #[serde(default)]
    pub play_count: u32,
    #[serde(default)]
    pub last_played: Option<DateTime<Utc>>,
    #[serde(default)]
    pub date_added: Option<DateTime<Utc>>,
    #[serde(default)]
    pub original_filename: Option<String>,
    /// User note
    #[serde(default)]
    pub note: Option<String>,
    /// Episode numbers per group (aired/display)
    #[serde(default)]
    pub episode_numbers: Vec<EpisodeNumber>,
    /// Actor thumb artwork
    #[serde(default)]
    pub artwork: Vec<Artwork>,
    /// Crew with metadata (NFO `<crew>`)
    #[serde(default)]
    pub crew: Vec<Person>,
    /// External provider IDs
    #[serde(default)]
    pub ids: MediaIds,
}

/// Episode number in a given airing group (mirrors `MediaEpisodeNumber`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EpisodeNumber {
    /// Group name, e.g. "aired", "display"
    pub group: String,
    pub season: i32,
    pub episode: i32,
}

impl Default for Episode {
    fn default() -> Self {
        Self {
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
            ratings: Vec::new(),
            display_episode: None,
            display_season: None,
            original_title: None,
            english_title: None,
            show_title: None,
            runtime: None,
            mpaa: None,
            tags: Vec::new(),
            studio: None,
            source: None,
            edition: None,
            trailer: None,
            top250: 0,
            year: 0,
            outline: None,
            tagline: None,
            watched: false,
            play_count: 0,
            last_played: None,
            date_added: None,
            original_filename: None,
            note: None,
            episode_numbers: Vec::new(),
            artwork: Vec::new(),
            crew: Vec::new(),
            ids: MediaIds::default(),
        }
    }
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
    /// All ratings from NFO (NFO, user, providers)
    #[serde(default)]
    pub ratings: Vec<Rating>,
    /// All artwork URLs (posters, banners, fanart, ...)
    #[serde(default)]
    pub artwork: Vec<Artwork>,
    /// Top-250 rank (0 = not listed)
    #[serde(default)]
    pub top250: i32,
    /// English title
    #[serde(default)]
    pub english_title: Option<String>,
    /// Display "show title" from NFO
    #[serde(default)]
    pub show_title: Option<String>,
    /// Aired status (continuing, ended, cancelled, ...)
    #[serde(default)]
    pub status: Option<AiredStatus>,
    /// Content rating (e.g. "PG-13")
    #[serde(default)]
    pub mpaa: Option<String>,
    /// Short plot / outline
    #[serde(default)]
    pub outline: Option<String>,
    /// Episode runtime in minutes
    #[serde(default)]
    pub runtime: Option<u32>,
    /// User note (NFO `<user_note>`)
    #[serde(default)]
    pub note: Option<String>,
    /// Metadata locked in TMM
    #[serde(default)]
    pub locked: bool,
    /// The entry was added in the current session (Java `newlyAdded`);
    /// reset by "Reset new flag" and by a successful datasource refresh.
    #[serde(default)]
    pub newly_added: bool,
    /// Countries of production
    #[serde(default)]
    pub countries: Vec<String>,
    /// User tags
    #[serde(default)]
    pub tags: Vec<String>,
    /// Media source (Blu-ray, DVD, ...)
    #[serde(default)]
    pub source: Option<String>,
    /// Crew (director/writer/producer, NFO `<crew>`)
    #[serde(default)]
    pub crew: Vec<Person>,
    /// Trailers (NFO `<trailer>`)
    #[serde(default)]
    pub trailers: Vec<Trailer>,
    /// Episode guide (Kodi)
    #[serde(default)]
    pub episode_guide: Option<String>,
    /// End date (Emby)
    #[serde(default)]
    pub end_date: Option<String>,
    /// Active episode group id (aired/display)
    #[serde(default)]
    pub episode_group: Option<String>,
    /// All episode groups with their numbers
    #[serde(default)]
    pub episode_groups: Vec<EpisodeNumber>,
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
            ratings: Vec::new(),
            artwork: Vec::new(),
            top250: 0,
            english_title: None,
            show_title: None,
            status: None,
            mpaa: None,
            outline: None,
            runtime: None,
            note: None,
            locked: false,
            newly_added: false,
            countries: Vec::new(),
            tags: Vec::new(),
            source: None,
            crew: Vec::new(),
            trailers: Vec::new(),
            episode_guide: None,
            end_date: None,
            episode_group: None,
            episode_groups: Vec::new(),
        }
    }

    /// Remove every "dummy" episode (Java `TvShow.removeAllDummyEpisodes`):
    /// an episode with no media file is a placeholder created by scraping;
    /// dropping it also trims the per-season episode counters.
    pub fn remove_dummy_episodes(&mut self) -> usize {
        let before = self.episodes.len();
        self.episodes.retain(|e| !e.media_files.is_empty());
        let removed = before - self.episodes.len();
        for season in &mut self.seasons {
            season.episode_count = self
                .episodes
                .iter()
                .filter(|e| e.season_number == season.season_number)
                .count() as u32;
        }
        removed
    }

    /// Parse this TV show from a Kodi/tvdb NFO XML document.
    pub fn from_nfo(xml: &str) -> Result<Self, NfoError> {
        crate::nfo::tvshow::parse_nfo(xml)
    }

    /// Serialize this TV show to a Kodi/tvdb NFO XML document.
    pub fn to_nfo(&self) -> String {
        crate::nfo::tvshow::to_nfo(self)
    }

    /// Merge the metadata of `other` into `self`, filling in every empty /
    /// missing field and unioning the list fields (mirrors the Java
    /// `TvShow` duplicate handling in `TvShowList.searchDuplicateEpisodes`).
    /// Local identity (`id`, `file_path`, episode/file lists already on
    /// `self`) is preserved.
    pub fn merge_from(&mut self, other: &TvShow) {
        if other.id == self.id {
            return;
        }
        let fill = |s: &mut Option<String>, o: Option<&String>| {
            if s.as_deref().map(str::is_empty).unwrap_or(true) {
                *s = o.filter(|v| !v.is_empty()).cloned();
            }
        };
        if self.title.is_empty() {
            self.title = other.title.clone();
        }
        if self.sort_title.is_empty() {
            self.sort_title = other.sort_title.clone();
        }
        fill(&mut self.original_title, other.original_title.as_ref());
        if self.year.is_none() {
            self.year = other.year;
        }
        if self.release_date.is_none() {
            self.release_date = other.release_date;
        }
        if self.rating.is_none() {
            self.rating = other.rating.clone();
        }
        fill(&mut self.studio, other.studio.as_ref());
        fill(&mut self.plot, other.plot.as_ref());
        fill(&mut self.tagline, other.tagline.as_ref());
        fill(&mut self.english_title, other.english_title.as_ref());
        fill(&mut self.show_title, other.show_title.as_ref());
        if self.status.is_none() {
            self.status = other.status.clone();
        }
        fill(&mut self.mpaa, other.mpaa.as_ref());
        fill(&mut self.outline, other.outline.as_ref());
        fill(&mut self.note, other.note.as_ref());
        fill(&mut self.source, other.source.as_ref());
        self.watched = self.watched || other.watched;
        self.play_count = self.play_count.max(other.play_count);
        if self.last_played.is_none() {
            self.last_played = other.last_played;
        }
        if self.top250 == 0 {
            self.top250 = other.top250;
        }

        if self.ids.imdb_id.is_none() {
            self.ids.imdb_id = other.ids.imdb_id.clone();
        }
        if self.ids.tmdb_id.is_none() {
            self.ids.tmdb_id = other.ids.tmdb_id;
        }
        if self.ids.tvdb_id.is_none() {
            self.ids.tvdb_id = other.ids.tvdb_id;
        }
        for (k, v) in &other.ids.extra {
            self.ids.extra.entry(k.clone()).or_insert_with(|| v.clone());
        }

        for g in &other.genres {
            if !self.genres.contains(g) {
                self.genres.push(g.clone());
            }
        }
        for p in &other.actors {
            if !self.actors.iter().any(|a| a.name == p.name) {
                self.actors.push(p.clone());
            }
        }
        for p in &other.creators {
            if !self.creators.iter().any(|a| a.name == p.name) {
                self.creators.push(p.clone());
            }
        }
        for p in &other.crew {
            if !self.crew.iter().any(|a| a.name == p.name) {
                self.crew.push(p.clone());
            }
        }
        for c in &other.countries {
            if !self.countries.contains(c) {
                self.countries.push(c.clone());
            }
        }
        for t in &other.tags {
            if !self.tags.contains(t) {
                self.tags.push(t.clone());
            }
        }
        for r in &other.ratings {
            if !self.ratings.iter().any(|x| x.source == r.source) {
                self.ratings.push(r.clone());
            }
        }
        for tr in &other.trailers {
            if !tr.url.is_empty() && !self.trailers.iter().any(|t| t.url == tr.url) {
                self.trailers.push(tr.clone());
            }
        }
        for a in &other.artwork {
            if !a.url.is_empty() && !self.artwork.iter().any(|x| x.url == a.url) {
                self.artwork.push(a.clone());
            }
        }
        for f in &other.media_files {
            if !self.media_files.contains(f) {
                self.media_files.push(*f);
            }
        }
        // Union the seasons: keep self's (with its files), add any missing
        // season numbers from `other` (empty season stubs).
        for s in &other.seasons {
            if !self.seasons.iter().any(|x| x.season_number == s.season_number) {
                self.seasons.push(s.clone());
            }
        }
        self.last_modified = Utc::now();
    }
}

use crate::nfo::parse_nfo_date;
/// NFO parse/serialize errors (shared with the movie NFO module).
pub use crate::nfo::NfoError;

/// Parse a Kodi `<episodedetails>` NFO document into an [`Episode`].
pub fn parse_episode_nfo(content: &str) -> Result<Episode, NfoError> {
    let mut reader = quick_xml::Reader::from_str(content);
    reader.trim_text(true);
    let mut buf = Vec::new();

    let mut ep = Episode {
        episode_number: 0,
        season_number: 0,
        title: String::new(),
        ..Default::default()
    };

    #[derive(PartialEq, Eq)]
    enum T {
        None,
        Title,
        Plot,
        Season,
        Episode,
        Aired,
        RatingValue,
    }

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
                            ep.rating = Some(Rating::new("NFO", v));
                        }
                    }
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
                if n == b"episodedetails" {
                    break;
                }
                if n == b"rating" {
                    t = T::None;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_dummy_episodes_drops_only_ep_without_media() {
        let mut s = TvShow::new();
        let mut keep = Episode::default();
        keep.season_number = 1;
        keep.episode_number = 1;
        keep.media_files.push(uuid::Uuid::new_v4());
        let dummy = Episode::default();
        s.episodes = vec![dummy.clone(), keep.clone()];
        let mut season = Season::new(1);
        season.episode_count = 2;
        s.seasons = vec![season];

        let removed = s.remove_dummy_episodes();
        assert_eq!(removed, 1);
        assert_eq!(s.episodes.len(), 1);
        assert_eq!(s.episodes[0].episode_number, keep.episode_number);
        assert_eq!(s.seasons[0].episode_count, 1);
    }
}
