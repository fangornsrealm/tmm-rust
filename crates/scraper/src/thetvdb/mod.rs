//! TheTVDB scraper — TV shows + episodes via the TheTVDB API v4 (API key).
//!
//! Mirrors the `TheTvDbTvShowMetadataProvider` + `*Service` interfaces of
//! tinyMediaManager. TheTVDB v4 requires a Bearer token; for read-only access
//! a personal API key is accepted as the `Authorization: Bearer <key>` header
//! (the Java client logs in to obtain a token — the API-key path is the
//! equivalent for this port and matches how TMDB etc. are keyed here).
//!
//! Endpoints:
//! - `GET /search?query=&type=series&year=`
//! - `GET /series/{id}/extended`
//! - `GET /series/{id}/episodes/default`
//!
//! Parsing is split into pure functions over JSON (see [`entities`]) so it can
//! be unit-tested without network access.

use tmm_core::tvshow::{Person, PersonType};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TheTvDbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no TheTVDB match found for '{0}'")]
    NotFound(String),

    #[error("TheTVDB error: {0}")]
    Api(String),
}

pub type TheTvDbResult<T> = std::result::Result<T, TheTvDbError>;

mod entities;
pub use entities::*;

/// TheTVDB Scraper.
pub struct TheTvDbScraper {
    api_key: String,
    base_url: String,
}

impl TheTvDbScraper {
    /// Create a new TheTvDbScraper with the live TheTVDB v4 endpoints.
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            base_url: "https://api4.thetvdb.com/v4/".to_string(),
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// GET a JSON body from the TheTVDB API (relative path appended to the base).
    fn get_json(&self, path: &str) -> TheTvDbResult<String> {
        let url = format!("{}{}", self.base_url, path);
        let body = reqwest::blocking::Client::builder()
            .build()
            .map_err(TheTvDbError::Http)?
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .send()
            .map_err(TheTvDbError::Http)?
            .text()
            .map_err(TheTvDbError::Http)?;
        Ok(body)
    }

    /// Search TV shows by name (and optional year).
    pub fn search_shows(&self, query: &str, year: Option<i32>) -> TheTvDbResult<Vec<TvdvSearchResult>> {
        let mut q = format!(
            "search?query={}&type=series",
            urlencoding::encode(query)
        );
        if let Some(y) = year {
            q.push_str(&format!("&year={y}"));
        }
        let json = self.get_json(&q)?;
        let raw: entities::RawResponse<Vec<entities::RawSearchResult>> = serde_json::from_str(&json)?;
        let data = raw.data.ok_or_else(|| TheTvDbError::Api("no data in response".into()))?;
        let results: Vec<TvdvSearchResult> = data.into_iter().map(Into::into).collect();
        if results.is_empty() {
            return Err(TheTvDbError::NotFound(query.to_string()));
        }
        Ok(results)
    }

    /// Fetch a show's extended details by TheTVDB id.
    pub fn get_show(&self, tvdb_id: i64) -> TheTvDbResult<TvdvShowDetails> {
        let json = self.get_json(&format!("series/{tvdb_id}/extended"))?;
        let raw: entities::RawResponse<entities::RawSeriesExtended> = serde_json::from_str(&json)?;
        let data = raw.data.ok_or_else(|| TheTvDbError::Api("no data in response".into()))?;
        Ok(data.into())
    }

    /// Fetch a show's episodes (default season type).
    pub fn get_show_episodes(&self, tvdb_id: i64) -> TheTvDbResult<Vec<TvdvEpisode>> {
        let json = self.get_json(&format!("series/{tvdb_id}/episodes/default"))?;
        let raw: entities::RawResponse<entities::RawSeriesEpisodes> = serde_json::from_str(&json)?;
        let data = raw.data.ok_or_else(|| TheTvDbError::Api("no data in response".into()))?;
        Ok(data.into())
    }

