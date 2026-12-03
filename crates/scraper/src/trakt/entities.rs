//! Trakt API response entities and the normalized result types.
//!
//! Mirrors the types the Java `TraktMovieMetadataProvider` /
//! `TraktTvShowMetadataProvider` consume from the trakt5 library
//! (`SearchResult`, `Movie`, `Show`, `Credits`, `Translation`).

use serde::Deserialize;

/// One entry of a Trakt search result list (`/search/movie` / `/search/show`).
///
/// Trakt wraps each entry in a type-specific object (`movie` or `show`);
/// the normalized fields below flatten that.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TraktSearchResult {
    #[serde(default)]
    pub trakt_id: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub tmdb_id: Option<u64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
}

/// A cast member (from `/movies/{id}/people` or `/shows/{id}/people`).
#[derive(Debug, Clone, PartialEq)]
pub struct TraktCastMember {
    pub name: String,
    pub role: String,
}

/// A crew member with the crew category (directing/writing/production/sound/camera).
#[derive(Debug, Clone, PartialEq)]
pub struct TraktCrewMember {
    pub name: String,
    pub job: String,
}

/// Normalized movie details (Trakt `/movies/{id}?extended=full`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktMovieDetails {
    pub trakt_id: Option<u64>,
    pub tmdb_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub tagline: String,
    pub overview: String,
    pub year: Option<i32>,
    pub runtime: Option<u32>,
    pub certification: Option<String>,
    /// Release date as an ISO date string ("2010-07-15"), empty if unknown.
    pub released: String,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub votes: Option<u64>,
    pub cast: Vec<TraktCastMember>,
    pub crew: Vec<TraktCrewMember>,
}

/// Normalized TV-show details (Trakt `/shows/{id}?extended=full`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktShowDetails {
    pub trakt_id: Option<u64>,
    pub tmdb_id: Option<u64>,
    pub tvdb_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub overview: String,
    pub year: Option<i32>,
    pub runtime: Option<u32>,
    pub certification: Option<String>,
    /// First-air date as an ISO date string, empty if unknown.
    pub first_aired: String,
    pub status: Option<String>,
    pub country: Option<String>,
    pub network: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub votes: Option<u64>,
    pub cast: Vec<TraktCastMember>,
    pub crew: Vec<TraktCrewMember>,
}

/// A season entry with its episodes (from Trakt `/seasons/{id}?extended=full,episodes`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktSeason {
    pub season_number: u32,
    pub episode_count: u32,
    pub episodes: Vec<TraktEpisode>,
}

/// A single episode (from a Trakt season response).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktEpisode {
    pub episode_number: u32,
    pub title: String,
    pub overview: String,
    /// Air date as an ISO date string, empty if unknown.
    pub aired: String,
    pub runtime: Option<u32>,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize, Default)]
