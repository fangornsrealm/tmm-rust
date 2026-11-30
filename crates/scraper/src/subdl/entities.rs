//! Subdl subtitle entities (mirrors the Java `subdl/model` classes).
//!
//! The Subdl API returns snake_case keys (the Java deserializes with
//! `FieldNamingPolicy.LOWER_CASE_WITH_UNDERSCORES`), so the serde fields use
//! the same snake_case names directly.

use serde::Deserialize;

/// A Subdl result item (one film/show matched).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct SubdlResultItem {
    #[serde(default)]
    pub subdl_id: i64,
    #[serde(default, rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub imdb_id: String,
    #[serde(default)]
    pub tmdb_id: i64,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub first_air_date: String,
    #[serde(default)]
    pub slug: String,
}

/// A Subdl subtitle entry (one downloadable file).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct SubdlSubtitle {
    /// The parent result id (carried through for context; may be 0).
    #[serde(default)]
    pub subdl_id: i64,
    #[serde(default)]
    pub release_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub subtitle_page: String,
    #[serde(default)]
    pub season: i32,
    #[serde(default)]
    pub episode: i32,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub hi: bool,
    #[serde(default)]
    pub episode_from: i32,
    #[serde(default)]
    pub episode_end: i32,
    #[serde(default)]
    pub full_season: bool,
}

/// A Subdl API response envelope.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct SubdlModel {
    #[serde(default)]
    pub status: bool,
    #[serde(default)]
    pub results: Vec<SubdlResultItem>,
    #[serde(default)]
    pub subtitles: Vec<SubdlSubtitle>,
}
