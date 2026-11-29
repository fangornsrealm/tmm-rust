//! TVMaze scraper - TV shows and episodes via the TVMaze API (no key needed).
//!
//! Mirrors the `TvMazeTvShowMetadataProvider` flow of tinyMediaManager:
//! - `GET /search/shows?q=<query>` for search
//! - `GET /lookup/shows?thetvdb=<id>` or `/lookup/shows?id=<tvmazeId>` for details
//! - `GET /shows/{id}/episodes?specials=1` for all episodes in one call
//!
//! Parsing is split out into pure functions over JSON strings so it can be
//! unit-tested without network access.

use tmm_core::tvshow::Rating;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TvMazeError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no TVMaze match found for '{0}'")]
    NotFound(String),

    #[error("TVMaze error: {0}")]
    Api(String),
}

pub type TvMazeResult<T> = std::result::Result<T, TvMazeError>;

mod entities;
pub use entities::*;

/// TVMaze Scraper (no API key required).
pub struct TvMazeScraper {
    base_url: String,
}

impl Default for TvMazeScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl TvMazeScraper {
    /// Create a new TvMazeScraper with the live TVMaze API.
    pub fn new() -> Self {
        Self { base_url: "https://api.tvmaze.com".to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { base_url }
    }

    /// Perform a raw GET against the TVMaze API.
    fn get(&self, path: &str) -> TvMazeResult<String> {
        let url = format!("{}{}", self.base_url, path);
        let body = reqwest::blocking::get(&url)
            .map_err(TvMazeError::Http)?
            .text()
            .map_err(TvMazeError::Http)?;
        Ok(body)
    }

    /// Search TV shows by name (TVMaze `/search/shows?q=<query>`).
    pub fn search_shows(&self, query: &str) -> TvMazeResult<Vec<TvMazeSearchResult>> {
        let json = self.get(&format!("/search/shows?q={}", urlencoding::encode(query)))?;
        parse_search(&json)
    }

    /// Look up a show by TVMaze id, TVDB id or IMDB id (`/lookup/shows`).
    pub fn get_show(&self, show_id: &str) -> TvMazeResult<TvMazeShow> {
        let json = self.get(&format!("/lookup/shows?id={show_id}"))?;
        parse_lookup(&json)
    }

    /// Look up a show by its TVDB id.
    pub fn get_show_by_tvdb(&self, tvdb_id: u64) -> TvMazeResult<TvMazeShow> {
        let json = self.get(&format!("/lookup/shows?thetvdb={tvdb_id}"))?;
        parse_lookup(&json)
    }

    /// Look up a show by its IMDB id.
    pub fn get_show_by_imdb(&self, imdb_id: &str) -> TvMazeResult<TvMazeShow> {
        let json = self.get(&format!("/lookup/shows?imdb={imdb_id}"))?;
        parse_lookup(&json)
    }

    /// Fetch all episodes (including specials) of a show (`/shows/{id}/episodes?specials=1`).
    pub fn get_show_episodes(&self, show_id: u64) -> TvMazeResult<Vec<TvMazeEpisode>> {
        let json = self.get(&format!("/shows/{show_id}/episodes?specials=1"))?;
        parse_episodes(&json)
    }

    /// Scrape a TV show: search by title, take the best match, fetch details
    /// and every episode, and apply them.
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> TvMazeResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title)?;
        let first = results
            .iter()
            .find(|r| r.show.name.eq_ignore_ascii_case(&show.title))
            .cloned()
            .or_else(|| results.first().cloned())
            .ok_or_else(|| TvMazeError::NotFound(show.title.clone()))?;
        let details = self.get_show(&first.show.id.to_string())?;
        let mut s = apply_details_to_show(details, show);
        let tvmaze_id = s.ids.extra.get("tvmaze").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        if tvmaze_id > 0 {
            if let Ok(episodes) = self.get_show_episodes(tvmaze_id) {
                for e in episodes {
                    s.episodes.push(tmm_core::tvshow::Episode {
                        episode_number: e.number,
                        season_number: e.season,
                        title: e.name.clone(),
                        plot: if e.summary.is_empty() { None } else { Some(strip_html(&e.summary)) },
                        release_date: parse_iso_date(&e.airdate),
                        runtime: e.runtime,
                        ..Default::default()
                    });
                }
                s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
            }
        }
        Ok(s)
    }
}

/// Parse a TVMaze `/search/shows` response.
pub fn parse_search(json: &str) -> TvMazeResult<Vec<TvMazeSearchResult>> {
    let v: Vec<TvMazeSearchResult> = serde_json::from_str(json)?;
    Ok(v)
}

