//! Movie entity module

pub mod actor_image_fetcher_task;
pub mod artwork;
pub mod list;
pub mod module_manager;
pub mod renamer;
pub mod settings;
pub mod tasks;

use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// External provider identifiers for a movie (IMDb, TMDB, TVDB).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaIds {
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<i64>,
    pub tvdb_id: Option<i64>,
    /// Additional provider ids from `<uniqueid type="...">` / `<ids>` entries
    /// (e.g. "tvdb" for episodes, "trakt", custom providers).
    #[serde(default)]
    pub extra: std::collections::BTreeMap<String, String>,
}

impl MediaIds {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Person type / crew role (mirrors `org.tinymediamanager.core.entities.Person.Type`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum PersonType {
    Actor,
    Director,
    Writer,
    Producer,
    Guest,
    #[default]
    Crew,
}

/// A person associated with a movie (actor, director, writer, ...).
///
/// All fields after `role` default to empty so existing JSON data stays
/// loadable and struct-literal construction in older code keeps compiling.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Person {
    pub name: String,
    /// Role / character name for actors, crew sub-role otherwise
    #[serde(default)]
    pub role: Option<String>,
    /// Crew type (actor/director/writer/producer/guest/crew)
    #[serde(default)]
    pub person_type: PersonType,
    /// Thumbnail URL of the person (NFO `<thumb>`)
    #[serde(default)]
    pub thumb_url: Option<String>,
    /// Profile URL of the person (NFO `<profile>`)
    #[serde(default)]
    pub profile_url: Option<String>,
    /// External person ids (TMDB int, IMDb string, TVDB int)
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<i64>,
}

impl Person {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }

    pub fn with_role(name: impl Into<String>, role: impl Into<String>) -> Self {
        Self { name: name.into(), role: Some(role.into()), ..Self::default() }
    }
}

/// A rating from a specific source (e.g. IMDb, TMDB).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rating {
    /// Source name, e.g. "IMDb", "TMDB", "user", "tomatometerallcritics"
    pub source: String,
    /// Value as given by the source
    pub value: f32,
    /// Number of votes (if known)
    #[serde(default)]
    pub votes: Option<u32>,
    /// Whether this is the user's own rating
    #[serde(default)]
    pub user: bool,
    /// Maximum value of the scale the source uses (default 10, e.g. 100 for tomatometer)
    #[serde(default = "default_max_value")]
    pub max_value: i32,
}

fn default_max_value() -> i32 {
    10
}

impl Rating {
    pub fn new(source: impl Into<String>, value: f32) -> Self {
        Self { source: source.into(), value, votes: None, user: false, max_value: 10 }
    }
}

impl Default for Rating {
    fn default() -> Self {
        Self { source: String::new(), value: 0.0, votes: None, user: false, max_value: 10 }
    }
}

/// A movie trailer (usually a YouTube URL from TMDB).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Trailer {
    pub url: String,
    /// Quality label, e.g. "1080p", "720p"
    #[serde(default)]
    pub quality: Option<String>,
    /// Display name (e.g. "fromNFO", TMDB trailer name)
    #[serde(default)]
    pub name: Option<String>,
    /// Provider the trailer came from (e.g. "from NFO", "TMDB")
    #[serde(default)]
    pub provider: Option<String>,
    /// Whether the trailer is referenced in the NFO file
    #[serde(default)]
    pub in_nfo: bool,
}

/// Artwork kind (mirrors `org.tinymediamanager.core.MediaFileType`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ArtworkKind {
    Poster,
    Banner,
    Clearart,
    Clearlogo,
    Disc,
    Thumb,
    Keyart,
    Squareart,
    Logo,
    Characterart,
    Fanart,
    Actor,
}

/// A piece of artwork (url or path) of a given kind.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Artwork {
    pub kind: ArtworkKind,
    pub url: String,
}

