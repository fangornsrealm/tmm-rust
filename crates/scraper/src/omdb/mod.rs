//! OMDb scraper - movies, TV shows and episodes via the OMDb API (api key).
//!
//! Mirrors the `OmdbMovieMetadataProvider` / `OmdbTvShowMetadataProvider`
//! flow of tinyMediaManager:
//! - `GET /?apikey=...&s=<query>&type=movie|series&r=json` for search,
//!   falling back to `&t=<query>` (direct lookup) when the search list is empty
//! - `GET /?apikey=...&i=<imdbId>&type=movie|series&plot=full&tomatoes=true`
//!   for details
//! - `GET /?apikey=...&i=<imdbId>&type=series&Season=<n>` for the episode list
//!
//! Parsing is split out into pure functions over JSON strings so it can be
//! unit-tested without network access.

use chrono::Datelike;
use tmm_core::movie::{Movie, Person, PersonType, Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum OmdbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no OMDb match found for '{0}'")]
    NotFound(String),

    #[error("OMDb error: {0}")]
    Api(String),
}

pub type OmdbResult<T> = std::result::Result<T, OmdbError>;

mod entities;
pub use entities::*;

/// OMDb Scraper.
pub struct OmdbScraper {
    api_key: String,
    base_url: String,
}

impl OmdbScraper {
    /// Create a new OmdbScraper with the live OMDb endpoints.
    ///
    /// The key is normalised: if the user pasted a full example URL (e.g.
    /// `https://www.omdbapi.com/?apikey=...&s=...` from the OMDb website),
    /// only the `apikey` parameter is kept.
    pub fn new(api_key: String) -> Self {
        Self {
            api_key: crate::shared::sanitize_api_key(&api_key),
            base_url: "https://www.omdbapi.com".to_string(),
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// GET a JSON body from the OMDb API with the given query string.
    fn get_json(&self, query: &str) -> OmdbResult<String> {
        let url = format!("{}/?apikey={}&{}", self.base_url, self.api_key, query);
        let body = reqwest::blocking::get(&url).map_err(OmdbError::Http)?.text().map_err(OmdbError::Http)?;
        // OMDb reports a textual failure (bad key, no result) as
        // `{"Response": "False", ...}`.
        if body.contains("\"Response\": \"False\"") || body.contains("\"Response\":\"False\"") {
            let msg = if body.contains("Invalid API key") {
                if self.api_key.trim().is_empty()
                    || self.api_key.contains("://")
                    || self.api_key.len() > 64
                {
                    "invalid OMDb API key — please paste only the 32-character key \
                     (Options → OMDb key), not the full example URL from omdbapi.com"
                        .to_string()
                } else {
                    "invalid OMDb API key — check Options → OMDb key (only the 32-character key, no URL)".to_string()
                }
            } else if body.contains("No API key") {
                "no OMDb API key set — get one free at https://www.omdbapi.com/apikey.aspx and enter it under Options → OMDb key".to_string()
            } else {
                body.clone()
            };
            return Err(OmdbError::Api(msg));
        }
        Ok(body)
    }

    /// Search movies by title (OMDb `s=<query>&type=movie`), falling back to a
    /// direct title lookup (`t=<query>&type=movie`) when the list is empty —
    /// exactly like the Java provider.
    pub fn search_movies(&self, query: &str) -> OmdbResult<Vec<OmdbSearchResult>> {
        let json = self.get_json(&format!(
            "s={}&type=movie&page=1&r=json",
            urlencoding::encode(query)
        ))?;
        let mut results = parse_search(&json)?;
        if results.is_empty() {
            if let Ok(d) = parse_details(&self.get_json(&format!(
                "t={}&type=movie&r=json",
                urlencoding::encode(query)
            ))?) {
                results.push(d.into());
            }
        }
        Ok(results)
    }

    /// Search TV shows by title (OMDb `s=<query>&type=series`), with the same
    /// direct-lookup fallback.
    pub fn search_shows(&self, query: &str) -> OmdbResult<Vec<OmdbSearchResult>> {
        let json = self.get_json(&format!(
            "s={}&type=series&page=1&r=json",
            urlencoding::encode(query)
        ))?;
        let mut results = parse_search(&json)?;
        if results.is_empty() {
            if let Ok(d) = parse_details(&self.get_json(&format!(
                "t={}&type=series&r=json",
                urlencoding::encode(query)
            ))?) {
                results.push(d.into());
            }
        }
        Ok(results)
    }

    /// Fetch full movie details (full plot + Rotten Tomatoes) by IMDB id.
    pub fn get_movie(&self, imdb_id: &str) -> OmdbResult<OmdbDetails> {
        parse_details(&self.get_json(&format!(
            "i={imdb_id}&type=movie&plot=full&tomatoes=true&r=json"
        ))?)
    }

    /// Fetch full TV-show details (full plot + Rotten Tomatoes) by IMDB id.
    pub fn get_show(&self, imdb_id: &str) -> OmdbResult<OmdbDetails> {
        parse_details(&self.get_json(&format!(
            "i={imdb_id}&type=series&plot=full&tomatoes=true&r=json"
        ))?)
    }

    /// Fetch one season's episode list (title, air date, rating, episode number).
    pub fn get_show_season(&self, imdb_id: &str, season: u32) -> OmdbResult<Vec<OmdbSeasonEpisode>> {
        let json = self.get_json(&format!("i={imdb_id}&type=series&r=json&Season={season}"))?;
        parse_season(&json)
    }

    /// Fetch all seasons with their episodes (1..=totalSeasons), like the Java
    /// `getEpisodeList()`.
    pub fn get_show_episodes(&self, imdb_id: &str) -> OmdbResult<Vec<OmdbSeasonEpisode>> {
        let first = self.get_show_season(imdb_id, 1)?;
        // The series detail carries `totalSeasons`; fall back to probing.
        let total = self
            .get_show(imdb_id)
            .ok()
            .and_then(|d| d.total_seasons)
            .unwrap_or(1);
        let mut all = first;
        for n in 2..=total {
            if let Ok(season) = self.get_show_season(imdb_id, n) {
                all.extend(season);
            } else {
                break;
            }
        }
        Ok(all)
    }

    /// Scrape a movie: search by title, take the best match, fetch details and
    /// apply them.
    pub fn scrape_movie(&self, movie: &Movie) -> OmdbResult<Movie> {
        let results = self.search_movies(&movie.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&movie.title))
            .or_else(|| results.first())
            .and_then(|r| r.imdb_id.clone())
            .ok_or_else(|| OmdbError::NotFound(movie.title.clone()))?;
        let details = self.get_movie(&best)?;
        Ok(apply_details_to_movie(details, movie))
    }

    /// Scrape a TV show: search by title, fetch details and every season.
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> OmdbResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&show.title))
            .or_else(|| results.first())
            .and_then(|r| r.imdb_id.clone())
            .ok_or_else(|| OmdbError::NotFound(show.title.clone()))?;
        let details = self.get_show(&best)?;
        let mut s = apply_details_to_show(details, show);
        if let Ok(episodes) = self.get_show_episodes(&best) {
            for e in episodes {
                s.episodes.push(tmm_core::tvshow::Episode {
                    episode_number: e.episode_number,
                    season_number: e.season_number,
                    title: e.title.clone(),
                    release_date: e.release_date,
                    rating: e.rating,
                    ..Default::default()
                });
            }
            s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        }
        Ok(s)
    }
}