pub(crate) struct RawPerson {
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize, Default)]
pub(crate) struct RawIds {
    #[serde(default)]
    pub trakt: Option<u64>,
    #[serde(default)]
    pub tmdb: Option<u64>,
    #[serde(default)]
    pub tvdb: Option<u64>,
    #[serde(default)]
    pub imdb: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawMovie {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub ids: Option<RawIds>,
}

#[derive(Deserialize)]
pub(crate) struct RawShow {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub ids: Option<RawIds>,
}

#[derive(Deserialize)]
pub(crate) struct RawSearchEntry {
    pub movie: Option<RawMovie>,
    pub show: Option<RawShow>,
}

#[derive(Deserialize)]
pub(crate) struct RawMovieFull {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub certification: Option<String>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub votes: Option<u64>,
    #[serde(default)]
    pub ids: Option<RawIds>,
}

#[derive(Deserialize)]
pub(crate) struct RawShowFull {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub certification: Option<String>,
    #[serde(default)]
    pub first_aired: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub votes: Option<u64>,
    #[serde(default)]
    pub ids: Option<RawIds>,
}

#[derive(Deserialize)]
pub(crate) struct RawCast {
    #[serde(default)]
    pub person: RawPerson,
    #[serde(default)]
    pub characters: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawCrew {
    #[serde(default)]
    pub person: RawPerson,
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub job: String,
}

#[derive(Deserialize, Default)]
pub(crate) struct RawCrewGroup {
    #[serde(default)]
    pub directing: Vec<RawCrew>,
    #[serde(default)]
    pub writing: Vec<RawCrew>,
    #[serde(default)]
    pub production: Vec<RawCrew>,
    #[serde(default)]
    pub sound: Vec<RawCrew>,
    #[serde(default)]
    pub camera: Vec<RawCrew>,
}

#[derive(Deserialize)]
pub(crate) struct RawCredits {
    #[serde(default)]
    pub cast: Vec<RawCast>,
    #[serde(default)]
    pub crew: Option<RawCrewGroup>,
}

#[derive(Deserialize)]
pub(crate) struct RawEpisode {
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub aired: Option<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
}

#[derive(Deserialize)]
pub(crate) struct RawSeason {
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub episodes: Vec<RawEpisode>,
}

impl From<RawSearchEntry> for TraktSearchResult {
    fn from(e: RawSearchEntry) -> Self {
        let (title, year, overview, ids) = match (e.movie, e.show) {
            (Some(m), _) => (m.title, m.year, m.overview, m.ids),
            (_, Some(s)) => (s.title, s.year, s.overview, s.ids),
            (None, None) => (String::new(), None, String::new(), None),
        };
        Self {
            trakt_id: ids.as_ref().and_then(|i| i.trakt),
            title,
            year,
            overview,
            tmdb_id: ids.as_ref().and_then(|i| i.tmdb),
            imdb_id: ids.and_then(|i| i.imdb),
        }
    }
}

impl From<RawMovieFull> for TraktMovieDetails {
    fn from(v: RawMovieFull) -> Self {
        let ids = v.ids.unwrap_or_default();
        Self {
            trakt_id: ids.trakt,
            tmdb_id: ids.tmdb.filter(|t| *t > 0),
            imdb_id: ids.imdb.filter(|i| !i.is_empty()),
            title: v.title,
            tagline: v.tagline,
            overview: v.overview,
            year: v.year,
            runtime: v.runtime,
            certification: v.certification,
            released: v.released.unwrap_or_default(),
            genres: v.genres,
            rating: v.rating,
            votes: v.votes,
            cast: Vec::new(),
            crew: Vec::new(),
        }
    }
}

impl From<RawShowFull> for TraktShowDetails {
    fn from(v: RawShowFull) -> Self {
        let ids = v.ids.unwrap_or_default();
        Self {
            trakt_id: ids.trakt,
            tmdb_id: ids.tmdb.filter(|t| *t > 0),
            tvdb_id: ids.tvdb.filter(|t| *t > 0),
            imdb_id: ids.imdb.filter(|i| !i.is_empty()),
            title: v.title,
            overview: v.overview,
            year: v.year,
            runtime: v.runtime,
            certification: v.certification,
            first_aired: v.first_aired.unwrap_or_default(),
            status: v.status,
            country: v.country,
            network: v.network,
            genres: v.genres,
            rating: v.rating,
            votes: v.votes,
            cast: Vec::new(),
            crew: Vec::new(),
        }
    }
}

impl From<RawCredits> for (Vec<TraktCastMember>, Vec<TraktCrewMember>) {
    fn from(c: RawCredits) -> Self {
        let cast = c
            .cast
            .into_iter()
            .map(|c| TraktCastMember {
                name: c.person.name,
                role: c.characters.join(", "),
            })
            .collect();
        let crew = c.crew.unwrap_or_default();
        let mut out: Vec<TraktCrewMember> = Vec::new();
        for (group, job) in [
            (crew.directing, "Director"),
            (crew.writing, "Writer"),
            (crew.production, "Producer"),
            (crew.sound, "Composer"),
            (crew.camera, "Cinematographer"),
        ] {
            out.extend(group.into_iter().map(|c| TraktCrewMember { name: c.person.name, job: job.to_string() }));
        }
        (cast, out)
    }
}

impl From<RawSeason> for TraktSeason {
    fn from(v: RawSeason) -> Self {
        let episodes: Vec<TraktEpisode> = v
            .episodes
            .into_iter()
            .map(|e| TraktEpisode {
                episode_number: e.number,
                title: e.title,
                overview: e.overview,
                aired: e.aired.unwrap_or_default(),
                runtime: e.runtime,
            })
            .collect();
        Self {
            season_number: v.number,
            episode_count: episodes.len() as u32,
            episodes,
        }
    }
}
