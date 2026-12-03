//! TheTVDB API v4 response entities and normalized result types.
//!
//! TheTVDB v4 wraps every payload in `{ "status": "...", "data": ... }`.
//! Endpoints (mirrored from the Java `*Service` interfaces):
//!
//! - `GET /search?query=&type=series&year=` → `BaseResponseList<SearchResultRecord>`
//! - `GET /series/{id}/extended` → `BaseResponse<SeriesExtendedRecord>`
//! - `GET /series/{id}/episodes/{season-type}` → `BaseResponse<SeriesEpisodesRecord>`
//!
//! All calls require a Bearer token (from `POST /login`) or an API key header.

use serde::Deserialize;

/// A search result from TheTVDB `/search`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TvdvSearchResult {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_translated: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub primary_language: Option<String>,
    #[serde(default)]
    pub primary_type: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

impl TvdvSearchResult {
    /// The year, parsed from the (possibly range) year string.
    pub fn year(&self) -> Option<i32> {
        self.year
            .as_deref()
            .and_then(|y| y.get(..4))
            .and_then(|y| y.parse().ok())
    }
}

/// A person (character) from a series.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TvdvPerson {
    pub name: String,
    pub role: Option<String>,
}

/// A normalized TheTVDB series (search result + extended fields).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TvdvShowDetails {
    pub tvdb_id: Option<i64>,
    pub title: String,
    pub original_name: Option<String>,
    pub first_aired: Option<String>,
    pub last_aired: Option<String>,
    pub status: Option<String>,
    pub country: Option<String>,
    pub original_language: Option<String>,
    pub network: Option<String>,
    pub score: Option<f32>,
    pub average_runtime: Option<u32>,
    pub image: Option<String>,
    pub genres: Vec<String>,
    pub content_ratings: Vec<String>,
    pub characters: Vec<TvdvPerson>,
    pub remote_ids: TvdvRemoteIds,
}

/// A single episode from a series episode list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TvdvEpisode {
    pub episode_id: Option<i64>,
    pub season_number: u32,
    pub episode_number: u32,
    pub title: String,
    pub original_name: Option<String>,
    pub overview: Option<String>,
    pub aired: Option<String>,
    pub runtime: Option<u32>,
}

/// External ids (tmdb / imdb) from a TheTVDB `remoteIds` list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TvdvRemoteIds {
    pub tmdb: Option<i64>,
    pub imdb: Option<String>,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize)]
pub(crate) struct RawResponse<T> {
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub status: Option<String>,
    pub data: Option<T>,
}

#[derive(Deserialize)]
pub(crate) struct RawSearchResult {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, rename = "tvdbId")]
    pub tvdb_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "nameTranslated")]
    pub name_translated: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, rename = "primaryLanguage")]
    pub primary_language: Option<String>,
    #[serde(default, rename = "primaryType")]
    pub primary_type: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default, rename = "imageUrl")]
    pub image_url: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

