//! TheSportsDB scraper — sports leagues as TV shows (API key, v1 JSON API).
//!
//! Mirrors the `TheSportsDbTvShowMetadataProvider` of tinyMediaManager, which
//! maps a sports **league** to a *show*, its **seasons** to seasons, and the
//! **events** (matches) within a season to *episodes*.
//!
//! The v1 API puts the key in the URL path:
//! - `json/{api_key}/searchfilename.php?d={query}` → search leagues
//! - `json/{api_key}/lookupleague.php?id={id}` → league details
//! - `json/{api_key}/search_all_seasons.php?id={id}` → seasons
//! - `json/{api_key}/eventsseason.php?id={id}&s={season}` → events
//!
//! Parsing is split into pure functions over JSON (see [`entities`]) so it can
//! be unit-tested without network access.

use tmm_core::tvshow::{Person, PersonType};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TheSportsDbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no TheSportsDB match found for '{0}'")]
    NotFound(String),

    #[error("TheSportsDB error: {0}")]
    Api(String),
}

pub type TheSportsDbResult<T> = std::result::Result<T, TheSportsDbError>;

mod entities;
pub use entities::*;

/// TheSportsDB Scraper.
pub struct TheSportsDbScraper {
    api_key: String,
    base_url: String,
}

impl TheSportsDbScraper {
    /// Create a new TheSportsDbScraper with the live v1 endpoints.
    pub fn new(api_key: String) -> Self {
        let key = if api_key.is_empty() { "3".to_string() } else { api_key };
        Self {
            base_url: format!("https://www.thesportsdb.com/api/v1/json/{key}/"),
            api_key: key,
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// GET a JSON body from the TheSportsDB API (relative path appended to base).
    fn get_json(&self, path: &str) -> TheSportsDbResult<String> {
        let url = format!("{}{}", self.base_url, path);
        let body = reqwest::blocking::get(&url)
            .map_err(TheSportsDbError::Http)?
            .text()
            .map_err(TheSportsDbError::Http)?;
        Ok(body)
    }

    /// Search leagues (shows) by name.
    pub fn search_shows(&self, query: &str) -> TheSportsDbResult<Vec<TsdLeagueDetail>> {
        let path = format!("searchfilename.php?d={}", urlencoding::encode(query));
        let json = self.get_json(&path)?;
        let raw: entities::RawLeagues = serde_json::from_str(&json)?;
        if raw.leagues.is_empty() {
            return Err(TheSportsDbError::NotFound(query.to_string()));
        }
        Ok(raw.leagues)
    }

    /// Fetch a league's details by id.
    pub fn get_show(&self, league_id: &str) -> TheSportsDbResult<TsdLeagueDetail> {
        let json = self.get_json(&format!("lookupleague.php?id={league_id}"))?;
        let raw: entities::RawLeagues = serde_json::from_str(&json)?;
        entities::first_league(&raw)
            .cloned()
            .ok_or_else(|| TheSportsDbError::NotFound(league_id.to_string()))
    }

    /// Fetch a league's seasons.
    pub fn get_show_seasons(&self, league_id: &str) -> TheSportsDbResult<Vec<TsdSeason>> {
        let json = self.get_json(&format!("search_all_seasons.php?id={league_id}"))?;
        let raw: entities::RawSeasons = serde_json::from_str(&json)?;
        Ok(raw.seasons)
    }

    /// Fetch a league's events (matches) for one season.
    pub fn get_season_events(&self, league_id: &str, season: &str) -> TheSportsDbResult<Vec<TsdEvent>> {
        let path = format!("eventsseason.php?id={league_id}&s={}", urlencoding::encode(season));
        let json = self.get_json(&path)?;
        let raw: entities::RawEvents = serde_json::from_str(&json)?;
        Ok(raw.events)
    }

    /// Fetch all of a league's seasons and their events (one request per season).
    pub fn get_show_episodes(&self, league_id: &str) -> TheSportsDbResult<Vec<TsdEvent>> {
        let seasons = self.get_show_seasons(league_id)?;
        let mut events = Vec::new();
        for s in &seasons {
            if s.str_season.is_empty() {
                continue;
            }
            if let Ok(ev) = self.get_season_events(league_id, &s.str_season) {
                events.extend(ev);
            }
        }
        Ok(events)
    }

    /// Scrape a "show" (league): search by title, take the best match, fetch
    /// details + seasons + events, and apply them to the local `TvShow`.
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> TheSportsDbResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title)?;
        let best = results
            .iter()
            .find(|r| r.str_league.eq_ignore_ascii_case(&show.title))
            .cloned()
            .or_else(|| results.into_iter().next())
            .ok_or_else(|| TheSportsDbError::NotFound(show.title.clone()))?;
        let details = self.get_show(&best.id_league)?;
        let mut s = apply_details_to_show(TsdShowDetails::from(details), show);

        // Episodes (events), grouped into seasons.
        for season in self.get_show_seasons(&best.id_league)? {
            if let Some(year) = season_year(&season.str_season) {
                s.seasons.push(tmm_core::tvshow::Season {
                    season_number: year as u32,
                    ..Default::default()
                });
            }
            if season.str_season.is_empty() {
                continue;
            }
            for (i, e) in self.get_season_events(&best.id_league, &season.str_season)?.iter().enumerate() {
                s.episodes.push(tmm_core::tvshow::Episode {
                    episode_number: (i + 1) as u32,
                    season_number: season_year(&season.str_season).unwrap_or(0) as u32,
                    title: e.str_event.clone(),
                    plot: e.str_description_en.clone().filter(|p| !p.is_empty()),
                    ..Default::default()
                });
            }
        }
        s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        Ok(s)
    }
}