/// Parse a TVMaze `/lookup/shows` response.
pub fn parse_lookup(json: &str) -> TvMazeResult<TvMazeShow> {
    let v: TvMazeShow = serde_json::from_str(json)?;
    Ok(v)
}

/// Parse a TVMaze `/shows/{id}/episodes` response.
pub fn parse_episodes(json: &str) -> TvMazeResult<Vec<TvMazeEpisode>> {
    let v: Vec<TvMazeEpisode> = serde_json::from_str(json)?;
    Ok(v)
}

/// Parse an ISO date from TVMaze ("2010-07-15"), or `None`.
fn parse_iso_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = s.parse::<chrono::DateTime<chrono::Utc>>() {
        return Some(dt);
    }
    if let Ok(d) = s.parse::<chrono::NaiveDate>() {
        if let Some(dt) = d.and_hms_opt(0, 0, 0) {
            return Some(dt.and_utc());
        }
    }
    None
}

/// Apply TVMaze show details to a `TvShow`, preserving local data (file paths,
/// already-known episodes).
pub fn apply_details_to_show(
    details: TvMazeShow,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    let mut s = show.clone();
    let year = details.year();
    s.ids.extra.insert("tvmaze".to_string(), details.id.to_string());
    if let Some(ext) = details.externals.as_ref() {
        if let Some(t) = ext.thetvdb_id.as_deref().and_then(|v| v.parse::<u64>().ok()) {
            s.ids.tvdb_id = Some(t as i64);
        }
        if let Some(imdb) = ext.imdb_id.as_deref() {
            if !imdb.is_empty() {
                s.ids.imdb_id = Some(imdb.to_string());
            }
        }
    }
    if !details.name.is_empty() {
        s.title = details.name;
        s.sort_title = s.title.clone();
    }
    if !details.summary.is_empty() {
        s.plot = Some(strip_html(&details.summary));
    }
    if let Some(y) = year {
        s.year = Some(y);
    }
    if let Some(dt) = parse_iso_date(&details.premiered) {
        s.release_date = Some(dt);
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if let Some(n) = details.network.as_ref().or(details.web_channel.as_ref()) {
        if !n.name.is_empty() {
            s.studio = Some(n.name.clone());
        }
    }
    if let Some(r) = details.rating.as_ref().and_then(|r| r.average) {
        s.rating = Some(Rating {
            source: "tvmaze".to_string(),
            value: r,
            max_value: 10,
            ..Default::default()
        });
    }
    if let Some(image) = details.image.as_ref() {
        if !image.medium.is_empty() {
            s.artwork_path = Some(std::path::PathBuf::from(image.medium.clone()));
        }
    }
    if let Some(runtime) = details.runtime.or(details.average_runtime) {
        s.runtime = Some(runtime);
    }
    if !details.language.is_empty() {
        s.countries.push(details.language.clone());
    }
    // TVMaze search/lookup does not include cast — the Java provider gets it
    // via the `/shows/{id}?embed[]=cast` call which we skip here (the caller
    // can fetch `/shows/{id}?embed[]=cast` if they need cast/crew).
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_show_fields() {
        let d = parse_lookup(crate::tvmaze::entities::tests::LOOKUP_JSON).unwrap();
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "breaking bad".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Breaking Bad"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.extra.get("tvmaze").map(String::as_str), Some("81"));
        assert_eq!(s.ids.tvdb_id, Some(81189));
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(s.title, "Breaking Bad");
        assert_eq!(s.year, Some(2008));
        assert!(s.plot.is_some());
        assert!(s.plot.as_ref().unwrap().contains("chemistry teacher"));
        assert!(s.release_date.is_some());
        assert_eq!(s.genres, vec!["Drama".to_string(), "Crime".to_string()]);
        assert_eq!(s.studio.as_deref(), Some("AMC"));
        assert!(s.rating.as_ref().map(|r| r.source == "tvmaze").unwrap());
        assert_eq!(s.runtime, Some(47));
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Breaking Bad")));
    }

    #[test]
    fn parse_iso_date_handles_iso() {
        assert!(parse_iso_date("2010-07-15").is_some());
        assert!(parse_iso_date("").is_none());
    }

    /// Live smoke test against api.tvmaze.com (needs network).
    #[test]
    #[ignore]
    fn live_search_and_show() {
        let s = TvMazeScraper::new();
        let results = s.search_shows("Breaking Bad").unwrap();
        assert!(!results.is_empty());
        let d = s.get_show(&results[0].show.id.to_string()).unwrap();
        assert!(!d.name.is_empty());
    }
}