/// A movie in the library.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Movie {
    pub id: Uuid,
    pub title: String,
    pub sort_title: String,
    pub original_title: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub year: Option<i32>,
    pub runtime: Option<u32>,
    /// Plot outline (short)
    pub outline: Option<String>,
    pub plot: Option<String>,
    pub tagline: Option<String>,
    /// Rating status: e.g. "Certified Fresh"
    pub critic_rating: Option<String>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub tags: Vec<String>,
    pub actors: Vec<Person>,
    pub directors: Vec<Person>,
    pub writers: Vec<Person>,
    pub studio: Option<String>,
    /// Content rating (e.g. "PG-13")
    pub mpaa: Option<String>,
    /// Edition / version string, e.g. "Extended Edition"
    pub edition: Option<String>,
    /// Language of the movie
    pub language: Option<String>,
    /// Movie set / collection name, if assigned
    pub set: Option<String>,
    /// TMDB id of the movie set/collection
    #[serde(default)]
    pub set_tmdb_id: Option<i64>,
    pub ratings: Vec<Rating>,
    pub trailers: Vec<Trailer>,
    /// Top-250 rank (0 = not listed)
    #[serde(default)]
    pub top250: i32,
    /// English title (for non-English libraries)
    #[serde(default)]
    pub english_title: Option<String>,
    /// User note (NFO `<user_note>`)
    #[serde(default)]
    pub note: Option<String>,
    /// Whether metadata is locked in TMM
    #[serde(default)]
    pub locked: bool,
    /// The entry was added in the current session (Java `Movie.newlyAdded`);
    /// reset by "Reset new flag" and by a successful datasource refresh.
    #[serde(default)]
    pub newly_added: bool,
    /// Linked TV show (showlink)
    #[serde(default)]
    pub showlinks: Vec<String>,
    /// Media source (Blu-ray, DVD, ...)
    #[serde(default)]
    pub source: Option<String>,
    /// Original filename as stored in the NFO
    #[serde(default)]
    pub original_filename: Option<String>,
    /// Crew (director/writer/producer roles with metadata, NFO `<crew>`)
    #[serde(default)]
    pub crew: Vec<Person>,
    /// All artwork URLs of every kind (posters, fanart, banners, ...)
    #[serde(default)]
    pub artwork: Vec<Artwork>,
    /// IDs of media files (video, subtitles, artwork) belonging to this movie
    pub media_files: Vec<Uuid>,
    pub watched: bool,
    pub play_count: u32,
    pub last_played: Option<DateTime<Utc>>,
    pub date_added: DateTime<Utc>,
    pub last_modified: DateTime<Utc>,
    /// Path to the main video file
    pub file_path: Option<PathBuf>,
    /// Poster path
    pub poster_path: Option<PathBuf>,
    /// Fanart path
    pub fanart_path: Option<PathBuf>,
    /// NFO path
    pub nfo_path: Option<PathBuf>,
    /// External provider IDs
    pub ids: MediaIds,
}

impl Default for Movie {
    fn default() -> Self {
        Self::new()
    }
}

impl Movie {
    pub fn new() -> Self {
        Movie {
            id: Uuid::new_v4(),
            title: String::new(),
            sort_title: String::new(),
            original_title: None,
            release_date: None,
            year: None,
            runtime: None,
            outline: None,
            plot: None,
            tagline: None,
            critic_rating: None,
            genres: Vec::new(),
            countries: Vec::new(),
            tags: Vec::new(),
            actors: Vec::new(),
            directors: Vec::new(),
            writers: Vec::new(),
            studio: None,
            mpaa: None,
            edition: None,
            language: None,
            set: None,
            set_tmdb_id: None,
            ratings: Vec::new(),
            trailers: Vec::new(),
            top250: 0,
            english_title: None,
            note: None,
            locked: false,
            newly_added: false,
            showlinks: Vec::new(),
            source: None,
            original_filename: None,
            crew: Vec::new(),
            artwork: Vec::new(),
            media_files: Vec::new(),
            watched: false,
            play_count: 0,
            last_played: None,
            date_added: Utc::now(),
            last_modified: Utc::now(),
            file_path: None,
            poster_path: None,
            fanart_path: None,
            nfo_path: None,
            ids: MediaIds::default(),
        }
    }

    /// Get the movie's actors as a HashSet for image fetching
    pub fn get_actors_set(&self) -> std::collections::HashSet<Person> {
        self.actors.iter().cloned().collect()
    }

