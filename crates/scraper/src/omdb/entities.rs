//! OMDb API response entities and the normalized result types.
//!
//! Mirrors what the Java `OmdbMetadataProvider.parseDetail` /
//! `parseSearchResults` extract, from the JSON variant of the OMDb API
//! (`r=json`, the API default).

use chrono::DateTime;
use chrono::Utc;
use serde::Deserialize;
use tmm_core::movie::Rating;

/// One entry of an OMDb `search` result list.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct OmdbSearchResult {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: String,
    #[serde(default, rename = "imdbID")]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub poster: String,
    #[serde(default, rename = "Type")]
    pub r#type: String,
}

impl OmdbSearchResult {
    /// The year, parsed from the (possibly range or "(TV Movie)") string.
    pub fn year(&self) -> Option<i32> {
        self.year.get(..4).and_then(|y| y.parse().ok())
    }
}

/// Normalized OMDb details (movie, series or episode).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OmdbDetails {
    pub title: String,
    /// Year as reported by OMDb (may be a range for series, e.g. "2008-2013").
    pub year: String,
    /// Release date as reported ("15 Jul 2010"), empty if unknown.
    pub released: String,
    /// Content rating (e.g. "PG-13").
    pub rated: Option<String>,
    /// Runtime as reported (e.g. "148 min"), empty if unknown.
    pub runtime: String,
    pub genres: Vec<String>,
    pub directors: Vec<String>,
    pub writers: Vec<String>,
    pub actors: Vec<String>,
    pub plot: String,
    pub languages: Vec<String>,
    pub countries: Vec<String>,
    pub poster: String,
    pub imdb_id: Option<String>,
    /// IMDb rating (0-10), empty if unknown.
    pub imdb_rating: Option<f32>,
    pub imdb_votes: Option<u32>,
    /// Metacritic score (0-100), empty if unknown.
    pub metascore: Option<u32>,
    // Rotten Tomatoes (only when `tomatoes=true`).
    pub tomato_meter: Option<u32>,
    pub tomato_meter_rating: Option<String>,
    pub tomato_reviews: Option<u32>,
    pub tomato_user_meter: Option<u32>,
    pub tomato_user_rating: Option<String>,
    pub tomato_user_reviews: Option<u32>,
    /// Number of seasons, series only.
    pub total_seasons: Option<u32>,
    /// Episode numbers for series entries, e.g. "1.01", "1.02", ...
    pub episode_numbers: Vec<String>,
    /// Entry type: "movie", "series", "episode", ...
    pub r#type: String,
}

/// A single episode of an OMDb series (from a `Season=<n>` response).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OmdbSeasonEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub title: String,
    pub release_date: Option<DateTime<Utc>>,
    pub rating: Option<Rating>,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize)]
pub(crate) struct RawSearchResponse {
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub total: Option<String>,
    #[serde(default, rename = "Search")]
    pub search: Vec<RawSearchEntry>,
    #[allow(dead_code)] // part of the API response shape, not used directly
    #[serde(default)]
    pub response: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RawSearchEntry {
    #[serde(default, rename = "Title")]
    pub title: String,
    #[serde(default, rename = "Year")]
    pub year: String,
    #[serde(default, rename = "imdbID")]
    pub imdb_id: Option<String>,
    #[serde(default, rename = "Poster")]
    pub poster: String,
    #[serde(default, rename = "Type")]
    pub r#type: String,
}

/// Parse an OMDb rating that may arrive as JSON string or number ("8.8" / 8.8).
fn de_flex<'de, D>(d: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| match v {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as f32),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }))
}

/// Parse an OMDb integer that may arrive as JSON string or number ("5" / 5).
fn de_flex_u32<'de, D>(d: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| match v {
        serde_json::Value::Number(n) => n.as_u64().map(|f| f as u32),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }))
}

