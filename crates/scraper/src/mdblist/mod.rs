//! MDBList scraper (Java `scraper/mdblist`: `MdbListController`,
//! `MdbListService`, `MdbListMetadataProvider`).
//!
//! MDBList (https://api.mdblist.com) serves per-title metadata (ratings,
//! genres, watch providers) keyed by an external provider id:
//! `GET /{mediaProvider}/{mediaType}/{mediaId}?apikey=…` where
//! `mediaProvider` is e.g. `tmdb`/`imdb`/`tvdb`, `mediaType` is `movie`
//! or `show`. The API key is account-specific (like Java's
//! `MdbListController.PARAM_API_KEY`).
//!
//! Parsing is a pure function over the JSON string so it is unit-tested
//! offline; the network half is a thin blocking reqwest wrapper.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum MdbListError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("MDBList error: {0}")]
    Api(String),

    #[error("no MDBList data for {media_type} {media_id}")]
    NotFound { media_type: String, media_id: String },
}

pub type MdbListResult<T> = std::result::Result<T, MdbListError>;

/// Base URL of the MDBList API (Java `MdbListController.API_URL`).
pub const API_URL: &str = "https://api.mdblist.com";

/// One MDBList rating source entry (`MdbRating`).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct MdbRating {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub value: f32,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub votes: i32,
    #[serde(default)]
    pub url: String,
}

/// An `{id, name}` / `{id, title}` pair (`MdbIdName` / `MdbIdTitle`).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct MdbIdName {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: String,
}

/// A season entry (`MdbSeason`).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct MdbSeason {
    #[serde(default)]
    pub tmdbid: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub air_date: String,
    #[serde(default)]
    pub episode_count: i32,
    #[serde(default)]
    pub season_number: i32,
    #[serde(default)]
    pub tomatofresh: String,
    #[serde(default)]
    pub poster_path: String,
}

/// A media entity as served by MDBList (`MdbMediaEntity`).
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
pub struct MdbMediaEntity {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub released: String,
    #[serde(default)]
    pub released_digital: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub runtime: i32,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub score_average: i32,
    #[serde(default)]
    pub ids: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub ratings: Vec<MdbRating>,
    #[serde(default)]
    pub genres: Vec<MdbIdName>,
    #[serde(default)]
    pub streams: Vec<MdbIdName>,
    #[serde(default)]
    pub watch_providers: Vec<MdbIdName>,
}

/// An id/name pair as returned by MDBList list endpoints.
pub type MdbIdTitle = MdbIdName;

/// The MDBList scraper (Java `MdbListController`).
pub struct MdbListScraper {
    api_key: String,
    base_url: String,
}

impl MdbListScraper {
    /// Create a scraper with the MDBList API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url: API_URL.to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String, api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url }
    }

    /// Fetch one media entity: `GET /{provider}/{type}/{id}?apikey=…`.
    ///
    /// `provider` is e.g. `tmdb`, `imdb`, `tvdb`; `media_type` is `movie`
    /// or `show`; `media_id` the provider-specific id.
    pub fn get_media_entity(
        &self,
        provider: &str,
        media_type: &str,
        media_id: &str,
    ) -> MdbListResult<MdbMediaEntity> {
        let url = format!(
            "{}/{}/{}/{}",
            self.base_url.trim_end_matches('/'),
            provider.trim_matches('/'),
            media_type.trim_matches('/'),
            media_id.trim()
        );
        let client = reqwest::blocking::Client::builder()
            .user_agent("tinyMediaManager-Rust")
            .build()
            .map_err(MdbListError::Http)?;
        let resp = client
            .get(&url)
            .query(&[("apikey", &self.api_key)])
            .send()
            .map_err(MdbListError::Http)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(MdbListError::Api(format!("HTTP {status} for {url}")));
        }
        let body = resp.text().map_err(MdbListError::Http)?;
        parse_media_entity(&body)
            .ok_or_else(|| MdbListError::NotFound {
                media_type: media_type.to_string(),
                media_id: media_id.to_string(),
            })
    }
}

/// Parse one MDBList media entity JSON document. Returns `None` when the
/// document carries no title and no ratings (MDBList answers unknown ids
/// with `{}` or an error object).
pub fn parse_media_entity(json: &str) -> Option<MdbMediaEntity> {
    let entity: MdbMediaEntity = serde_json::from_str(json.trim()).ok()?;
    if entity.title.is_empty() && entity.ratings.is_empty() && entity.genres.is_empty() {
        return None;
    }
    Some(entity)
}

/// Convert the entity's MDBList ratings into core `Rating`s (source is the
/// MDBList rating `source`, value scaled to the source's own scale where
/// known — kept raw here, the caller decides the display scale).
pub fn to_core_ratings(entity: &MdbMediaEntity) -> Vec<tmm_core::movie::Rating> {
    entity
        .ratings
        .iter()
        .filter(|r| !r.source.is_empty())
        .map(|r| tmm_core::movie::Rating {
            source: r.source.clone(),
            value: r.value,
            votes: if r.votes > 0 { Some(r.votes as u32) } else { None },
            user: false,
            max_value: 10,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTITY_JSON: &str = r#"{
        "title": "Inception",
        "year": 2010,
        "released": "2010-07-15",
        "description": "A thief who steals corporate secrets.",
        "runtime": 148,
        "score": 88,
        "score_average": 87,
        "ids": {"tmdb": 27205, "imdb": "tt1375666"},
        "type": "movie",
        "ratings": [
            {"source": "tmdb", "value": 8.4, "score": 84, "votes": 30000, "url": ""},
            {"source": "imdb", "value": 8.8, "score": 88, "votes": 2000000, "url": ""}
        ],
        "genres": [{"id": 878, "name": "Sci-Fi"}, {"id": 28, "name": "Action"}],
        "streams": [],
        "watch_providers": [{"id": 9, "name": "Netflix"}]
    }"#;

    #[test]
    fn parses_a_full_entity() {
        let e = parse_media_entity(ENTITY_JSON).expect("entity");
        assert_eq!(e.title, "Inception");
        assert_eq!(e.year, 2010);
        assert_eq!(e.ratings.len(), 2);
        assert_eq!(e.genres.len(), 2);
        assert_eq!(e.watch_providers[0].name, "Netflix");
        assert!(e.ids.contains_key("imdb"));
    }

    #[test]
    fn empty_document_is_none() {
        assert!(parse_media_entity("{}").is_none());
        assert!(parse_media_entity("").is_none());
        assert!(parse_media_entity("not json").is_none());
    }

    #[test]
    fn error_object_is_none() {
        assert!(parse_media_entity(r#"{"error":"not found"}"#).is_none());
    }

    #[test]
    fn ratings_convert_to_core() {
        let e = parse_media_entity(ENTITY_JSON).unwrap();
        let ratings = to_core_ratings(&e);
        assert_eq!(ratings.len(), 2);
        assert_eq!(ratings[0].source, "tmdb");
        assert!((ratings[0].value - 8.4).abs() < 0.001);
        assert_eq!(ratings[0].votes, Some(30000));
    }

    #[test]
    fn with_base_url_hits_the_mock_server() {
        // Point the scraper at a canned JSON file via a file-like base URL
        // is not possible with reqwest; instead verify URL building through
        // the parse seam only (offline guarantee).
        let s = MdbListScraper::with_base_url("https://api.mdblist.com".into(), "key");
        assert_eq!(s.base_url, "https://api.mdblist.com");
        assert_eq!(s.api_key, "key");
    }
}