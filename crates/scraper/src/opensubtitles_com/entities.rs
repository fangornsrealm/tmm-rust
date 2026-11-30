//! OpenSubtitles.com subtitle entities (mirrors the Java `opensubtitles_com/model` classes).

use serde::Deserialize;

/// A subtitle result from OpenSubtitles.com (`data[]` items).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct OsSearchResult {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub attributes: OsAttributes,
}

/// `attributes` block of a subtitle result.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct OsAttributes {
    #[serde(default, rename = "subtitle_id")]
    pub subtitle_id: String,
    #[serde(default)]
    pub language: String,
    #[serde(default, rename = "download_count")]
    pub download_count: i64,
    #[serde(default, rename = "hearing_impaired")]
    pub hearing_impaired: bool,
    #[serde(default)]
    pub hd: bool,
    #[serde(default)]
    pub fps: f32,
    #[serde(default)]
    pub votes: i64,
    #[serde(default, rename = "from_trusted")]
    pub from_trusted: bool,
    #[serde(default, rename = "ai_translated")]
    pub ai_translated: bool,
    #[serde(default, rename = "machine_translated")]
    pub machine_translated: bool,
    #[serde(default, rename = "upload_date")]
    pub upload_date: String,
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub comments: String,
    #[serde(default)]
    pub rating: f32,
}

/// The envelope of a search response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct OsSearchResponse {
    #[serde(default, rename = "totalPages")]
    pub total_pages: i64,
    #[serde(default, rename = "totalCount")]
    pub total_count: i64,
    #[serde(default)]
    pub page: i64,
    #[serde(default)]
    pub data: Vec<OsSearchResult>,
}