impl From<TsdLeagueDetail> for TsdShowDetails {
    fn from(v: TsdLeagueDetail) -> Self {
        Self {
            league_id: v.id_league,
            title: v.str_league,
            sport: v.str_sport,
            country: v.str_country,
            year: v
                .int_formed_year
                .as_deref()
                .and_then(|y| y.parse().ok()),
            plot: v.str_description_en.unwrap_or_default(),
            poster: v.str_poster,
            banner: v.str_banner,
            seasons: Vec::new(),
        }
    }
}

/// Apply TheSportsDB details to a `TvShow`, preserving local data (file paths).
pub fn apply_details_to_show(
    details: TsdShowDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    let mut s = show.clone();
    if !details.league_id.is_empty() {
        s.ids.extra.insert("thesportsdb".to_string(), details.league_id);
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if let Some(y) = details.year {
        s.year = Some(y);
    }
    if !details.plot.is_empty() {
        s.plot = Some(details.plot);
    }
    if let Some(country) = details.country {
        if !country.is_empty() {
            s.countries.push(country);
        }
    }
    if !details.sport.is_empty() {
        // Sports league "genre" — keep the sport as the sole genre.
        if s.genres.is_empty() {
            s.genres.push(details.sport);
        }
    }
    let _ = PersonType::Actor;
    let _ = Person::default;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_show_fields() {
        let raw: entities::RawLeagues = serde_json::from_str(entities::testdata::LEAGUES_JSON).unwrap();
        let league = entities::first_league(&raw).unwrap().clone();
        let details = TsdShowDetails::from(league);
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "premier league".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Premier League"));

        let s = apply_details_to_show(details, &show);
        assert_eq!(s.ids.extra.get("thesportsdb").map(String::as_str), Some("4339"));
        assert_eq!(s.title, "Premier League");
        assert_eq!(s.year, Some(1992));
        assert!(s.plot.is_some());
        assert!(s.countries.contains(&"England".to_string()));
        assert!(s.genres.contains(&"Soccer".to_string()));
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Premier League")));
    }

    /// Live smoke test against thesportsdb.com (needs network + a valid key).
    #[test]
    #[ignore]
    fn live_search_and_show() {
        let key = std::env::var("TSDB_API_KEY").unwrap_or_else(|_| "3".to_string());
        let s = TheSportsDbScraper::new(key);
        let results = s.search_shows("Premier League").unwrap();
        assert!(!results.is_empty());
        let d = s.get_show(&results[0].id_league).unwrap();
        assert!(!d.str_league.is_empty());
    }
}
