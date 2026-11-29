//! Trakt scraper - search and movie/show details via the Trakt v2 API.
//!
//! Mirrors the `TraktMovieMetadataProvider` / `TraktTvShowMetadataProvider`
//! flow of tinyMediaManager:
//! - `GET /search/movie?query=...&extended=full` / `/search/show` for search
//! - `GET /movies/{id}?extended=full` + `/movies/{id}/people` for details
//! - `GET /shows/{id}?extended=full` + `/shows/{id}/people` +
//!   `/seasons/{id}?extended=full,episodes` for shows
//!
//! Only the public (no-OAuth) endpoints are used — Trakt requires the API
//! `client_id` in the `trakt-api-key` header, exactly like the Java client.
//!
//! Parsing is split out into pure functions over JSON strings so it can be
//! unit-tested without network access.

use tmm_core::movie::{Movie, Person, PersonType, Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TraktError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no Trakt match found for '{0}'")]
    NotFound(String),

    #[error("Trakt error: {0}")]
    Api(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type TraktResult<T> = std::result::Result<T, TraktError>;

mod entities;
pub use entities::*;

/// Trakt Scraper.
pub struct TraktScraper {
    api_key: String,
    base_url: String,
}

impl TraktScraper {
    /// Create a new TraktScraper with the live Trakt v2 API endpoints.
    ///
    /// `api_key` is a Trakt application client-id (public, no OAuth needed
    /// for the read-only endpoints used here).
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            base_url: "https://api.trakt.tv".to_string(),
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// Perform a raw GET against the Trakt API and return the body as text.
    fn get(&self, path: &str) -> TraktResult<String> {
        let url = format!("{}{}", self.base_url, path);
        let body = reqwest::blocking::Client::new()
            .get(&url)
            .header("trakt-api-version", "2")
            .header("trakt-api-key", self.api_key.as_str())
            .header("User-Agent", "tinyMediaManager (rust)")
            .send()
            .map_err(TraktError::Http)?;
        let status = body.status();
        if !status.is_success() {
            return Err(TraktError::Api(format!("request failed: HTTP {status}")));
        }
        body.text().map_err(TraktError::Http)
    }

    /// Search movies by title (Trakt `/search/movie?extended=full`).
    pub fn search_movies(&self, query: &str) -> TraktResult<Vec<TraktSearchResult>> {
        let path = format!(
            "/search/movie?query={}&extended=full&page=1&limit=25",
            urlencoding::encode(query)
        );
        parse_search(&self.get(&path)?)
    }

    /// Search TV shows by title (Trakt `/search/show?extended=full`).
    pub fn search_shows(&self, query: &str) -> TraktResult<Vec<TraktSearchResult>> {
        let path = format!(
            "/search/show?query={}&extended=full&page=1&limit=25",
            urlencoding::encode(query)
        );
        parse_search(&self.get(&path)?)
    }

    /// Fetch full movie details (`/movies/{id}` + `/movies/{id}/people`).
    ///
    /// `id` may be a Trakt id or an IMDB id (Trakt accepts both).
    pub fn get_movie(&self, id: &str) -> TraktResult<TraktMovieDetails> {
        let mut details = parse_movie(&self.get(&format!("/movies/{id}?extended=full"))?)?;
        if let Ok(credits) = self.get(&format!("/movies/{id}/people")) {
            let (cast, crew) = parse_people(&credits)?;
            details.cast = cast;
            details.crew = crew;
        }
        Ok(details)
    }

    /// Fetch full TV-show details (`/shows/{id}` + `/shows/{id}/people`).
    ///
    /// `id` may be a Trakt id, an IMDB id, or a TVDB id (Trakt accepts all).
    pub fn get_show(&self, id: &str) -> TraktResult<TraktShowDetails> {
        let mut details = parse_show(&self.get(&format!("/shows/{id}?extended=full"))?)?;
        if let Ok(credits) = self.get(&format!("/shows/{id}/people")) {
            let (cast, crew) = parse_people(&credits)?;
            details.cast = cast;
            details.crew = crew;
        }
        Ok(details)
    }

    /// Fetch all seasons with their episodes (`/seasons/{id}?extended=full,episodes`).
    pub fn get_show_seasons(&self, id: &str) -> TraktResult<Vec<TraktSeason>> {
        let json = self.get(&format!("/seasons/{id}?extended=full,episodes"))?;
        parse_seasons(&json)
    }

    /// Fetch the Trakt rating (and vote count) for a movie, mirroring the
    /// Java `getRatings()` (value 0-10 scale, source "trakt").
    pub fn get_movie_ratings(&self, id: &str) -> TraktResult<Option<Rating>> {
        let details = parse_movie(&self.get(&format!("/movies/{id}?extended=full"))?)?;
        Ok(rating_from(details.rating, details.votes))
    }

    /// Fetch the Trakt rating (and vote count) for a show.
    pub fn get_show_ratings(&self, id: &str) -> TraktResult<Option<Rating>> {
        let details = parse_show(&self.get(&format!("/shows/{id}?extended=full"))?)?;
        Ok(rating_from(details.rating, details.votes))
    }

    // ------------------------------------------------------------- scraping

    /// Scrape a movie: search by title, take the best match, fetch details
    /// (including people), and apply them to the local movie.
    pub fn scrape_movie(&self, movie: &Movie) -> TraktResult<Movie> {
        let results = self.search_movies(&movie.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&movie.title))
            .or_else(|| results.first())
            .ok_or_else(|| TraktError::NotFound(movie.title.clone()))?;
        let id = best
            .trakt_id
            .map(|i| i.to_string())
            .or_else(|| best.imdb_id.clone())
            .ok_or_else(|| TraktError::NotFound(movie.title.clone()))?;
        let details = self.get_movie(&id)?;
        Ok(apply_details_to_movie(details, movie))
    }

    /// Scrape a TV show: search by title, take the best match, fetch details
    /// and every season, and apply them (keeping local data such as file paths).
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> TraktResult<tmm_core::tvshow::TvShow> {
        let results = self.search_shows(&show.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&show.title))
            .or_else(|| results.first())
            .ok_or_else(|| TraktError::NotFound(show.title.clone()))?;
        let id = best
            .trakt_id
            .map(|i| i.to_string())
            .or_else(|| best.imdb_id.clone())
            .ok_or_else(|| TraktError::NotFound(show.title.clone()))?;

        let details = self.get_show(&id)?;
        let mut s = apply_details_to_show(details, show);

        // Fetch seasons/episodes (skip season 0 = specials, like tinyMediaManager).
        if let Ok(seasons) = self.get_show_seasons(&id) {
            let count = (s.seasons.len() as u32).max(seasons.len() as u32).max(1);
            for n in 1..=count {
                if s.seasons.iter().any(|se| se.season_number == n) {
                    continue;
                }
                if let Some(season) = seasons.iter().find(|se| se.season_number == n) {
                    if season.episodes.is_empty() {
                        continue;
                    }
                    for e in &season.episodes {
                        let ep = tmm_core::tvshow::Episode {
                            episode_number: e.episode_number,
                            season_number: season.season_number,
                            title: e.title.clone(),
                            plot: if e.overview.is_empty() { None } else { Some(e.overview.clone()) },
                            release_date: parse_iso_date(&e.aired),
                            ..Default::default()
                        };
                        s.episodes.push(ep);
                    }
                    let mut entry = tmm_core::tvshow::Season::new(season.season_number);
                    entry.episode_count = season.episode_count;
                    s.seasons.push(entry);
                }
            }
            s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        }
        Ok(s)
    }
}