    /// The directory containing the movie (parent of the video file).
    pub fn get_folder(&self) -> Option<PathBuf> {
        self.file_path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf))
    }

    /// File name of the main video file.
    pub fn get_filename(&self) -> Option<String> {
        self.file_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())
    }

    /// Base name of the video file (without extension).
    pub fn get_basename(&self) -> Option<String> {
        self.file_path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned())
    }

    /// The best known rating (first non-user rating, else user rating, else first).
    pub fn get_best_rating(&self) -> Option<&Rating> {
        self.ratings.iter().find(|r| !r.user)
            .or_else(|| self.ratings.first())
    }

    /// True if the movie has been scraped (has at least a TMDB id and a plot).
    pub fn is_scraped(&self) -> bool {
        self.ids.tmdb_id.is_some() || (self.plot.is_some() && !self.genres.is_empty())
    }

    /// Mark as modified now.
    pub fn touch(&mut self) {
        self.last_modified = Utc::now();
    }

    /// Merge the metadata of `other` into `self`, filling in every empty /
    /// missing field and unioning the list fields — mirroring the original
    /// Java `Movie.merge(Movie other)`. Crucial properties that identify the
    /// local copy (`id`, `file_path`, paths, `media_files` *of other* are
    /// added, `date_added` etc.) are preserved on `self`.
    pub fn merge_from(&mut self, other: &Movie) {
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
        if self.runtime.is_none() || self.runtime == Some(0) {
            self.runtime = other.runtime;
        }
        fill(&mut self.outline, other.outline.as_ref());
        fill(&mut self.plot, other.plot.as_ref());
        fill(&mut self.tagline, other.tagline.as_ref());
        fill(&mut self.critic_rating, other.critic_rating.as_ref());
        fill(&mut self.studio, other.studio.as_ref());
        fill(&mut self.mpaa, other.mpaa.as_ref());
        fill(&mut self.edition, other.edition.as_ref());
        fill(&mut self.language, other.language.as_ref());
        fill(&mut self.set, other.set.as_ref());
        if self.set_tmdb_id.is_none() {
            self.set_tmdb_id = other.set_tmdb_id;
        }
        if self.top250 == 0 {
            self.top250 = other.top250;
        }
        fill(&mut self.english_title, other.english_title.as_ref());
        fill(&mut self.note, other.note.as_ref());
        fill(&mut self.source, other.source.as_ref());
        self.watched = self.watched || other.watched;
        self.play_count = self.play_count.max(other.play_count);
        if self.last_played.is_none() {
            self.last_played = other.last_played;
        }

        // Ids: keep self's, take other's for any missing provider key.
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

        // Union the list fields (de-duplicated by content).
        for g in &other.genres {
            if !self.genres.contains(g) {
                self.genres.push(g.clone());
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
        for p in &other.actors {
            if !self.actors.iter().any(|a| a.name == p.name) {
                self.actors.push(p.clone());
            }
        }
        for p in &other.directors {
            if !self.directors.iter().any(|a| a.name == p.name) {
                self.directors.push(p.clone());
            }
        }
        for p in &other.writers {
            if !self.writers.iter().any(|a| a.name == p.name) {
                self.writers.push(p.clone());
            }
        }
        for p in &other.crew {
            if !self.crew.iter().any(|a| a.name == p.name) {
                self.crew.push(p.clone());
            }
        }
        for s in &other.showlinks {
            if !self.showlinks.contains(s) {
                self.showlinks.push(s.clone());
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
        self.touch();
    }

    /// Create a movie entity from a folder (used during data source scanning).
    pub fn from_folder(folder: &Path) -> Self {
        let mut movie = Self::new();
        if let Some(file_name) = folder.file_name() {
            movie.title = file_name.to_string_lossy().into_owned();
        }
        movie
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_movie_default() {
        let movie = Movie::default();
        assert_eq!(movie.title, "");
        assert_eq!(movie.play_count, 0);
        assert!(!movie.watched);
    }

    #[test]
    fn test_person_helpers() {
        let p = Person::with_role("Tom Hanks", "Forrest");
        assert_eq!(p.name, "Tom Hanks");
        assert_eq!(p.role.as_deref(), Some("Forrest"));
    }

    #[test]
    fn test_best_rating() {
        let mut m = Movie::new();
        m.ratings.push(Rating { source: "User".into(), value: 1.0, votes: None, user: true, ..Default::default() });
        m.ratings.push(Rating { source: "IMDb".into(), value: 8.4, votes: Some(1000), user: false, ..Default::default() });
        assert_eq!(m.get_best_rating().unwrap().source, "IMDb");
    }

    #[test]
    fn test_merge_from_fills_empty_fields_and_unions_lists() {
        let mut m = Movie::new();
        m.title = "Inception".into();
        m.ids.imdb_id = Some("tt1375666".into());
        m.genres.push("Sci-Fi".into());

        let mut other = Movie::new();
        other.title = "Inception (2010)".into();
        other.year = Some(2010);
        other.ids.tmdb_id = Some(27205);
        other.ids.imdb_id = Some("tt999".into()); // must NOT overwrite self's
        other.genres.push("Action".into());
        other.genres.push("Sci-Fi".into()); // duplicate, not added twice

        m.merge_from(&other);
        assert_eq!(m.title, "Inception"); // kept
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(m.ids.tmdb_id, Some(27205));
        assert_eq!(m.year, Some(2010));
        assert_eq!(m.genres, vec!["Sci-Fi".to_string(), "Action".to_string()]);
    }
}