impl From<RawSearchResult> for TvdvSearchResult {
    fn from(v: RawSearchResult) -> Self {
        Self {
            id: v.id,
            tvdb_id: v.tvdb_id,
            name: v.name.unwrap_or_default(),
            name_translated: v.name_translated,
            year: v.year,
            overview: v.overview,
            status: v.status,
            primary_language: v.primary_language,
            primary_type: v.primary_type,
            network: v.network,
            company: v.company,
            image_url: v.image_url,
            genres: v.genres,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct RawRemoteId {
    #[serde(default)]
    pub id: Option<String>,
    /// 1 = TMDB, 2 = IMDb, 3 = TvMaze, ...
    #[serde(default, rename = "sourceName")]
    pub source_name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawCharacter {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawCompany {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawContentRating {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawSeriesExtended {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "originalName")]
    pub original_name: Option<String>,
    #[serde(default, rename = "firstAired")]
    pub first_aired: Option<String>,
    #[serde(default, rename = "lastAired")]
    pub last_aired: Option<String>,
    #[serde(default)]
    pub status: Option<RawStatus>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default, rename = "originalLanguage")]
    pub original_language: Option<String>,
    #[serde(default, rename = "originalNetwork")]
    pub original_network: Option<RawCompany>,
    #[serde(default)]
    pub score: Option<f32>,
    #[serde(default, rename = "averageRuntime")]
    pub average_runtime: Option<u32>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub genres: Vec<RawGenre>,
    #[serde(default, rename = "contentRatings")]
    pub content_ratings: Vec<RawContentRating>,
    #[serde(default)]
    pub characters: Vec<RawCharacter>,
    #[serde(default, rename = "remoteIds")]
    pub remote_ids: Vec<RawRemoteId>,
}

#[derive(Deserialize)]
pub(crate) struct RawStatus {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawGenre {
    #[serde(default)]
    pub name: Option<String>,
}

impl From<RawSeriesExtended> for TvdvShowDetails {
    fn from(v: RawSeriesExtended) -> Self {
        let mut remote = TvdvRemoteIds::default();
        for r in &v.remote_ids {
            match r.source_name.as_deref() {
                Some("tmdb") => {
                    if let Some(id) = r.id.as_deref().and_then(|s| s.parse().ok()) {
                        remote.tmdb = Some(id);
                    }
                }
                Some("imdb") => {
                    if let Some(id) = r.id.clone() {
                        remote.imdb = Some(id);
                    }
                }
                _ => {}
            }
        }
        Self {
            tvdb_id: v.id,
            title: v.name.unwrap_or_default(),
            original_name: v.original_name,
            first_aired: v.first_aired,
            last_aired: v.last_aired,
            status: v.status.and_then(|s| s.name),
            country: v.country,
            original_language: v.original_language,
            network: v.original_network.and_then(|c| c.name),
            score: v.score,
            average_runtime: v.average_runtime,
            image: v.image,
            genres: v
                .genres
                .into_iter()
                .map(|g| g.name.unwrap_or_default())
                .filter(|s| !s.is_empty())
                .collect(),
            content_ratings: v
                .content_ratings
                .into_iter()
                .map(|c| c.name.unwrap_or_default())
                .filter(|s| !s.is_empty())
                .collect(),
            characters: v
                .characters
                .into_iter()
                .filter_map(|c| c.name.map(|name| TvdvPerson { name, role: c.role }))
                .collect(),
            remote_ids: remote,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct RawEpisode {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, rename = "originalName")]
    pub original_name: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub aired: Option<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default, rename = "seasonNumber")]
    pub season_number: Option<u32>,
    #[serde(default, rename = "episodeNumber")]
    pub episode_number: Option<u32>,
}

impl From<RawEpisode> for TvdvEpisode {
    fn from(v: RawEpisode) -> Self {
        Self {
            episode_id: v.id,
            season_number: v.season_number.unwrap_or(0),
            episode_number: v.episode_number.unwrap_or(0),
            title: v.name.unwrap_or_default(),
            original_name: v.original_name,
            overview: v.overview,
            aired: v.aired,
            runtime: v.runtime,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct RawSeriesEpisodes {
    #[serde(default)]
    pub episodes: Vec<RawEpisode>,
}

impl From<RawSeriesEpisodes> for Vec<TvdvEpisode> {
    fn from(v: RawSeriesEpisodes) -> Self {
        v.episodes.into_iter().map(Into::into).collect()
    }
}

#[cfg(test)]
pub(crate) mod testdata {
    pub const SEARCH_JSON: &str = r#"{
      "status": "ok",
      "data": [
        {"id": "81189", "tvdbId": "81189", "name": "Breaking Bad", "nameTranslated": "Breaking Bad", "year": "2008", "overview": "A chemistry teacher turns to a life of crime.", "status": "ended", "primaryLanguage": "English", "primaryType": "series", "network": "AMC", "company": "Sony Pictures", "imageUrl": "https://artworks.thetvdb.com/basethumb/32451.jpg", "genres": ["Crime", "Drama"]},
        {"id": "22222", "tvdbId": "22222", "name": "Breaking Bad: The Movie", "year": "2015", "overview": "", "status": "ended", "primaryLanguage": "English", "primaryType": "movie", "network": "", "company": "", "imageUrl": "https://artworks.thetvdb.com/basethumb/1.jpg", "genres": ["Drama"]}
      ]
    }"#;

    pub const SERIES_JSON: &str = r#"{
      "status": "ok",
      "data": {
        "id": 81189,
        "name": "Breaking Bad",
        "originalName": "Breaking Bad",
        "firstAired": "2008-01-20",
        "lastAired": "2013-09-29",
        "status": {"id": 2, "name": "ended", "keepUpdated": false},
        "country": "US",
        "originalLanguage": "en",
        "originalNetwork": {"id": 12, "name": "AMC"},
        "score": 9.0,
        "averageRuntime": 47,
        "image": "breaking-bad.jpg",
        "genres": [{"id": 1, "name": "Crime"}, {"id": 2, "name": "Drama"}],
        "contentRatings": [{"id": 10, "name": "TV-MA"}],
        "characters": [
          {"id": 1, "name": "Walter White", "role": "protagonist"},
          {"id": 2, "name": "Jesse Pinkman", "role": "deuteragonist"}
        ],
        "remoteIds": [
          {"id": "1399", "sourceName": "tmdb"},
          {"id": "tt0903747", "sourceName": "imdb"},
          {"id": "10814", "sourceName": "trakt"}
        ]
      }
    }"#;

    pub const EPISODES_JSON: &str = r#"{
      "status": "ok",
      "data": {
        "series": {"id": 81189, "name": "Breaking Bad"},
        "episodes": [
          {"id": 111, "name": "Pilot", "originalName": "Pilot", "overview": "Walt's cancer comes back.", "aired": "2008-01-20", "runtime": 59, "seasonNumber": 1, "episodeNumber": 1},
          {"id": 112, "name": "Cat's in the Bag...", "originalName": "Cat's in the Bag...", "overview": "", "aired": "2008-01-25", "runtime": 50, "seasonNumber": 1, "episodeNumber": 2}
        ]
      }
    }"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_search() {
        let raw: RawResponse<Vec<RawSearchResult>> = serde_json::from_str(testdata::SEARCH_JSON).unwrap();
        let data = raw.data.expect("search data present");
        let r: Vec<TvdvSearchResult> = data.into_iter().map(Into::into).collect();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "Breaking Bad");
        assert_eq!(r[0].year(), Some(2008));
        assert_eq!(r[0].network.as_deref(), Some("AMC"));
        assert_eq!(r[0].genres, vec!["Crime".to_string(), "Drama".to_string()]);
        assert_eq!(r[1].name, "Breaking Bad: The Movie");
    }

    #[test]
    fn parse_series() {
        let raw: RawResponse<RawSeriesExtended> = serde_json::from_str(testdata::SERIES_JSON).unwrap();
        let d: TvdvShowDetails = raw.data.expect("series data present").into();
        assert_eq!(d.tvdb_id, Some(81189));
        assert_eq!(d.title, "Breaking Bad");
        assert_eq!(d.first_aired.as_deref(), Some("2008-01-20"));
        assert_eq!(d.status.as_deref(), Some("ended"));
        assert_eq!(d.network.as_deref(), Some("AMC"));
        assert!((d.score.unwrap() - 9.0_f32).abs() < 0.001);
        assert_eq!(d.average_runtime, Some(47));
        assert_eq!(d.genres, vec!["Crime".to_string(), "Drama".to_string()]);
        assert_eq!(d.content_ratings, vec!["TV-MA".to_string()]);
        assert_eq!(d.characters.len(), 2);
        assert_eq!(d.remote_ids.tmdb, Some(1399));
        assert_eq!(d.remote_ids.imdb.as_deref(), Some("tt0903747"));
    }

    #[test]
    fn parse_episodes() {
        let raw: RawResponse<RawSeriesEpisodes> = serde_json::from_str(testdata::EPISODES_JSON).unwrap();
        let eps: Vec<TvdvEpisode> = raw.data.expect("episodes data present").into();
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].season_number, 1);
        assert_eq!(eps[0].episode_number, 1);
        assert_eq!(eps[0].title, "Pilot");
        assert_eq!(eps[1].title, "Cat's in the Bag...");
    }
}