/// Convert a Trakt rating (0-10) + vote count into a `tmm_core` rating, or
/// `None` when Trakt reports no rating (mirrors the Java `getRatings`).
fn rating_from(value: Option<f32>, votes: Option<u64>) -> Option<Rating> {
    let (value, votes) = value.zip(votes)?;
    Some(Rating {
        source: "trakt".to_string(),
        value: (value * 10.0).round() / 10.0, // round to 1 decimal, like the Java provider
        votes: Some(votes as u32),
        max_value: 10,
        ..Default::default()
    })
}

/// Parse a Trakt `/search/movie` or `/search/show` response.
pub fn parse_search(json: &str) -> TraktResult<Vec<TraktSearchResult>> {
    let entries: Vec<RawSearchEntry> = serde_json::from_str(json)?;
    Ok(entries.into_iter().map(Into::into).collect())
}

/// Parse a Trakt `/movies/{id}?extended=full` response.
pub fn parse_movie(json: &str) -> TraktResult<TraktMovieDetails> {
    let v: RawMovieFull = serde_json::from_str(json)?;
    Ok(v.into())
}

/// Parse a Trakt `/shows/{id}?extended=full` response.
pub fn parse_show(json: &str) -> TraktResult<TraktShowDetails> {
    let v: RawShowFull = serde_json::from_str(json)?;
    Ok(v.into())
}

