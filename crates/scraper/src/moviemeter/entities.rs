//! MovieMeter.nl API response entities and normalized result types.
//!
//! MovieMeter.nl is a Dutch movie (and show) database. Its API (mirrored from
//! the Java `*Service` interfaces) requires an `api_key` query parameter on
//! every call:
//!
//! - `GET film/?q={query}` → `List<MMFilm>`
//! - `GET film/{id}` → `MMFilm`
//! - `GET film/{imdbId}` → `MMFilm`
//!
//! The Java entities use their field names directly (no `@SerializedName`), so
//! the JSON keys are the snake_case field names below.

use serde::Deserialize;

/// A MovieMeter.nl actor.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct MMActor {
    #[serde(default)]
    pub name: String,
    /// True when this is a voice actor (dubbed roles).
    #[serde(default)]
    pub voice: bool,
}

/// A MovieMeter.nl director.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct MMDirector {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub id: String,
}

/// A set of poster sizes.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct MMPoster {
    #[serde(default)]
    pub thumb: String,
    #[serde(default)]
    pub small: String,
    #[serde(default)]
    pub regular: String,
    #[serde(default)]
    pub large: String,
}

impl MMPoster {
    /// The largest available poster URL, or empty.
    pub fn best(&self) -> String {
        for s in [&self.large, &self.regular, &self.small, &self.thumb] {
            if !s.is_empty() {
                return s.to_string();
            }
        }
        String::new()
    }
}

/// A MovieMeter.nl film/series.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct MMFilm {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub imdb: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub display_title: String,
    #[serde(default)]
    pub alternative_title: String,
    #[serde(default)]
    pub plot: String,
    /// Duration in minutes.
    #[serde(default)]
    pub duration: u32,
    #[serde(default)]
    pub votes_count: u32,
    /// Average score on a 0-10 scale.
    #[serde(default)]
    pub average: f32,
    #[serde(default)]
    pub posters: MMPoster,
    #[serde(default)]
    pub countries: Vec<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub actors: Vec<MMActor>,
    #[serde(default)]
    pub directors: Vec<MMDirector>,
}

#[cfg(test)]
pub(crate) mod testdata {
    pub const SEARCH_JSON: &str = r#"[
      {"id": 1234, "url": "https://www.moviemeter.nl/film/1234", "year": 2010, "imdb": "tt1375666", "title": "Inception", "display_title": "Inception", "alternative_title": "", "plot": "A thief steals corporate secrets through dream-sharing technology.", "duration": 148, "votes_count": 15234, "average": 7.8, "posters": {"thumb": "https://www.moviemeter.nl/posters/1234/thumb.jpg", "small": "https://www.moviemeter.nl/posters/1234/small.jpg", "regular": "https://www.moviemeter.nl/posters/1234/regular.jpg", "large": "https://www.moviemeter.nl/posters/1234/large.jpg"}, "countries": ["USA"], "genres": ["Sci-Fi", "Action"], "actors": [{"name": "Leonardo DiCaprio", "voice": false}, {"name": "Joseph Gordon-Levitt", "voice": false}], "directors": [{"name": "Christopher Nolan", "id": "555"}]},
      {"id": 2222, "url": "https://www.moviemeter.nl/film/2222", "year": 2010, "imdb": "tt1234567", "title": "Inception 2", "display_title": "Inception 2", "alternative_title": "", "plot": "", "duration": 120, "votes_count": 10, "average": 3.0, "posters": {"thumb": "", "small": "", "regular": "", "large": ""}, "countries": [], "genres": [], "actors": [], "directors": []}
    ]"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_search() {
        let r: Vec<MMFilm> = serde_json::from_str(testdata::SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, 1234);
        assert_eq!(r[0].title, "Inception");
        assert_eq!(r[0].year, 2010);
        assert_eq!(r[0].imdb, "tt1375666");
        assert_eq!(r[0].duration, 148);
        assert!((r[0].average - 7.8_f32).abs() < 0.001);
        assert_eq!(r[0].votes_count, 15234);
        assert_eq!(r[0].posters.best(), "https://www.moviemeter.nl/posters/1234/large.jpg");
        assert_eq!(r[0].genres, vec!["Sci-Fi".to_string(), "Action".to_string()]);
        assert_eq!(r[0].actors.len(), 2);
        assert_eq!(r[0].actors[0].name, "Leonardo DiCaprio");
        assert_eq!(r[0].directors.len(), 1);
        assert_eq!(r[0].directors[0].name, "Christopher Nolan");
    }

    #[test]
    fn poster_best_prefers_largest() {
        let p = MMPoster { thumb: "t".into(), small: "s".into(), regular: "r".into(), large: String::new() };
        assert_eq!(p.best(), "r");
        let empty = MMPoster::default();
        assert!(empty.best().is_empty());
    }
}
