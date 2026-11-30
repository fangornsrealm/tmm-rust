//! OpenSubtitles.com subtitle scraper (v2 REST API, movies + TV).
//!
//! Mirrors the Java `opensubtitles_com` provider:
//! - base `https://api.opensubtitles.com`, auth via `Api-Key` header (and
//!   optional `Authorization: Bearer <token>`);
//! - `GET /api/v1/subtitles?imdbID=…` or `?query=…` (plus `languages`,
//!   `fromTrusted`, …) returns `{ data: [ { id, attributes: {…} } ] }`.
//!
//! The JSON → model parse is pure so it is unit-testable offline.

use crate::shared::SubtitleHit;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum OpenSubtitlesComError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no subtitle found for '{0}'")]
    NotFound(String),

    #[error("OpenSubtitles.com error: {0}")]
    Api(String),
}

pub type OpenSubtitlesComResult<T> = std::result::Result<T, OpenSubtitlesComError>;

mod entities;
pub use entities::*;

const DEFAULT_BASE: &str = "https://api.opensubtitles.com";

/// OpenSubtitles.com subtitle scraper.
pub struct OpenSubtitlesComScraper {
    api_key: String,
    base_url: String,
    token: String,
}

impl Default for OpenSubtitlesComScraper {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl OpenSubtitlesComScraper {
    /// Create a new scraper with the API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url: DEFAULT_BASE.to_string(), token: String::new() }
    }

    /// Set an optional bearer token (for authenticated requests).
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = token.into();
        self
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { api_key: String::new(), base_url, token: String::new() }
    }

    fn request(
        &self,
        url: &str,
    ) -> OpenSubtitlesComResult<reqwest::blocking::Response> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("tinyMediaManager v5")
            .build()
            .map_err(OpenSubtitlesComError::Http)?;
        let mut req = client.get(url).header("Api-Key", &self.api_key);
        if !self.token.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", self.token));
        }
        req.send().map_err(OpenSubtitlesComError::Http)
    }

    /// Search subtitles for a title / IMDb id. `query` is the title (or `imdbID`
    /// value if you pass one) and `languages` an ISO 639-1 list.
    pub fn search(
        &self,
        query: &str,
        imdb_id: Option<&str>,
        languages: Option<&str>,
    ) -> OpenSubtitlesComResult<Vec<SubtitleHit>> {
        let mut params: Vec<String> = Vec::new();
        if let Some(imdb) = imdb_id.filter(|s| !s.is_empty()) {
            params.push(format!("imdbID={}", urlencoding::encode(imdb)));
        } else {
            params.push(format!("query={}", urlencoding::encode(query)));
        }
        if let Some(lang) = languages.filter(|s| !s.is_empty()) {
            params.push(format!("languages={}", urlencoding::encode(lang)));
        }
        let query_str = params.join("&");
        let url = format!("{}/api/v1/subtitles?{}", self.base_url.trim_end_matches('/'), query_str);
        let response = self.request(&url)?;
        let status = response.status();
        let body = response.text().map_err(OpenSubtitlesComError::Http)?;
        if !status.is_success() {
            return Err(OpenSubtitlesComError::Api(format!("HTTP {status}: {}", body.trim())));
        }
        let resp: OsSearchResponse = serde_json::from_str(&body).map_err(OpenSubtitlesComError::Serialization)?;
        Ok(to_subtitle_hits(&resp))
    }
}

/// Convert an `OsSearchResponse` into normalized subtitle hits.
pub fn to_subtitle_hits(resp: &OsSearchResponse) -> Vec<SubtitleHit> {
    resp.data
        .iter()
        .map(|r| {
            let a = &r.attributes;
            SubtitleHit {
                provider: "opensubtitles2".to_string(),
                id: a.subtitle_id.clone(),
                title: r.id.clone(),
                release_name: a.release.clone(),
                language: a.language.clone(),
                rating: a.rating,
                votes: a.votes.max(0) as u32,
                hearing_impaired: a.hearing_impaired,
                ai_translated: a.ai_translated,
                machine_translated: a.machine_translated,
                url: String::new(),
                season: 0,
                episode: 0,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"{
      "totalPages": 1,
      "totalCount": 1,
      "page": 1,
      "data": [
        {
          "id": "tt1375666",
          "type": "movie",
          "attributes": {
            "subtitle_id": "abc123",
            "language": "en",
            "download_count": 1000,
            "hearing_impaired": false,
            "hd": true,
            "fps": 23.97,
            "votes": 50,
            "from_trusted": true,
            "ai_translated": false,
            "machine_translated": false,
            "upload_date": "2020-01-01",
            "release": "Inception.2010.1080p.BluRay.x264",
            "comments": "",
            "rating": 4.5
          }
        }
      ]
    }"#;

    #[test]
    fn parse_opensubtitles_response() {
        let resp: OsSearchResponse = serde_json::from_str(SEARCH_JSON).unwrap();
        assert_eq!(resp.total_count, 1);
        assert_eq!(resp.data.len(), 1);
        assert_eq!(resp.data[0].attributes.subtitle_id, "abc123");
        assert_eq!(resp.data[0].attributes.language, "en");
    }

    #[test]
    fn to_hits_maps_fields() {
        let resp: OsSearchResponse = serde_json::from_str(SEARCH_JSON).unwrap();
        let hits = to_subtitle_hits(&resp);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].provider, "opensubtitles2");
        assert_eq!(hits[0].release_name, "Inception.2010.1080p.BluRay.x264");
        assert_eq!(hits[0].language, "en");
        assert_eq!(hits[0].votes, 50);
        assert!(hits[0].rating > 4.0);
    }
}