/// Parse a Trakt `/movies/{id}/people` or `/shows/{id}/people` response
/// into (cast, crew) pairs.
pub fn parse_people(json: &str) -> TraktResult<(Vec<TraktCastMember>, Vec<TraktCrewMember>)> {
    let credits: RawCredits = serde_json::from_str(json)?;
    Ok(credits.into())
}

/// Parse a Trakt `/seasons/{id}?extended=full,episodes` response.
pub fn parse_seasons(json: &str) -> TraktResult<Vec<TraktSeason>> {
    let raw: Vec<RawSeason> = serde_json::from_str(json)?;
    Ok(raw.into_iter().map(Into::into).collect())
}

/// Apply Trakt movie details to a movie, preserving local file paths and
/// existing data the Trakt response doesn't carry (Trakt has no artwork,
/// trailers or studio list).
pub fn apply_details_to_movie(details: TraktMovieDetails, movie: &Movie) -> Movie {
    let mut m = movie.clone();
    if let Some(id) = details.trakt_id {
        m.ids.extra.insert("trakt".to_string(), id.to_string());
    }
    if let Some(id) = details.tmdb_id {
        m.ids.tmdb_id = Some(id as i64);
    }
    if let Some(id) = &details.imdb_id {
        if !id.is_empty() {
            m.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if !details.tagline.is_empty() {
        m.tagline = Some(details.tagline);
    }
    if !details.overview.is_empty() {
        m.plot = Some(details.overview);
    }
    if let Some(y) = details.year {
        m.year = Some(y);
    }
    if let Some(rt) = details.runtime {
        m.runtime = Some(rt);
    }
    if let Some(cert) = details.certification.filter(|c| !c.is_empty()) {
        m.mpaa = Some(cert);
    }
    if let Some(dt) = parse_iso_date(&details.released) {
        m.release_date = Some(dt);
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if let Some(r) = rating_from(details.rating, details.votes) {
        m.ratings.push(r);
    }
    m.actors = details
        .cast
        .into_iter()
        .map(|c| Person {
            name: c.name,
            role: Some(c.role),
            person_type: PersonType::Actor,
            ..Default::default()
        })
        .collect();
    m.directors = details
        .crew
        .into_iter()
        .filter(|c| c.job.eq_ignore_ascii_case("Director"))
        .map(|c| Person { name: c.name, role: Some(c.job), person_type: PersonType::Director, ..Default::default() })
        .collect();
    // Trakt has no trailers — leave the existing list untouched.
    m
}

/// Apply Trakt show details to a `TvShow`, preserving local data (file paths,
/// already-known episodes).
pub fn apply_details_to_show(
    details: TraktShowDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    use tmm_core::tvshow::{Person, PersonType};

    let mut s = show.clone();
    if let Some(id) = details.trakt_id {
        s.ids.extra.insert("trakt".to_string(), id.to_string());
    }
    if let Some(id) = details.tmdb_id {
        s.ids.tmdb_id = Some(id as i64);
    }
    if let Some(id) = details.tvdb_id {
        s.ids.tvdb_id = Some(id as i64);
    }
    if let Some(id) = &details.imdb_id {
        if !id.is_empty() {
            s.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if !details.overview.is_empty() {
        s.plot = Some(details.overview);
    }
    if let Some(y) = details.year {
        s.year = Some(y);
    }
    if let Some(cert) = details.certification.filter(|c| !c.is_empty()) {
        s.mpaa = Some(cert);
    }
    if let Some(dt) = parse_iso_date(&details.first_aired) {
        s.release_date = Some(dt);
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if let Some(network) = &details.network {
        if !network.is_empty() {
            s.studio = Some(network.clone());
        }
    }
    if let Some(r) = rating_from(details.rating, details.votes) {
        s.rating = Some(r);
    }
    s.actors = details
        .cast
        .into_iter()
        .map(|c| Person {
            name: c.name,
            role: Some(c.role),
            person_type: PersonType::Actor,
            ..Default::default()
        })
        .collect();
    s.crew = details
        .crew
        .into_iter()
        .map(|c| Person { name: c.name, role: Some(c.job), person_type: PersonType::Crew, ..Default::default() })
        .collect();
    s
}

/// Parse an ISO date from Trakt ("2010-07-15"), or `None`.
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

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"[
      {
        "trakt": 154325,
        "movie": {
          "title": "Inception",
          "year": 2010,
          "overview": "A thief who steals corporate secrets through dream-sharing technology.",
          "ids": { "trakt": 154325, "tmdb": 27205, "imdb": "tt1375666" }
        }
      },
      {
        "trakt": 999,
        "movie": {
          "title": "Inception Unrated",
          "year": 2010,
          "overview": "",
          "ids": { "trakt": 999 }
        }
      }
    ]"#;

    const SHOW_SEARCH_JSON: &str = r#"[
      {
        "trakt": 10814,
        "show": {
          "title": "Breaking Bad",
          "year": 2008,
          "overview": "A chemistry teacher turns to manufacturing meth.",
          "ids": { "trakt": 10814, "tmdb": 1399, "tvdb": 81189, "imdb": "tt0903747" }
        }
      }
    ]"#;

    const MOVIE_JSON: &str = r#"{
      "title": "Inception",
      "year": 2010,
      "tagline": "Your mind is the scene of the crime.",
      "overview": "A thief who steals corporate secrets through dream-sharing technology.",
      "released": "2010-07-15",
      "runtime": 148,
      "genres": ["Action", "Science Fiction"],
      "rating": 8.5,
      "votes": 12000,
      "certification": "PG-13",
      "ids": { "trakt": 154325, "tmdb": 27205, "imdb": "tt1375666" }
    }"#;

    const PEOPLE_JSON: &str = r#"{
      "cast": [
        { "person": { "name": "Leonardo DiCaprio" }, "characters": ["Dom Cobb"] },
        { "person": { "name": "Joseph Gordon-Levitt" }, "characters": ["Arthur"] }
      ],
      "crew": {
        "directing": [ { "person": { "name": "Christopher Nolan" }, "job": "Director" } ],
        "writing": [ { "person": { "name": "Christopher Nolan" }, "job": "Writer" } ],
        "production": [ { "person": { "name": "Emma Thomas" }, "job": "Producer" } ],
        "sound": [ { "person": { "name": "Hans Zimmer" }, "job": "Composer" } ],
        "camera": []
      }
    }"#;

    const SHOW_JSON: &str = r#"{
      "title": "Breaking Bad",
      "year": 2008,
      "overview": "A chemistry teacher diagnosed with cancer turns to manufacturing methamphetamine.",
      "first_aired": "2008-01-20",
      "runtime": 47,
      "status": "ended",
      "country": "United States of America",
      "network": "AMC",
      "genres": ["Crime", "Drama"],
      "rating": 9.0,
      "votes": 30000,
      "certification": "TV-MA",
      "ids": { "trakt": 10814, "tmdb": 1399, "tvdb": 81189, "imdb": "tt0903747" }
    }"#;

    const SEASONS_JSON: &str = r#"[
      {
        "number": 1,
        "episodes": [
          { "number": 1, "title": "Pilot", "overview": "A chemistry teacher is diagnosed with cancer.", "aired": "2008-01-20", "runtime": 59 },
          { "number": 2, "title": "Cat's in the Bag...", "overview": "", "aired": "2008-01-25", "runtime": 50 }
        ]
      },
      {
        "number": 2,
        "episodes": [
          { "number": 1, "title": "Seven Thirty-Seven", "overview": "Walt's cancer comes back.", "aired": "2009-03-08", "runtime": 47 }
        ]
      }
    ]"#;

    #[test]
    fn parse_movie_search_results() {
        let r = parse_search(SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].title, "Inception");
        assert_eq!(r[0].year, Some(2010));
        assert_eq!(r[0].trakt_id, Some(154325));
        assert_eq!(r[0].tmdb_id, Some(27205));
        assert_eq!(r[0].imdb_id.as_deref(), Some("tt1375666"));
        // Entry without tmdb/imdb ids.
        assert_eq!(r[1].tmdb_id, None);
        assert_eq!(r[1].imdb_id, None);
    }

    #[test]
    fn parse_show_search_results() {
        let r = parse_search(SHOW_SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "Breaking Bad");
        assert_eq!(r[0].year, Some(2008));
        assert_eq!(r[0].trakt_id, Some(10814));

    }

    #[test]
    fn parse_movie_details() {
        let d = parse_movie(MOVIE_JSON).unwrap();
        assert_eq!(d.title, "Inception");
        assert_eq!(d.trakt_id, Some(154325));
        assert_eq!(d.tmdb_id, Some(27205));
        assert_eq!(d.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(d.year, Some(2010));
        assert_eq!(d.runtime, Some(148));
        assert_eq!(d.genres, vec!["Action".to_string(), "Science Fiction".to_string()]);
        assert_eq!(d.certification.as_deref(), Some("PG-13"));
        assert_eq!(d.released, "2010-07-15");
        assert_eq!(d.rating, Some(8.5));
        assert_eq!(d.votes, Some(12000));
    }

    #[test]
    fn parse_people_cast_and_crew() {
        let (cast, crew) = parse_people(PEOPLE_JSON).unwrap();
        assert_eq!(cast.len(), 2);
        assert_eq!(cast[0].name, "Leonardo DiCaprio");
        assert_eq!(cast[0].role, "Dom Cobb");
        assert_eq!(crew.len(), 4);
        assert!(crew.iter().any(|c| c.name == "Christopher Nolan" && c.job == "Director"));
        assert!(crew.iter().any(|c| c.name == "Emma Thomas" && c.job == "Producer"));
        assert!(crew.iter().any(|c| c.name == "Hans Zimmer" && c.job == "Composer"));
    }

    #[test]
    fn parse_show_details() {
        let d = parse_show(SHOW_JSON).unwrap();
        assert_eq!(d.title, "Breaking Bad");
        assert_eq!(d.trakt_id, Some(10814));
        assert_eq!(d.tmdb_id, Some(1399));
        assert_eq!(d.tvdb_id, Some(81189));
        assert_eq!(d.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(d.year, Some(2008));
        assert_eq!(d.runtime, Some(47));
        assert_eq!(d.status.as_deref(), Some("ended"));
        assert_eq!(d.network.as_deref(), Some("AMC"));
        assert_eq!(d.genres, vec!["Crime".to_string(), "Drama".to_string()]);
        assert_eq!(d.rating, Some(9.0));
        assert_eq!(d.votes, Some(30000));
    }

    #[test]
    fn parse_seasons_response() {
        let seasons = super::parse_seasons(SEASONS_JSON).unwrap();
        assert_eq!(seasons.len(), 2);
        assert_eq!(seasons[0].season_number, 1);
        assert_eq!(seasons[0].episode_count, 2);
        assert_eq!(seasons[0].episodes[0].title, "Pilot");
        assert_eq!(seasons[0].episodes[0].aired, "2008-01-20");
        assert_eq!(seasons[1].episode_count, 1);
    }

    #[test]
    fn apply_details_fills_movie_fields() {
        let d = parse_movie(MOVIE_JSON).unwrap();
        let mut movie = Movie::new();
        movie.title = "inception".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/inception.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.extra.get("trakt").map(String::as_str), Some("154325"));
        assert_eq!(m.ids.tmdb_id, Some(27205));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(m.title, "Inception");
        assert_eq!(m.year, Some(2010));
        assert_eq!(m.runtime, Some(148));
        assert_eq!(m.mpaa.as_deref(), Some("PG-13"));
        assert!(m.release_date.is_some());
        assert_eq!(m.genres, vec!["Action".to_string(), "Science Fiction".to_string()]);
        assert!(m.ratings.iter().any(|r| r.source == "trakt" && (r.value - 8.5_f32).abs() < 0.001));
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/inception.mkv")));
    }

    #[test]
    fn apply_details_with_people_fills_actors_and_directors() {
        let mut d = parse_movie(MOVIE_JSON).unwrap();
        let (cast, crew) = parse_people(PEOPLE_JSON).unwrap();
        d.cast = cast;
        d.crew = crew;

        let movie = Movie::new();
        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.actors.len(), 2);
        assert_eq!(m.actors[0].name, "Leonardo DiCaprio");
        assert_eq!(m.actors[0].role.as_deref(), Some("Dom Cobb"));
        assert_eq!(m.directors.len(), 1);
        assert_eq!(m.directors[0].name, "Christopher Nolan");
    }

    #[test]
    fn apply_details_fills_show_fields() {
        let d = parse_show(SHOW_JSON).unwrap();
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "breaking bad".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Breaking Bad"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.extra.get("trakt").map(String::as_str), Some("10814"));
        assert_eq!(s.ids.tmdb_id, Some(1399));
        assert_eq!(s.ids.tvdb_id, Some(81189));
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(s.title, "Breaking Bad");
        assert_eq!(s.year, Some(2008));
        assert_eq!(s.mpaa.as_deref(), Some("TV-MA"));
        assert!(s.release_date.is_some());
        assert_eq!(s.studio.as_deref(), Some("AMC"));
        assert!(s.rating.as_ref().map(|r| r.source == "trakt").unwrap());
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Breaking Bad")));
    }

    #[test]
    fn rating_from_details_rounds_and_sets_max() {
        let d = parse_movie(MOVIE_JSON).unwrap();
        let r = rating_from(d.rating, d.votes).unwrap();
        assert_eq!(r.source, "trakt");
        assert!((r.value - 8.5_f32).abs() < 0.001);
        assert_eq!(r.votes, Some(12000));
        assert_eq!(r.max_value, 10);
        // No rating, no votes => no rating at all (Java NothingFound path).
        let empty = TraktMovieDetails::default();
        assert!(rating_from(empty.rating, empty.votes).is_none());
    }

    /// Live smoke test against api.trakt.tv (needs network + a real client id).
    #[test]
    #[ignore]
    fn live_search_and_movie() {
        let key = std::env::var("TRAKT_API_KEY").unwrap();
        let s = TraktScraper::new(key);
        let results = s.search_movies("Inception").unwrap();
        assert!(!results.is_empty());
        let id = results[0].trakt_id.map(|i| i.to_string()).unwrap();
        let d = s.get_movie(&id).unwrap();
        assert!(!d.title.is_empty());
    }
}
