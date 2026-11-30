//! Subdl subtitle scraper (movies + TV).
//!
//! Mirrors the Java `subdl` provider: `GET https://dl.subdl.com/subtitles` with
//! query params `api_key`, `film_name` (or `imdb_id`/`tmdb_id`), `type`
//! (`movie`|`tv`), `languages`. The user's personal Subdl API key is sent as
//! the `api_key` query parameter (Java passes `getUserApiKey()` there).
//!
//! The JSON → model parse is pure so it is unit-testable offline.

use crate::shared::SubtitleHit;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum SubdlError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no subtitle found for '{0}'")]
    NotFound(String),

    #[error("Subdl error: {0}")]
    Api(String),
}

pub type SubdlResult<T> = std::result::Result<T, SubdlError>;

mod entities;
pub use entities::*;

const BASE_URL: &str = "https://dl.subdl.com";

/// Subdl subtitle scraper.
pub struct SubdlScraper {
    /// The user's personal Subdl API key (sent as `api_key`).
    api_key: String,
    base_url: String,
}

impl Default for SubdlScraper {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl SubdlScraper {
    /// Create a new SubdlScraper with the user's API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url: BASE_URL.to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { api_key: String::new(), base_url }
    }

    fn get_json(&self, url: &str) -> SubdlResult<serde_json::Value> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(SubdlError::Http)?;
        let body = client.get(url).send().map_err(SubdlError::Http)?.text().map_err(SubdlError::Http)?;
        serde_json::from_str(&body).map_err(SubdlError::Serialization)
    }

    /// Search subtitles for a movie/TV title.
    pub fn search(
        &self,
        query: &str,
        type_: &str,
        languages: &str,
    ) -> SubdlResult<Vec<SubtitleHit>> {
        let q = urlencoding::encode(query.trim());
        let url = format!(
            "{}/subtitles?api_key={}&film_name={}&type={}&languages={}",
            self.base_url.trim_end_matches('/'),
            urlencoding::encode(self.api_key.as_str()),
            q,
            urlencoding::encode(type_),
            urlencoding::encode(languages),
        );
        let value = self.get_json(&url)?;
        let model: SubdlModel = serde_json::from_value(value).map_err(SubdlError::Serialization)?;
        Ok(to_subtitle_hits(&model))
    }

    /// Search subtitles by IMDb id.
    pub fn search_by_imdb(
        &self,
        imdb_id: &str,
        type_: &str,
        languages: &str,
        season: Option<i32>,
        episode: Option<i32>,
    ) -> SubdlResult<Vec<SubtitleHit>> {
        let mut url = format!(
            "{}/subtitles?api_key={}&imdb_id={}&type={}&languages={}",
            self.base_url.trim_end_matches('/'),
            urlencoding::encode(self.api_key.as_str()),
            urlencoding::encode(imdb_id),
            urlencoding::encode(type_),
            urlencoding::encode(languages),
        );
        if let (Some(s), Some(e)) = (season, episode) {
            url.push_str(&format!("&season_number={s}&episode_number={e}"));
        }
        let value = self.get_json(&url)?;
        let model: SubdlModel = serde_json::from_value(value).map_err(SubdlError::Serialization)?;
        Ok(to_subtitle_hits(&model))
    }
}

/// Convert a `SubdlModel` into normalized subtitle hits.
pub fn to_subtitle_hits(model: &SubdlModel) -> Vec<SubtitleHit> {
    model
        .subtitles
        .iter()
        .map(|s| SubtitleHit {
            provider: "subdl".to_string(),
            id: s.subdl_id.to_string(),
            title: s.name.clone(),
            release_name: s.release_name.clone(),
            language: s.lang.clone(),
            rating: 0.0,
            votes: 0,
            hearing_impaired: s.hi,
            ai_translated: false,
            machine_translated: false,
            url: s.url.clone(),
            season: s.season as i32,
            episode: s.episode as i32,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"{
      "status": true,
      "results": [
        {"subdl_id": 1234, "type": "movie", "name": "Inception", "imdb_id": "tt1375666", "tmdb_id": 49624, "year": 2010, "release_date": "2010-07-15", "first_air_date": "", "slug": "inception"}
      ],
      "subtitles": [
        {"subdl_id": 1234, "release_name": "Inception.2010.1080p.BluRay.x264", "name": "Inception", "lang": "en", "author": "someone", "url": "https://dl.subdl.com/dl/1234.zip", "subtitle_page": "https://subdl.com/1234", "season": 0, "episode": 0, "language": "en", "hi": false, "episode_from": 0, "episode_end": 0, "full_season": false}
      ]
    }"#;

    #[test]
    fn parse_subdl_response() {
        let value: serde_json::Value = serde_json::from_str(SEARCH_JSON).unwrap();
        let model: SubdlModel = serde_json::from_value(value).unwrap();
        assert!(model.status);
        assert_eq!(model.results.len(), 1);
        assert_eq!(model.results[0].imdb_id, "tt1375666");
        assert_eq!(model.subtitles.len(), 1);
        assert_eq!(model.subtitles[0].lang, "en");
    }

    #[test]
    fn to_hits_maps_fields() {
        let value: serde_json::Value = serde_json::from_str(SEARCH_JSON).unwrap();
        let model: SubdlModel = serde_json::from_value(value).unwrap();
        let hits = to_subtitle_hits(&model);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].provider, "subdl");
        assert_eq!(hits[0].release_name, "Inception.2010.1080p.BluRay.x264");
        assert_eq!(hits[0].language, "en");
        assert!(hits[0].url.contains("subdl.com"));
    }
}