/// Parse an OMDb search list response.
pub fn parse_search(json: &str) -> OmdbResult<Vec<OmdbSearchResult>> {
    let v: RawSearchResponse = serde_json::from_str(json)?;
    Ok(v.search.into_iter().map(Into::into).collect())
}

/// Parse an OMDb details response (movie/series/episode).
pub fn parse_details(json: &str) -> OmdbResult<OmdbDetails> {
    let v: RawDetails = serde_json::from_str(json)?;
    Ok(v.into())
}

/// Parse one OMDb season response into its episodes.
pub fn parse_season(json: &str) -> OmdbResult<Vec<OmdbSeasonEpisode>> {
    let raw: RawSeason = serde_json::from_str(json)?;
    let season: u32 = raw.season.ok_or_else(|| OmdbError::Api(format!("no season in response: {json}")))?;
    Ok(raw
        .results
        .into_iter()
        .map(|e| OmdbSeasonEpisode {
            season_number: season,
            episode_number: parse_episode_number(&e.episode).unwrap_or_default(),
            title: e.title,
            release_date: parse_omdb_date(&e.released),
            rating: e
                .imdb_rating
                .map(|v| Rating { source: "imdb".to_string(), value: v, max_value: 10, ..Default::default() }),
        })
        .collect())
}

impl From<OmdbDetails> for OmdbSearchResult {
    fn from(d: OmdbDetails) -> Self {
        Self {
            title: d.title,
            year: d.year,
            imdb_id: d.imdb_id,
            poster: d.poster,
            r#type: d.r#type,
        }
    }
}

/// Parse an OMDb episode number ("1.01") into its episode part (1).
fn parse_episode_number(s: &str) -> Option<u32> {
    s.rsplit('.').next()?.parse().ok()
}

/// Parse an OMDb date ("15 Jul 2010" or "2010-07-15") into a UTC date, or `None`.
fn parse_omdb_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let naive = chrono::NaiveDate::parse_from_str(s, "%d %b %Y")
        .or_else(|_| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .ok()?;
    naive.and_hms_opt(0, 0, 0).map(|d| d.and_utc())
}

