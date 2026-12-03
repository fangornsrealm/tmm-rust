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

/// Normalise user-entered API key input.
///
/// Users frequently paste the *full example URL* from the provider's website
/// (e.g. `https://www.omdbapi.com/?apikey=abc123&s=Inception`) into the
/// "API key" field, which then fails with "invalid API key". If the input
/// looks like a URL, pull the key out of its `api_key` / `apikey` query
/// parameter; otherwise just trim whitespace. Returns an empty string when
/// no key can be recovered.
/// Strip the host part (`scheme://host/path?...`) and trailing separators
/// from a query parameter name, e.g. `https://x.com/?apikey` → `apikey`.
fn query_param_name(name: &str) -> &str {
    name.rsplit(['/', '?', '#'])
        .next()
        .unwrap_or(name)
        .trim_start_matches(['?', '/'])
}

pub fn sanitize_api_key(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    let lower = s.to_lowercase();
    let is_url = lower.starts_with("http://") || lower.starts_with("https://");
    for pair in s.split('&') {
        let (name, value) = match pair.split_once('=') {
            Some((n, v)) => (n, v),
            None => continue,
        };
        if query_param_name(name).eq_ignore_ascii_case("api_key")
            || query_param_name(name).eq_ignore_ascii_case("apikey")
        {
            let decoded = match urlencoding::decode(value) {
                Ok(d) => d,
                Err(_) => std::borrow::Cow::Borrowed(value),
            };
            return decoded.trim().to_string();
        }
    }
    if !is_url {
        return s.to_string();
    }
    String::new()
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn plain_key_is_preserved() {
        assert_eq!(sanitize_api_key("  abc123  "), "abc123");
        assert_eq!(sanitize_api_key(""), "");
        assert_eq!(sanitize_api_key("   "), "");
    }

    #[test]
    fn key_is_extracted_from_full_url() {
        assert_eq!(
            sanitize_api_key("https://www.omdbapi.com/?apikey=abc123&s=Inception&type=movie"),
            "abc123"
        );
        assert_eq!(
            sanitize_api_key("https://api.themoviedb.org/3/search/movie?api_key=xyz789&query=Inception"),
            "xyz789"
        );
    }

    #[test]
    fn url_without_key_param_yields_empty() {
        assert_eq!(sanitize_api_key("https://www.omdbapi.com/"), "");
    }
}