#[derive(Deserialize)]
pub(crate) struct RawDetails {
    #[serde(default, rename = "Title")]
    pub title: String,
    #[serde(default, rename = "Year")]
    pub year: String,
    #[serde(default, rename = "Released")]
    pub released: String,
    #[serde(default, rename = "Rated")]
    pub rated: Option<String>,
    #[serde(default, rename = "Runtime")]
    pub runtime: Option<String>,
    #[serde(default, rename = "Genre")]
    pub genre: String,
    #[serde(default, rename = "Director")]
    pub director: String,
    #[serde(default, rename = "Writer")]
    pub writer: String,
    #[serde(default, rename = "Actors")]
    pub actors: String,
    #[serde(default, rename = "Plot")]
    pub plot: String,
    #[serde(default, rename = "Language")]
    pub language: String,
    #[serde(default, rename = "Country")]
    pub country: String,
    #[serde(default, rename = "Poster")]
    pub poster: String,
    #[serde(default, rename = "imdbID")]
    pub imdb_id: Option<String>,
    #[serde(default, rename = "imdbRating", deserialize_with = "de_flex")]
    pub imdb_rating: Option<f32>,
    #[serde(default, rename = "imdbVotes")]
    pub imdb_votes: Option<String>,
    #[serde(default, rename = "Metascore")]
    pub metascore: Option<String>,
    #[serde(default, rename = "tomatoMeter")]
    pub tomato_meter: Option<String>,
    #[serde(default, rename = "tomatoMeterRating")]
    pub tomato_meter_rating: Option<String>,
    #[serde(default, rename = "tomatoReviews")]
    pub tomato_reviews: Option<String>,
    #[serde(default, rename = "tomatoUserMeter")]
    pub tomato_user_meter: Option<String>,
    #[serde(default, rename = "tomatoUserRating")]
    pub tomato_user_rating: Option<String>,
    #[serde(default, rename = "tomatoUserReviews")]
    pub tomato_user_reviews: Option<String>,
    #[serde(default, rename = "totalSeasons")]
    pub total_seasons: Option<String>,
    #[serde(default, rename = "episodes")]
    pub episodes: Vec<String>,
    #[serde(default, rename = "Type")]
    pub r#type: String,
}

#[derive(Deserialize)]
pub(crate) struct RawSeason {
    #[serde(default, rename = "Season", deserialize_with = "de_flex_u32")]
    pub season: Option<u32>,
    #[serde(default, rename = "Results")]
    pub results: Vec<RawSeasonEpisode>,
}

#[derive(Deserialize)]
pub(crate) struct RawSeasonEpisode {
    #[serde(default, rename = "Title")]
    pub title: String,
    #[serde(default, rename = "Released")]
    pub released: String,
    #[serde(default, rename = "Episode")]
    pub episode: String,
    #[serde(default, rename = "imdbRating", deserialize_with = "de_flex")]
    pub imdb_rating: Option<f32>,
}

impl From<RawSearchEntry> for OmdbSearchResult {
    fn from(v: RawSearchEntry) -> Self {
        Self {
            title: v.title,
            year: v.year,
            imdb_id: v.imdb_id,
            poster: v.poster,
            r#type: v.r#type,
        }
    }
}

/// Split a comma-separated OMDb list field ("A, B, C") into trimmed items,
/// dropping empties and the literal "N/A" OMDb uses as a placeholder.
pub fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && p != "N/A")
        .collect()
}

/// Parse an integer from a string that may contain digit-group separators
/// (OMDb reports votes as `"2,400,000"`), like the Java `parseInt` helper.
fn parse_comma_int(s: &str) -> Option<u32> {
    s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
}

impl From<RawDetails> for OmdbDetails {
    fn from(v: RawDetails) -> Self {
        Self {
            title: v.title,
            year: v.year,
            released: v.released,
            rated: v.rated.filter(|r| r != "N/A"),
            runtime: v.runtime.filter(|r| r != "N/A").unwrap_or_default(),
            genres: split_list(&v.genre),
            directors: split_list(&v.director),
            writers: split_list(&v.writer),
            actors: split_list(&v.actors),
            plot: v.plot,
            languages: split_list(&v.language),
            countries: split_list(&v.country),
            poster: if v.poster == "N/A" { String::new() } else { v.poster },
            imdb_id: v.imdb_id,
            imdb_rating: v.imdb_rating,
            imdb_votes: v.imdb_votes.as_deref().and_then(parse_comma_int),
            metascore: v.metascore.as_deref().and_then(parse_comma_int),
            tomato_meter: v.tomato_meter.as_deref().and_then(parse_comma_int),
            tomato_meter_rating: v.tomato_meter_rating,
            tomato_reviews: v.tomato_reviews.as_deref().and_then(parse_comma_int),
            tomato_user_meter: v.tomato_user_meter.as_deref().and_then(parse_comma_int),
            tomato_user_rating: v.tomato_user_rating,
            tomato_user_reviews: v.tomato_user_reviews.as_deref().and_then(parse_comma_int),
            total_seasons: v.total_seasons.as_deref().and_then(parse_comma_int),
            episode_numbers: v.episodes,
            r#type: v.r#type,
        }
    }
}

