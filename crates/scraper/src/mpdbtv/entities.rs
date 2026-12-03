//! MPDb.tv API response entities and normalized result types.
//!
//! MPDb.tv is a French movie database. Its API (mirrored from the Java
//! `MpdbService` interface) requires three path credentials — `apikey`,
//! `username`, `subscriptionkey` — for every call:
//!
//! - `GET search/{apikey}/{username}/{subscriptionkey}/movies/{searchstring}?language=&saga=false&_format=json`
//! - `GET movies/{apikey}/{username}/{subscriptionkey}/{id}?language=&typeId=&_format=json`
//!
//! Field names are taken straight from the Java `@SerializedName` annotations.

use serde::Deserialize;

/// A search result from MPDb.tv `search/.../movies/{query}`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MpdbSearchResult {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: u32,
    #[serde(default)]
    pub id_allocine: String,
    #[serde(default)]
    pub id_imdb: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, rename = "posterUrl")]
    pub poster_url: String,
}

/// A normalized MPDb.tv movie (search result + full detail fields).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MpdbMovieDetails {
    pub id: String,
    pub title: String,
    pub original_title: String,
    pub tagline: String,
    pub plot: String,
    /// Runtime in minutes.
    pub runtime: Option<u32>,
    pub rating: Option<f32>,
    pub rating_votes: Option<u32>,
    pub year: Option<u32>,
    pub first_release_year: Option<u32>,
    pub id_imdb: Option<String>,
    pub id_tmdb: Option<u64>,
    pub id_allocine: Option<String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub countries: Vec<String>,
    pub certifications: Vec<String>,
    pub directors: Vec<MpdbPerson>,
    pub producers: Vec<MpdbPerson>,
    pub actors: Vec<MpdbPerson>,
    pub poster: Option<String>,
}

/// A named person (actor, director, producer).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct MpdbPerson {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub language_id: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize)]
pub(crate) struct RawGenre {
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct RawStudio {
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct RawPerson {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default, rename = "languageId")]
    pub language_id: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
}

impl From<RawPerson> for MpdbPerson {
    fn from(v: RawPerson) -> Self {
        Self { id: v.id.unwrap_or(0), name: v.name, role: v.role, language_id: v.language_id, thumb: v.thumb }
    }
}

#[derive(Deserialize)]
pub(crate) struct RawRelease {
    #[serde(default, rename = "countryName")]
    pub country_name: Option<String>,
    #[serde(default)]
    pub year: u32,
    #[serde(default)]
    pub certification: String,
}

#[derive(Deserialize)]
pub(crate) struct RawPoster {
    #[serde(default)]
    pub original: String,
    #[serde(default)]
    pub preview: String,
}

/// The full MPDb.tv movie detail object.
#[derive(Deserialize)]
pub(crate) struct RawMovie {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default, rename = "runtime")]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default, rename = "rating_votes")]
    pub rating_votes: Option<u32>,
    #[serde(default, rename = "id_allocine")]
    pub id_allocine: Option<String>,
    #[serde(default, rename = "id_imdb")]
    pub id_imdb: Option<String>,
    #[serde(default, rename = "id_tmdb")]
    pub id_tmdb: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub plot: String,
    #[serde(default, rename = "firstRelease")]
    pub first_release: Option<u32>,
    #[serde(default)]
    pub releases: Vec<RawRelease>,
    #[serde(default)]
    pub genres: Vec<RawGenre>,
    #[serde(default)]
    pub studios: Vec<RawStudio>,
    #[serde(default)]
    pub directors: Vec<RawPerson>,
    #[serde(default)]
    pub producers: Vec<RawPerson>,
    #[serde(default)]
    pub actors: Vec<RawPerson>,
    #[serde(default)]
    pub posters: Vec<RawPoster>,
}

