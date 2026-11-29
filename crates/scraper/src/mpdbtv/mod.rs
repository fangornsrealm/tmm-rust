//! MPDb.tv scraper — French movie database (requires API credentials).
//!
//! Mirrors the `MpdbMovieMetadataProvider` + `MpdbService` of tinyMediaManager.
//! The MPDb.tv API requires three credentials — an `apikey`, a `username` and a
//! `subscriptionkey` — which are part of every request URL:
//!
//! - `search/{apikey}/{username}/{subscriptionkey}/movies/{searchstring}`
//! - `movies/{apikey}/{username}/{subscriptionkey}/{id}`
//!
//! Parsing is split into pure functions over JSON (see [`entities`]) so it can
//! be unit-tested without network access.

use tmm_core::movie::{Movie, Person, PersonType, Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum MpdbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no MPDb.tv match found for '{0}'")]
    NotFound(String),

    #[error("MPDb.tv error: {0}")]
    Api(String),
}

pub type MpdbResult<T> = std::result::Result<T, MpdbError>;

mod entities;
pub use entities::*;

/// MPDb.tv Scraper (French movies; requires apikey/username/subscriptionkey).
pub struct MpdbScraper {
    api_key: String,
    username: String,
    subscription_key: String,
    base_url: String,
}

impl MpdbScraper {
    /// Create a new MpdbScraper with the live MPDb.tv endpoints.
    pub fn new(api_key: String, username: String, subscription_key: String) -> Self {
        Self {
            api_key,
            username,
            subscription_key,
            base_url: "http://mpdb.tv/api/v1/".to_string(),
        }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(
        api_key: String,
        username: String,
        subscription_key: String,
        base_url: String,
    ) -> Self {
        Self { api_key, username, subscription_key, base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// GET a JSON body from the MPDb.tv API (relative path appended to the base).
    fn get_json(&self, path: &str) -> MpdbResult<String> {
        let url = format!("{}{}", self.base_url, path);
        let body = reqwest::blocking::get(&url)
            .map_err(MpdbError::Http)?
            .text()
            .map_err(MpdbError::Http)?;
        Ok(body)
    }

    /// Search movies by title.
    pub fn search_movies(&self, query: &str) -> MpdbResult<Vec<MpdbSearchResult>> {
        let path = format!(
            "search/{}/{}/{}/movies/{}?_format=json",
            urlencoding::encode(self.api_key.as_str()),
            urlencoding::encode(self.username.as_str()),
            urlencoding::encode(self.subscription_key.as_str()),
            urlencoding::encode(query)
        );
        let json = self.get_json(&path)?;
        let v: Vec<MpdbSearchResult> = serde_json::from_str(&json)?;
        if v.is_empty() {
            return Err(MpdbError::NotFound(query.to_string()));
        }
        Ok(v)
    }

    /// Fetch full movie details by MPDb.tv id.
    pub fn get_movie(&self, mpdb_id: &str) -> MpdbResult<MpdbMovieDetails> {
        let path = format!(
            "movies/{}/{}/{}/{}?_format=json",
            urlencoding::encode(self.api_key.as_str()),
            urlencoding::encode(self.username.as_str()),
            urlencoding::encode(self.subscription_key.as_str()),
            urlencoding::encode(mpdb_id)
        );
        let json = self.get_json(&path)?;
        let raw: entities::RawMovie = serde_json::from_str(&json)?;
        Ok(raw.into())
    }

    /// Scrape a movie: search by title, take the first match, fetch details.
    pub fn scrape_movie(&self, movie: &Movie) -> MpdbResult<Movie> {
        let results = self.search_movies(&movie.title)?;
        let best = results
            .iter()
            .find(|r| r.title.eq_ignore_ascii_case(&movie.title))
            .cloned()
            .or_else(|| results.first().cloned())
            .ok_or_else(|| MpdbError::NotFound(movie.title.clone()))?;
        let details = self.get_movie(&best.id)?;
        Ok(apply_details_to_movie(details, movie))
    }
}

/// Apply MPDb.tv details to a movie, preserving local file paths.
pub fn apply_details_to_movie(details: MpdbMovieDetails, movie: &Movie) -> Movie {
    use tmm_core::movie::ArtworkKind;
    let mut m = movie.clone();
    if !details.id.is_empty() {
        m.ids.extra.insert("mpdbtv".to_string(), details.id.clone());
    }
    if let Some(id) = &details.id_imdb {
        if id.starts_with("tt") {
            m.ids.imdb_id = Some(id.clone());
        }
    }
    if let Some(id) = details.id_tmdb {
        m.ids.tmdb_id = Some(id as i64);
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if !details.original_title.is_empty() {
        m.original_title = Some(details.original_title);
    }
    if !details.tagline.is_empty() {
        m.tagline = Some(details.tagline);
    }
    if !details.plot.is_empty() {
        m.plot = Some(details.plot);
    }
    if let Some(y) = details.year {
        m.year = Some(y as i32);
    }
    if let Some(rt) = details.runtime {
        m.runtime = Some(rt);
    }
    if let Some(cert) = details.certifications.into_iter().next() {
        if !cert.is_empty() {
            m.mpaa = Some(cert);
        }
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if let Some(studio) = details.studios.into_iter().next() {
        if !studio.is_empty() {
            m.studio = Some(studio);
        }
    }
    if !details.countries.is_empty() {
        m.countries = details.countries;
    }
    if let Some(r) = details.rating {
        m.ratings.push(Rating {
            source: "mpdbtv".to_string(),
            value: r,
            votes: details.rating_votes,
            max_value: 10,
            ..Default::default()
        });
    }
    m.actors = details
        .actors
        .into_iter()
        .map(|p| Person { name: p.name, role: if p.role.is_empty() { None } else { Some(p.role) }, person_type: PersonType::Actor, ..Default::default() })
        .collect();
    m.directors = details
        .directors
        .into_iter()
        .map(|p| Person { name: p.name, role: if p.role.is_empty() { None } else { Some(p.role) }, person_type: PersonType::Director, ..Default::default() })
        .collect();
    // Poster
    if let Some(u) = &details.poster {
        if !u.is_empty() {
            m.poster_path = Some(std::path::PathBuf::from(u.clone()));
            m.artwork.push(tmm_core::movie::Artwork { kind: ArtworkKind::Poster, url: u.clone() });
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_details_fills_movie_fields() {
        let raw: entities::RawMovie = serde_json::from_str(entities::tests::MOVIE_JSON).unwrap();
        let d: MpdbMovieDetails = raw.into();
        let mut movie = Movie::new();
        movie.title = "amelie".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/amelie.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.extra.get("mpdbtv").map(String::as_str), Some("1001"));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt0211915"));
        assert_eq!(m.ids.tmdb_id, Some(36446));
        assert_eq!(m.title, "Le Fabuleux Destin d'Amélie Poulain");
        assert_eq!(m.original_title.as_deref(), Some("Amélie"));
        assert!(m.tagline.is_some());
        assert!(m.plot.is_some());
        assert_eq!(m.year, Some(2001));
        assert_eq!(m.runtime, Some(122));
        assert!(m.mpaa.as_deref().is_some());
        assert!(!m.genres.is_empty());
        assert!(m.studio.is_some());
        assert!(!m.countries.is_empty());
        assert!(m.ratings.iter().any(|r| r.source == "mpdbtv" && (r.value - 8.3_f32).abs() < 0.001));
        assert_eq!(m.actors.len(), 2);
        assert_eq!(m.actors[0].name, "Audrey Tautou");
        assert_eq!(m.directors.len(), 1);
        assert!(m.poster_path.as_deref().map(std::path::Path::new).is_some());
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/amelie.mkv")));
    }

    /// Live smoke test against mpdb.tv (needs credentials + network).
    #[test]
    #[ignore]
    fn live_search_and_movie() {
        let key = std::env::var("MPDB_API_KEY").unwrap();
        let user = std::env::var("MPDB_USERNAME").unwrap();
        let sub = std::env::var("MPDB_SUBSCRIPTION_KEY").unwrap();
        let s = MpdbScraper::new(key, user, sub);
        let results = s.search_movies("Amelie").unwrap();
        assert!(!results.is_empty());
        let d = s.get_movie(&results[0].id).unwrap();
        assert!(!d.title.is_empty());
    }
}
