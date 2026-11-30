//! A provider-agnostic, normalized search hit shared across the scraper crate.
//!
//! This is the common result shape used by the [`crate::registry`] dispatch and
//! the [`crate::universal_movie`] / [`crate::universal_tvshow`] facades, so a
//! single query can fan out over many providers and their results can be
//! merged and ranked together. The app layer converts it to its UI
//! `crate::app::model::SearchHit`.

/// A single normalized search result, regardless of which provider produced it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchHit {
    /// The provider id that produced this hit (e.g. "tmdb", "imdb", "ofdb").
    pub provider: String,
    /// The provider-specific id for this title (numeric or string), as the
    /// provider reports it. The app stores this for later detail lookups.
    pub id: String,
    pub title: String,
    /// Release year (0 if unknown).
    pub year: i32,
    /// Vote average on the provider's own scale (0 if unknown).
    pub vote: f32,
    /// Number of votes (0 if unknown).
    pub votes: u32,
    /// Short description / plot shown in the preview pane.
    pub overview: String,
    /// Absolute URL of a poster image (may be empty). If the provider only
    /// returns a *path*, the caller may fill this with the base-URL-prefixed
    /// absolute URL.
    pub poster_url: String,
}

impl SearchHit {
    /// Build a hit from the minimal required fields.
    pub fn new(provider: impl Into<String>, id: impl Into<String>, title: impl Into<String>) -> Self {
        Self { provider: provider.into(), id: id.into(), title: title.into(), ..Self::default() }
    }
}

/// A normalized subtitle hit shared by all subtitle providers (mirrors the
/// Java `SubtitleSearchResult`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubtitleHit {
    /// The provider id that produced this hit (e.g. "subdl", "opensubtitles2").
    pub provider: String,
    /// Provider-specific subtitle id.
    pub id: String,
    /// The media title / release name the subtitle is for.
    pub title: String,
    /// Specific release name (e.g. "Inception.2010.1080p.BluRay.x264").
    pub release_name: String,
    /// ISO 639-1 language code (e.g. "en"), empty if unknown.
    pub language: String,
    /// Subtitle quality / rating on the provider's scale (0 if unknown).
    pub rating: f32,
    /// Number of votes / download count (0 if unknown).
    pub votes: u32,
    /// Whether the subtitle is hearing-impaired.
    pub hearing_impaired: bool,
    /// Whether the subtitle is AI-translated.
    pub ai_translated: bool,
    /// Whether the subtitle is machine-translated.
    pub machine_translated: bool,
    /// Absolute download URL, if known.
    pub url: String,
    /// Season number (TV shows only, 0 if N/A).
    pub season: i32,
    /// Episode number (TV shows only, 0 if N/A).
    pub episode: i32,
}