    /// Scrape a TV show: search by title, take the best match, fetch details + episodes.
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> TheTvDbResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title, show.year)?;
        let best = results
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(&show.title))
            .cloned()
            .or_else(|| results.first().cloned())
            .ok_or_else(|| TheTvDbError::NotFound(show.title.clone()))?;
        let tvdb_id = best
            .tvdb_id
            .as_deref()
            .and_then(|s| s.parse::<i64>().ok())
            .ok_or_else(|| TheTvDbError::NotFound(show.title.clone()))?;
        let details = self.get_show(tvdb_id)?;
        let mut s = apply_details_to_show(details, show);
        if let Ok(episodes) = self.get_show_episodes(tvdb_id) {
            for e in episodes {
                s.episodes.push(tmm_core::tvshow::Episode {
                    episode_number: e.episode_number,
                    season_number: e.season_number,
                    title: e.title.clone(),
                    plot: e.overview.filter(|o| !o.is_empty()),
                    ..Default::default()
                });
            }
            s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        }
        Ok(s)
    }
}

/// Apply TheTVDB details to a `TvShow`, preserving local data (file paths).
pub fn apply_details_to_show(
    details: TvdvShowDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    let mut s = show.clone();
    if let Some(id) = details.tvdb_id {
        s.ids.tvdb_id = Some(id);
    }
    if let Some(id) = details.remote_ids.tmdb {
        s.ids.tmdb_id = Some(id);
    }
    if let Some(id) = &details.remote_ids.imdb {
        if id.starts_with("tt") {
            s.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if let Some(n) = details.original_name {
        if !n.is_empty() {
            s.original_title = Some(n);
        }
    }
    if let Some(year) = details.first_aired.as_deref().and_then(|d| d.get(..4)) {
        if let Ok(y) = year.parse() {
            s.year = Some(y);
        }
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if let Some(n) = details.network {
        if !n.is_empty() {
            s.studio = Some(n);
        }
    }
    if let Some(country) = details.country {
        if !country.is_empty() {
            s.countries.push(country);
        }
    }
    if let Some(lang) = details.original_language {
        if !lang.is_empty() {
            s.countries.push(lang);
        }
    }
    if let Some(rating) = details.score {
        s.rating = Some(tmm_core::tvshow::Rating {
            source: "thetvdb".to_string(),
            value: rating,
            max_value: 10,
            ..Default::default()
        });
    }
    s.actors = details
        .characters
        .into_iter()
        .map(|c| Person {
            name: c.name,
            role: c.role,
            person_type: PersonType::Actor,
            ..Default::default()
        })
        .collect();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_show_fields() {
        let raw: entities::RawResponse<entities::RawSeriesExtended> =
            serde_json::from_str(entities::testdata::SERIES_JSON).unwrap();
        let d: TvdvShowDetails = raw.data.expect("series data present").into();
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "breaking bad".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Breaking Bad"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.tvdb_id, Some(81189));
        assert_eq!(s.ids.tmdb_id, Some(1399));
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(s.title, "Breaking Bad");
        assert_eq!(s.year, Some(2008));
        assert!(!s.genres.is_empty());
        assert_eq!(s.studio.as_deref(), Some("AMC"));
        assert!(s.rating.as_ref().map(|r| r.source == "thetvdb").unwrap());
        assert_eq!(s.actors.len(), 2);
        assert_eq!(s.actors[0].name, "Walter White");
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Breaking Bad")));
    }

    /// Live smoke test against api4.thetvdb.com (needs API key + network).
    #[test]
    #[ignore]
    fn live_search_and_show() {
        let key = std::env::var("TVDB_API_KEY").unwrap();
        let s = TheTvDbScraper::new(key);
        let results = s.search_shows("Breaking Bad", None).unwrap();
        assert!(!results.is_empty());
        let tvdb_id: i64 = results[0].tvdb_id.as_deref().unwrap().parse().unwrap();
        let d = s.get_show(tvdb_id).unwrap();
        assert!(!d.title.is_empty());
    }
}
