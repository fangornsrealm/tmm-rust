//! Fernsehserien.de scraper — German TV shows (no API key, HTML).
//!
//! Mirrors the `FernsehserienTvShowMetadataProvider` of tinyMediaManager:
//! - `search_shows(query)` → `/suche/<query>`
//! - `get_show(path)` → `/<show>`
//! - `get_episodes(path)` → `/<show>/episodenguide`
//!
//! Parsing is in pure functions over HTML (see [`entities`]) so it can be
//! unit-tested offline.

use tmm_core::tvshow::{Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum FernsehserienError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no Fernsehserien match found for '{0}'")]
    NotFound(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type FernsehserienResult<T> = std::result::Result<T, FernsehserienError>;

mod entities;
pub use entities::*;

/// Fernsehserien.de Scraper.
pub struct FernsehserienScraper {
    base_url: String,
}

impl Default for FernsehserienScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl FernsehserienScraper {
    /// Create a new FernsehserienScraper with the live fernsehserien.de endpoints.
    pub fn new() -> Self {
        Self { base_url: "https://www.fernsehserien.de/".to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { base_url }
    }

    fn client() -> reqwest::blocking::Client {
        reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .unwrap_or_default()
    }

    /// GET a page as text.
    fn get(&self, path: &str) -> FernsehserienResult<String> {
        let url = if path.starts_with("http") {
            path.to_string()
        } else {
            format!("{}{}", self.base_url, path.trim_start_matches('/'))
        };
        let body = Self::client()
            .get(&url)
            .send()
            .map_err(FernsehserienError::Http)?
            .text()
            .map_err(FernsehserienError::Http)?;
        Ok(body)
    }

    /// Search TV shows by title on fernsehserien.de.
    pub fn search_shows(&self, query: &str) -> FernsehserienResult<Vec<FsSearchResult>> {
        let url = format!("suche/{}", urlencoding::encode(query.trim()));
        let html = self.get(&url)?;
        let results = parse_search(&html, &self.base_url);
        if results.is_empty() {
            return Err(FernsehserienError::NotFound(query.to_string()));
        }
        Ok(results)
    }

    /// Fetch a show's details by its path (the relative URL from a search result).
    pub fn get_show(&self, show_path: &str) -> FernsehserienResult<FsShowDetails> {
        let html = self.get(show_path)?;
        Ok(parse_show(&html, show_path))
    }

    /// Fetch all of a show's episodes from its `/episodenguide` page.
    pub fn get_episodes(&self, show_path: &str) -> FernsehserienResult<Vec<FsEpisode>> {
        let html = self.get(&format!("{show_path}/episodenguide"))?;
        Ok(parse_episode_guide(&html))
    }

    /// Scrape a TV show: search, take the best result, fetch details + episodes.
    pub fn scrape_show(
        &self,
        show: &tmm_core::tvshow::TvShow,
    ) -> FernsehserienResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&show.title))
            .cloned()
            .or_else(|| results.first().cloned())
            .ok_or_else(|| FernsehserienError::NotFound(show.title.clone()))?;
        let details = self.get_show(&best.show_path)?;
        let mut s = apply_details_to_show(details, show);
        if let Ok(episodes) = self.get_episodes(&best.show_path) {
            for e in episodes {
                s.episodes.push(tmm_core::tvshow::Episode {
                    episode_number: e.episode.max(0) as u32,
                    season_number: e.season.max(0) as u32,
                    title: e.title.clone(),
                    ..Default::default()
                });
            }
            s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        }
        Ok(s)
    }
}

/// Apply Fernsehserien details to a `TvShow`, preserving local data (file paths).
pub fn apply_details_to_show(
    details: FsShowDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    let mut s = show.clone();
    s.ids.extra.insert("fernsehserien".to_string(), details.show_path.clone());
    if let Some(id) = &details.imdb_id {
        if id.starts_with("tt") {
            s.ids.imdb_id = Some(id.clone());
        }
    }
    if let Some(id) = &details.tvdb_id {
        if let Ok(v) = id.parse::<u64>() {
            s.ids.tvdb_id = Some(v as i64);
        }
    }
    if let Some(id) = &details.tvmaze_id {
        s.ids.extra.insert("tvmaze".to_string(), id.clone());
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if let Some(y) = details.year {
        s.year = Some(y);
    }
    if let Some(t) = details.original_title {
        if !t.is_empty() {
            s.original_title = Some(t);
        }
    }
    if !details.plot.is_empty() {
        s.plot = Some(details.plot);
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if !details.countries.is_empty() {
        s.countries = details.countries;
    }
    // Fernsehserien does not expose a numeric rating on the detail page.
    let _ = Rating::default();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_show_fields() {
        let d = parse_show(
            entities::tests::SHOW_HTML,
            "sherlock",
        );
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "sherlock".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Sherlock"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.extra.get("fernsehserien").map(String::as_str), Some("sherlock"));
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt1475582"));
        assert_eq!(s.ids.tvdb_id, Some(181635));
        assert_eq!(s.ids.extra.get("tvmaze").map(String::as_str), Some("410"));
        assert_eq!(s.title, "Sherlock");
        assert_eq!(s.year, Some(2010));
        assert_eq!(s.original_title.as_deref(), Some("Sherlock Holmes"));
        assert!(s.plot.is_some());
        assert!(!s.genres.is_empty());
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Sherlock")));
    }

    /// Live smoke test against fernsehserien.de (needs network).
    #[test]
    #[ignore]
    fn live_search_and_show() {
        let s = FernsehserienScraper::new();
        let results = s.search_shows("Sherlock").unwrap();
        assert!(!results.is_empty());
        let d = s.get_show(&results[0].show_path).unwrap();
        assert!(!d.title.is_empty());
    }
}