/// Apply OMDb details to a movie, preserving local file paths and data the
/// OMDb response doesn't carry.
pub fn apply_details_to_movie(details: OmdbDetails, movie: &Movie) -> Movie {
    let mut m = movie.clone();
    if let Some(id) = &details.imdb_id {
        if id.starts_with("tt") {
            m.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if !details.year.is_empty() {
        if let Some(y) = details.year.get(..4).and_then(|y| y.parse().ok()) {
            m.year = Some(y);
        }
    }
    if let Some(dt) = parse_omdb_date(&details.released) {
        m.release_date = Some(dt);
        if m.year.is_none() {
            m.year = Some(dt.year() as i32);
        }
    }
    if let Some(rated) = details.rated {
        m.mpaa = Some(rated);
    }
    // Runtime is reported as "148 min" — take the first number.
    if let Some(n) = details.runtime.split_whitespace().next().and_then(|w| w.parse::<u32>().ok()) {
        m.runtime = Some(n);
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if let Some(lang) = details.languages.into_iter().next() {
        m.language = Some(lang);
    }
    m.actors = details
        .actors
        .into_iter()
        .map(|name| Person { name, role: None, person_type: PersonType::Actor, ..Default::default() })
        .collect();
    m.directors = details
        .directors
        .into_iter()
        .map(|name| Person { name, role: Some("Director".into()), person_type: PersonType::Director, ..Default::default() })
        .collect();
    m.writers = details
        .writers
        .into_iter()
        .map(|name| Person { name, role: Some("Writer".into()), person_type: PersonType::Writer, ..Default::default() })
        .collect();
    // Ratings (IMDb, Metacritic, Rotten Tomatoes) — only when present.
    if let Some(v) = details.imdb_rating {
        m.ratings.push(Rating {
            source: "imdb".to_string(),
            value: v,
            votes: details.imdb_votes,
            max_value: 10,
            ..Default::default()
        });
    }
    if let Some(v) = details.metascore {
        m.ratings.push(Rating { source: "metacritic".to_string(), value: v as f32, max_value: 100, ..Default::default() });
    }
    if let Some(v) = details.tomato_meter {
        m.ratings.push(Rating {
            source: "tomatometerallcritics".to_string(),
            value: v as f32,
            votes: details.tomato_reviews,
            max_value: 100,
            ..Default::default()
        });
    }
    if let Some(v) = details.tomato_user_meter {
        m.ratings.push(Rating {
            source: "tomatometerallaudience".to_string(),
            value: v as f32,
            votes: details.tomato_user_reviews,
            max_value: 100,
            ..Default::default()
        });
    }
    // Poster
    if !details.poster.is_empty() && details.poster != "N/A" {
        m.poster_path = Some(std::path::PathBuf::from(details.poster));
    }
    m
}

/// Apply OMDb show details to a `TvShow`, preserving local data (file paths,
/// already-known episodes).
pub fn apply_details_to_show(
    details: OmdbDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    use tmm_core::tvshow::{Person, PersonType};

    let mut s = show.clone();
    if let Some(id) = &details.imdb_id {
        if id.starts_with("tt") {
            s.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if !details.year.is_empty() {
        if let Some(y) = details.year.get(..4).and_then(|y| y.parse().ok()) {
            s.year = Some(y);
        }
    }
    if let Some(rated) = details.rated {
        s.mpaa = Some(rated);
    }
    if let Some(dt) = parse_omdb_date(&details.released) {
        s.release_date = Some(dt);
    }
    if !details.plot.is_empty() {
        s.plot = Some(details.plot);
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if !details.countries.is_empty() {
        s.countries = details.countries.clone();
    }
    s.actors = details
        .actors
        .into_iter()
        .map(|name| Person { name, role: None, person_type: PersonType::Actor, ..Default::default() })
        .collect();
    // OMDb series responses have no dedicated "creator" field — use the writer(s).
    s.creators = details
        .writers
        .into_iter()
        .map(|name| Person { name, role: Some("Creator".into()), person_type: PersonType::Writer, ..Default::default() })
        .collect();
    if let Some(v) = details.imdb_rating {
        s.rating = Some(Rating {
            source: "imdb".to_string(),
            value: v,
            votes: details.imdb_votes,
            max_value: 10,
            ..Default::default()
        });
    }
    if !details.poster.is_empty() && details.poster != "N/A" {
        s.artwork_path = Some(std::path::PathBuf::from(details.poster));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIE_JSON: &str = r#"{
      "Title": "Inception",
      "Year": "2010",
      "Released": "15 Jul 2010",
      "Rated": "PG-13",
      "Runtime": "148 min",
      "Genre": "Action, Adventure, Sci-Fi",
      "Director": "Christopher Nolan",
      "Writer": "Christopher Nolan",
      "Actors": "Leonardo DiCaprio, Joseph Gordon-Levitt, Elliot Page",
      "Plot": "A thief who steals corporate secrets through dream-sharing technology.",
      "Language": "English, Japanese, French",
      "Country": "United States, United Kingdom",
      "Poster": "https://image.tmdb.org/t/p/w500/9gk7adHYEjXJskLcKBzCwiYI0eO.jpg",
      "Metascore": "74",
      "imdbRating": "8.8",
      "imdbVotes": "2,400,000",
      "imdbID": "tt1375666",
      "Type": "movie",
      "tomatoMeter": "87",
      "tomatoMeterRating": "R",
      "tomatoReviews": "294",
      "tomatoUserMeter": "92",
      "tomatoUserRating": "4.3",
      "tomatoUserReviews": "98765"
    }"#;

    const SERIES_JSON: &str = r#"{
      "Title": "Breaking Bad",
      "Year": "2008-2013",
      "Released": "20 Jan 2008",
      "Rated": "TV-MA",
      "Genre": "Crime, Drama, Thriller",
      "Director": "N/A",
      "Writer": "Vince Gilligan",
      "Actors": "Bryan Cranston, Aaron Paul, Anna Gunn",
      "Plot": "A chemistry teacher diagnosed with cancer turns to manufacturing meth.",
      "Language": "English",
      "Country": "United States",
      "Poster": "https://image.tmdb.org/t/p/w500/ggFHVNu6YYI5L9pCfOacjizyUe.jpg",
      "imdbRating": "9.5",
      "imdbVotes": "2,000,000",
      "imdbID": "tt0903747",
      "Type": "series",
      "totalSeasons": "5",
      "episodes": ["1.01", "1.02", "2.01"]
    }"#;

    #[test]
    fn apply_details_fills_movie_fields() {
        let d = parse_details(MOVIE_JSON).unwrap();
        let mut movie = Movie::new();
        movie.title = "inception".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/inception.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(m.title, "Inception");
        assert_eq!(m.year, Some(2010));
        assert_eq!(m.mpaa.as_deref(), Some("PG-13"));
        assert_eq!(m.runtime, Some(148));
        assert_eq!(m.actors.len(), 3);
        assert_eq!(m.directors.len(), 1);
        assert!(m.ratings.iter().any(|r| r.source == "imdb"));
        assert!(m.ratings.iter().any(|r| r.source == "metacritic"));
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/inception.mkv")));
    }

    #[test]
    fn apply_details_fills_show_fields() {
        let d = parse_details(SERIES_JSON).unwrap();
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "breaking bad".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Breaking Bad"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(s.title, "Breaking Bad");
        assert_eq!(s.year, Some(2008));
        assert!(s.plot.is_some());
        assert_eq!(s.creators.len(), 1);
        assert!(s.rating.as_ref().map(|r| r.source == "imdb").unwrap());
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Breaking Bad")));
    }

    #[test]
    fn parse_omdb_date_variants() {
        assert!(parse_omdb_date("15 Jul 2010").is_some());
        assert!(parse_omdb_date("2010-07-15").is_some());
        assert!(parse_omdb_date("").is_none());
        assert!(parse_omdb_date("N/A").is_none());
    }

    #[test]
    fn parse_season_episodes() {
        let eps = parse_season(entities::testdata::SEASON_JSON).unwrap();
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].season_number, 1);
        assert_eq!(eps[0].episode_number, 1);
        assert_eq!(eps[0].title, "Pilot");
        assert!(eps[0].release_date.is_some());
        assert!(eps[0].rating.as_ref().map(|r| r.source == "imdb").unwrap());
        assert_eq!(eps[1].episode_number, 2);
    }

    /// Job 16: a pasted full example URL is reduced to its `apikey` parameter.
    #[test]
    fn api_key_sanitized_from_url() {
        let s = OmdbScraper::new("https://www.omdbapi.com/?apikey=abc123&s=Inception&type=movie".into());
        assert_eq!(s.api_key(), "abc123");
        let s = OmdbScraper::new(" plain-key ".into());
        assert_eq!(s.api_key(), "plain-key");
        let s = OmdbScraper::new(String::new());
        assert_eq!(s.api_key(), "");
    }

    /// Live smoke test against omdbapi.com (needs network + a real API key).
    #[test]
    #[ignore]
    fn live_search_and_movie() {
        let key = std::env::var("OMDB_API_KEY").unwrap();
        let s = OmdbScraper::new(key);
        let results = s.search_movies("Inception").unwrap();
        assert!(!results.is_empty());
        let imdb_id = results[0].imdb_id.clone().unwrap();
        let d = s.get_movie(&imdb_id).unwrap();
        assert!(!d.title.is_empty());
    }
}