#[cfg(test)]
pub(crate) mod testdata {
    pub const SEARCH_JSON: &str = r#"{
      "Response": "True",
      "Total": "2",
      "Search": [
        {"Title": "Inception", "Year": "2010", "imdbID": "tt1375666", "Type": "movie", "Poster": "https://image.tmdb.org/t/p/w500/9gk7adHYEjXJskLcKBzCwiYI0eO.jpg"},
        {"Title": "Inception Unrated", "Year": "2010", "imdbID": "tt0000001", "Type": "movie", "Poster": "N/A"}
      ]
    }"#;

    pub const MOVIE_JSON: &str = r#"{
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

    pub const SERIES_JSON: &str = r#"{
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

    pub const SEASON_JSON: &str = r#"{
      "Title": "Breaking Bad",
      "Year": "2008-2013",
      "Season": "1",
      "totalSeasons": "5",
      "Response": "True",
      "Results": [
        {"Title": "Pilot", "Episode": "1", "Released": "20 Jan 2008", "imdbRating": "9.3", "imdbID": "tt1172000"},
        {"Title": "Cat's in the Bag...", "Episode": "2", "Released": "25 Jan 2008", "imdbRating": "8.7", "imdbID": "tt1172001"}
      ]
    }"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_search_results() {
        let r = crate::omdb::parse_search(testdata::SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].title, "Inception");
        assert_eq!(r[0].year(), Some(2010));
        assert_eq!(r[0].imdb_id.as_deref(), Some("tt1375666"));
        assert!(!r[0].poster.is_empty());
        // "N/A" poster kept raw on search entries.
        assert_eq!(r[1].poster, "N/A");
    }

    #[test]
    fn parse_movie_details() {
        let d = crate::omdb::parse_details(testdata::MOVIE_JSON).unwrap();
        assert_eq!(d.title, "Inception");
        assert_eq!(d.year, "2010");
        assert_eq!(d.released, "15 Jul 2010");
        assert_eq!(d.rated.as_deref(), Some("PG-13"));
        assert_eq!(d.runtime, "148 min");
        assert_eq!(d.genres, vec!["Action".to_string(), "Adventure".to_string(), "Sci-Fi".to_string()]);
        assert_eq!(d.directors, vec!["Christopher Nolan".to_string()]);
        assert_eq!(d.actors.len(), 3);
        assert_eq!(d.languages, vec!["English".to_string(), "Japanese".to_string(), "French".to_string()]);
        assert_eq!(d.countries, vec!["United States".to_string(), "United Kingdom".to_string()]);
        assert_eq!(d.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(d.imdb_rating, Some(8.8));
        assert_eq!(d.imdb_votes, Some(2_400_000));
        assert_eq!(d.metascore, Some(74));
        assert_eq!(d.tomato_meter, Some(87));
        assert_eq!(d.tomato_meter_rating.as_deref(), Some("R"));
        assert_eq!(d.tomato_reviews, Some(294));
        assert_eq!(d.tomato_user_meter, Some(92));
        assert_eq!(d.r#type, "movie");
        assert!(d.total_seasons.is_none());
    }

    #[test]
    fn parse_series_details() {
        let d = crate::omdb::parse_details(testdata::SERIES_JSON).unwrap();
        assert_eq!(d.title, "Breaking Bad");
        // Year range is kept as-is; the first 4 digits are the start year.
        assert_eq!(d.year, "2008-2013");
        assert_eq!(d.year.get(..4).and_then(|y| y.parse::<i32>().ok()), Some(2008));
        assert_eq!(d.writers, vec!["Vince Gilligan".to_string()]);
        // "N/A" director is dropped.
        assert!(d.directors.is_empty());
        assert_eq!(d.total_seasons, Some(5));
        assert_eq!(d.episode_numbers, vec!["1.01".to_string(), "1.02".to_string(), "2.01".to_string()]);
        assert_eq!(d.r#type, "series");
    }

    #[test]
    fn split_list_drops_n_a_and_blanks() {
        assert_eq!(split_list("A, B, N/A,  ,C"), vec!["A".to_string(), "B".to_string(), "C".to_string()]);
        assert!(split_list("N/A").is_empty());
    }
}