impl From<RawMovie> for MpdbMovieDetails {
    fn from(v: RawMovie) -> Self {
        let mut certifications: Vec<String> = Vec::new();
        let mut countries: Vec<String> = Vec::new();
        for r in &v.releases {
            if let Some(c) = &r.country_name {
                if !c.is_empty() && !countries.contains(c) {
                    countries.push(c.clone());
                }
            }
            if !r.certification.is_empty() && !certifications.contains(&r.certification) {
                certifications.push(r.certification.clone());
            }
        }
        let year = v
            .first_release
            .map(|y| y as u32)
            .or_else(|| v.releases.iter().map(|r| r.year).min().map(|y| y as u32));
        Self {
            id: v.id,
            title: v.title,
            original_title: v.original_title,
            tagline: v.tagline,
            plot: v.plot,
            runtime: v.runtime,
            rating: v.rating.map(|f| f as f32),
            rating_votes: v.rating_votes,
            year,
            first_release_year: v.first_release,
            id_imdb: v.id_imdb.filter(|s| !s.is_empty()),
            id_tmdb: v.id_tmdb.filter(|s| !s.is_empty()).and_then(|s| s.parse().ok()),
            id_allocine: v.id_allocine.filter(|s| !s.is_empty()),
            genres: v.genres.into_iter().map(|g| g.name).filter(|s| !s.is_empty()).collect(),
            studios: v.studios.into_iter().map(|s| s.name).filter(|s| !s.is_empty()).collect(),
            countries,
            certifications,
            directors: v.directors.into_iter().map(Into::into).collect(),
            producers: v.producers.into_iter().map(Into::into).collect(),
            actors: v.actors.into_iter().map(Into::into).collect(),
            poster: v
                .posters
                .into_iter()
                .map(|p| {
                    if !p.original.is_empty() {
                        p.original
                    } else {
                        p.preview
                    }
                })
                .find(|s| !s.is_empty()),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"[
      {"id": "1001", "original_title": "Amélie", "title": "Le Fabuleux Destin d'Amélie Poulain", "year": 2001, "id_allocine": "1500", "id_imdb": "tt0211915", "url": "http://mpdb.tv/movie/1001", "posterUrl": "https://mpdb.tv/poster/1001.jpg"},
      {"id": "1002", "original_title": "Intouchables", "title": "Intouchables", "year": 2011, "id_allocine": "16948", "id_imdb": "tt1675434", "url": "http://mpdb.tv/movie/1002", "posterUrl": ""}
    ]"#;

    pub const MOVIE_JSON: &str = r#"{
      "id": "1001",
      "original_title": "Amélie",
      "runtime": 122,
      "rating": 8.3,
      "rating_votes": 15400,
      "id_allocine": "1500",
      "id_imdb": "tt0211915",
      "id_tmdb": "36446",
      "title": "Le Fabuleux Destin d'Amélie Poulain",
      "tagline": "Une petite souris à Montmartre",
      "plot": "Amélie Poulain, jeune fille discrète, décide d'améliorer le quotidien des gens qui l'entourent.",
      "firstRelease": 2001,
      "releases": [
        {"countryName": "France", "year": 2001, "certification": "Interdit -12 ans"},
        {"countryName": "USA", "year": 2002, "certification": "PG-13"}
      ],
      "genres": [{"id": 1, "name": "Comédie"}, {"id": 2, "name": "Romance"}],
      "studios": [{"id": 7, "name": "Ciné Cinéma"}],
      "directors": [{"id": 10, "name": "Jean-Pierre Jeunet", "role": "Réalisateur"}],
      "producers": [{"id": 11, "name": "Thierry Fremaux", "role": "Producteur"}],
      "actors": [
        {"id": 20, "name": "Audrey Tautou", "role": "Amélie Poulain"},
        {"id": 21, "name": "Mathieu Kassovitz", "role": "Nino"}
      ],
      "posters": [{"original": "https://mpdb.tv/poster/1001.jpg", "preview": "https://mpdb.tv/poster/1001.p.jpg"}]
    }"#;

    #[test]
    fn parse_search_results() {
        let r: Vec<MpdbSearchResult> = serde_json::from_str(SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "1001");
        assert_eq!(r[0].title, "Le Fabuleux Destin d'Amélie Poulain");
        assert_eq!(r[0].year, 2001);
        assert_eq!(r[0].id_imdb, "tt0211915");
        assert_eq!(r[0].id_allocine, "1500");
        assert!(!r[0].poster_url.is_empty());
    }

    #[test]
    fn parse_movie_details() {
        let raw: RawMovie = serde_json::from_str(MOVIE_JSON).unwrap();
        let d: MpdbMovieDetails = raw.into();
        assert_eq!(d.id, "1001");
        assert_eq!(d.title, "Le Fabuleux Destin d'Amélie Poulain");
        assert_eq!(d.original_title, "Amélie");
        assert_eq!(d.runtime, Some(122));
        assert!((d.rating.unwrap() - 8.3_f32).abs() < 0.001);
        assert_eq!(d.rating_votes, Some(15400));
        assert_eq!(d.id_imdb.as_deref(), Some("tt0211915"));
        assert_eq!(d.id_tmdb, Some(36446));
        assert_eq!(d.id_allocine.as_deref(), Some("1500"));
        assert_eq!(d.year, Some(2001));
        assert_eq!(d.genres, vec!["Comédie".to_string(), "Romance".to_string()]);
        assert_eq!(d.studios, vec!["Ciné Cinéma".to_string()]);
        assert!(d.countries.contains(&"France".to_string()));
        assert!(d.certifications.contains(&"PG-13".to_string()));
        assert_eq!(d.directors.len(), 1);
        assert_eq!(d.directors[0].name, "Jean-Pierre Jeunet");
        assert_eq!(d.actors.len(), 2);
        assert_eq!(d.actors[0].name, "Audrey Tautou");
        assert_eq!(d.actors[0].role, "Amélie Poulain");
        assert!(d.poster.as_deref().unwrap().contains("1001.jpg"));
    }
}
