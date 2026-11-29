//! MovieMeter.nl scraper — Dutch movies (and shows), API key.
//!
//! Mirrors the `MovieMeterMovieMetadataProvider` + `*Service` interfaces of
//! tinyMediaManager. The MovieMeter.nl API requires an `api_key` query
//! parameter on every call:
//!
//! - `GET film/?q={query}&api_key=...` → search
//! - `GET film/{id}&api_key=...` → details (by MovieMeter id)
//! - `GET film/{imdbId}&api_key=...` → details (by IMDB id)
//!
//! Parsing is split into pure functions over JSON (see [`entities`]) so it can
//! be unit-tested without network access.

use tmm_core::movie::{Movie, Person, PersonType, Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum MoviemeterError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no MovieMeter.nl match found for '{0}'")]
    NotFound(String),

    #[error("MovieMeter.nl error: {0}")]
    Api(String),
}

pub type MoviemeterResult<T> = std::result::Result<T, MoviemeterError>;

mod entities;
pub use entities::*;

/// MovieMeter.nl Scraper.
pub struct MoviemeterScraper {
    api_key: String,
    base_url: String,
}

impl MoviemeterScraper {
    /// Create a new MoviemeterScraper with the live MovieMeter.nl endpoints.
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            base_url: "https://www.moviemeter.nl/api/".to_string(),
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(api_key: String, base_url: String) -> Self {
        Self { api_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// GET a JSON body from the MovieMeter.nl API (relative path + `api_key`).
    fn get_json(&self, path: &str) -> MoviemeterResult<String> {
        let url = format!(
            "{}{}?api_key={}",
            self.base_url,
            path,
            urlencoding::encode(self.api_key.as_str())
        );
        let body = reqwest::blocking::get(&url)
            .map_err(MoviemeterError::Http)?
            .text()
            .map_err(MoviemeterError::Http)?;
        Ok(body)
    }

    /// Search movies by title.
    pub fn search_movies(&self, query: &str) -> MoviemeterResult<Vec<MMFilm>> {
        let path = format!("film/?q={}", urlencoding::encode(query));
        let json = self.get_json(&path)?;
        let films: Vec<MMFilm> = serde_json::from_str(&json)?;
        if films.is_empty() {
            return Err(MoviemeterError::NotFound(query.to_string()));
        }
        Ok(films)
    }

    /// Fetch full movie details by MovieMeter id.
    pub fn get_movie(&self, mm_id: u32) -> MoviemeterResult<MMFilm> {
        let json = self.get_json(&format!("film/{mm_id}"))?;
        let film: MMFilm = serde_json::from_str(&json)?;
        Ok(film)
    }

    /// Fetch full movie details by IMDB id.
    pub fn get_movie_by_imdb(&self, imdb_id: &str) -> MoviemeterResult<MMFilm> {
        let json = self.get_json(&format!("film/{imdb_id}"))?;
        let film: MMFilm = serde_json::from_str(&json)?;
        Ok(film)
    }

    /// Scrape a movie: search by title, take the first match, fetch details.
    pub fn scrape_movie(&self, movie: &Movie) -> MoviemeterResult<Movie> {
        let results = self.search_movies(&movie.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&movie.title))
            .cloned()
            .or_else(|| results.first().cloned())
            .ok_or_else(|| MoviemeterError::NotFound(movie.title.clone()))?;
        let film = self.get_movie(best.id)?;
        Ok(apply_details_to_movie(film, movie))
    }
}

/// Apply MovieMeter.nl details to a movie, preserving local file paths.
pub fn apply_details_to_movie(details: MMFilm, movie: &Movie) -> Movie {
    use tmm_core::movie::ArtworkKind;
    let mut m = movie.clone();
    if details.id > 0 {
        m.ids.extra.insert("moviemeter".to_string(), details.id.to_string());
    }
    if details.imdb.starts_with("tt") {
        m.ids.imdb_id = Some(details.imdb.clone());
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if !details.alternative_title.is_empty() {
        m.original_title = Some(details.alternative_title);
    }
    if details.year > 0 {
        m.year = Some(details.year);
    }
    if details.duration > 0 {
        m.runtime = Some(details.duration);
    }
    if !details.plot.is_empty() {
        m.plot = Some(details.plot);
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if !details.countries.is_empty() {
        m.countries = details.countries;
    }
    if details.average > 0.0 {
        m.ratings.push(Rating {
            source: "moviemeter".to_string(),
            value: details.average,
            votes: Some(details.votes_count),
            max_value: 10,
            ..Default::default()
        });
    }
    m.actors = details
        .actors
        .into_iter()
        .map(|a| Person { name: a.name, role: None, person_type: PersonType::Actor, ..Default::default() })
        .collect();
    m.directors = details
        .directors
        .into_iter()
        .map(|d| Person { name: d.name, role: Some("Regie".into()), person_type: PersonType::Director, ..Default::default() })
        .collect();
    // Poster (largest available).
    let best_poster = details.posters.best();
    if !best_poster.is_empty() {
        m.poster_path = Some(std::path::PathBuf::from(best_poster.clone()));
        m.artwork.push(tmm_core::movie::Artwork { kind: ArtworkKind::Poster, url: best_poster });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_movie_fields() {
        let films: Vec<MMFilm> = serde_json::from_str(entities::testdata::SEARCH_JSON).unwrap();
        let d = films.into_iter().next().unwrap();
        let mut movie = Movie::new();
        movie.title = "inception".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/inception.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.extra.get("moviemeter").map(String::as_str), Some("1234"));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(m.title, "Inception");
        assert_eq!(m.year, Some(2010));
        assert_eq!(m.runtime, Some(148));
        assert!(m.plot.is_some());
        assert!(!m.genres.is_empty());
        assert!(!m.countries.is_empty());
        assert!(m.ratings.iter().any(|r| r.source == "moviemeter" && (r.value - 7.8_f32).abs() < 0.001));
        assert_eq!(m.actors.len(), 2);
        assert_eq!(m.actors[0].name, "Leonardo DiCaprio");
        assert_eq!(m.directors.len(), 1);
        assert!(m.poster_path.as_deref().map(std::path::Path::new).is_some());
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/inception.mkv")));
    }

    /// Live smoke test against moviemeter.nl (needs API key + network).
    #[test]
    #[ignore]
    fn live_search_and_movie() {
        let key = std::env::var("MOVIEMETER_API_KEY").unwrap();
        let s = MoviemeterScraper::new(key);
        let results = s.search_movies("Inception").unwrap();
        assert!(!results.is_empty());
        let d = s.get_movie(results[0].id).unwrap();
        assert!(!d.title.is_empty());
    }
}
