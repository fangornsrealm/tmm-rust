//! Fanart.tv scraper - artwork for movies and TV shows via the Fanart.tv API.
//!
//! Mirrors the Java `FanartTvMovieArtworkProvider` / `FanartTvTvShowArtworkProvider`
//! flow of tinyMediaManager:
//! - base `https://webservice.fanart.tv/v3.2/`
//! - `GET movies/{imdbId|tmdbId}` for movie artwork (IMDB first, TMDB fallback)
//! - `GET tv/{tvdbId}` for TV show artwork
//! - headers: `api-key` (required) and `client-key` (optional VIP key)
//!
//! Parsing is split out into pure functions over JSON strings so it can be
//! unit-tested without network access.

use tmm_core::movie::ArtworkKind;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum FanartTvError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no Fanart.tv artwork found for '{0}'")]
    NotFound(String),

    #[error("Fanart.tv error: {0}")]
    Api(String),
}

pub type FanartTvResult<T> = std::result::Result<T, FanartTvError>;

mod entities;
pub use entities::*;

/// Fanart.tv Scraper (API key required, optional client/VIP key).
pub struct FanartTvScraper {
    base_url: String,
    api_key: String,
    client_key: String,
}

impl FanartTvScraper {
    /// Create a new FanartTvScraper with the live API and the given API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            base_url: "https://webservice.fanart.tv/v3.2/".to_string(),
            api_key: api_key.into(),
            client_key: String::new(),
        }
    }

    /// Set the optional fanart.tv VIP client key.
    pub fn with_client_key(mut self, client_key: impl Into<String>) -> Self {
        self.client_key = client_key.into();
        self
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String, api_key: impl Into<String>) -> Self {
        Self {
            base_url,
            api_key: api_key.into(),
            client_key: String::new(),
        }
    }

    /// Fetch all artwork for a movie. Tries the IMDB id first and falls back
    /// to the TMDB id (Java `FanartTvMovieArtworkProvider` flow).
    pub fn get_movie_images(
        &self,
        imdb_id: Option<&str>,
        tmdb_id: Option<i64>,
    ) -> FanartTvResult<Option<FanartTvImages>> {
        if let Some(imdb) = imdb_id.filter(|s| !s.trim().is_empty()) {
            if let Some(images) = self.get_images(&format!("movies/{imdb}"))? {
                return Ok(Some(images));
            }
        }
        if let Some(tmdb) = tmdb_id.filter(|v| *v > 0) {
            return self.get_images(&format!("movies/{tmdb}"));
        }
        Ok(None)
    }

    /// Fetch all artwork for a TV show by its TVDB id.
    pub fn get_tv_show_images(&self, tvdb_id: i64) -> FanartTvResult<Option<FanartTvImages>> {
        if tvdb_id > 0 {
            self.get_images(&format!("tv/{tvdb_id}"))
        } else {
            Ok(None)
        }
    }

    /// Movie artwork of one `ArtworkKind` (IMDB first, TMDB fallback).
    pub fn get_movie_artwork(
        &self,
        kind: ArtworkKind,
        imdb_id: Option<&str>,
        tmdb_id: Option<i64>,
    ) -> FanartTvResult<Vec<tmm_core::movie::Artwork>> {
        match self.get_movie_images(imdb_id, tmdb_id)? {
            Some(images) => Ok(artworks_for(&images, kind)),
            None => Ok(Vec::new()),
        }
    }

    /// TV show artwork of one `ArtworkKind`.
    pub fn get_tv_show_artwork(
        &self,
        kind: ArtworkKind,
        tvdb_id: i64,
    ) -> FanartTvResult<Vec<tmm_core::movie::Artwork>> {
        match self.get_tv_show_images(tvdb_id)? {
            Some(images) => Ok(artworks_for(&images, kind)),
            None => Ok(Vec::new()),
        }
    }

    /// Fetch the `Images` payload for a path, returning `None` when the API
    /// responds with a 404 / error body (Java treats those as "no artwork").
    fn get_images(&self, path: &str) -> FanartTvResult<Option<FanartTvImages>> {
        let url = if path.starts_with("http") {
            path.to_string()
        } else {
            format!("{}{}", self.base_url.trim_end_matches('/'), path)
        };
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(FanartTvError::Http)?;
        let mut request = client.get(&url).header("api-key", &self.api_key);
        if !self.client_key.trim().is_empty() {
            request = request.header("client-key", &self.client_key);
        }
        let response = request.send().map_err(FanartTvError::Http)?;
        let status = response.status();
        let body = response.text().map_err(FanartTvError::Http)?;
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(FanartTvError::Api(format!("HTTP {status}: {}", body.trim())));
        }
        match parse_images(&body) {
            Ok(images) if !images.name.trim().is_empty() || !images.has_any_images() => Ok(Some(images)),
            Ok(_) => Ok(None),
            Err(FanartTvError::Serialization(_)) => Ok(None), // error body, not JSON
            Err(e) => Err(e),
        }
    }
}

/// Parse a Fanart.tv `movies/{id}` or `tv/{id}` response.
pub fn parse_images(json: &str) -> FanartTvResult<FanartTvImages> {
    let images: FanartTvImages = serde_json::from_str(json)?;
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_images_movie_and_tv() {
        let m = parse_images(entities::tests::MOVIE_IMAGES_JSON).unwrap();
        assert_eq!(m.name, "The Dark Knight");
        assert_eq!(m.tmdb_id.as_deref(), Some("155"));
        assert!(m.has_any_images());
        let t = parse_images(entities::tests::TV_IMAGES_JSON).unwrap();
        assert_eq!(t.name, "Breaking Bad");
    }

    #[test]
    fn scraper_holds_configuration() {
        let s = FanartTvScraper::new("test-api-key").with_client_key("vip");
        assert_eq!(s.api_key, "test-api-key");
        assert_eq!(s.client_key, "vip");
        assert!(s.base_url.starts_with("https://webservice.fanart.tv/v3.2"));

        let custom = FanartTvScraper::with_base_url("http://localhost:8080".to_string(), "k");
        assert_eq!(custom.base_url, "http://localhost:8080");
    }
}
