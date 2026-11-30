//! Universal (aggregator) facades for movies and TV shows.
//!
//! Mirrors the Java `universal_movie` / `universal_tvshow` providers: a meta
//! scraper that fans a single query out over all *enabled* providers and
//! merges + de-duplicates the results.
//!
//! The merge/dedupe/rank logic is pure (operates on `shared::SearchHit`) so it
//! can be unit-tested offline.

use crate::shared::SearchHit;

/// A provider key (for API-key gating) plus the provider's display name.
pub struct ProviderConfig {
    pub key: &'static str,
    pub name: &'static str,
}

/// The movie providers the universal facade fans out over.
pub const MOVIE_PROVIDERS: &[ProviderConfig] = &[
    ProviderConfig { key: "tmdb", name: "themoviedb.org" },
    ProviderConfig { key: "imdb", name: "IMDb" },
    ProviderConfig { key: "ofdb", name: "ofdb.de" },
    ProviderConfig { key: "omdb", name: "OMDb" },
    ProviderConfig { key: "moviemeter", name: "Moviemeter" },
    ProviderConfig { key: "mpdbtv", name: "MPDb.tv" },
    ProviderConfig { key: "trakt", name: "Trakt" },
];

/// The TV-show providers the universal facade fans out over.
pub const TVSHOW_PROVIDERS: &[ProviderConfig] = &[
    ProviderConfig { key: "tmdb", name: "themoviedb.org" },
    ProviderConfig { key: "thetvdb", name: "TVDB" },
    ProviderConfig { key: "tvmaze", name: "TVMaze" },
    ProviderConfig { key: "trakt", name: "Trakt" },
    ProviderConfig { key: "omdb", name: "OMDb" },
    ProviderConfig { key: "thesportsdb", name: "TheSportsDB" },
    ProviderConfig { key: "fernsehserien", name: "Fernsehserien" },
];

/// A provider plus its search closure. The closure runs the provider's search
/// for the given query and returns its (already-normalized) hits; it returns an
/// empty list (rather than panicking) on error.
pub struct ProviderSearch {
    pub key: String,
    /// `true` if the provider requires an API key to be set.
    pub needs_key: bool,
    pub search: Box<dyn Fn() -> Vec<SearchHit>>,
}

impl std::fmt::Debug for ProviderSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderSearch").field("key", &self.key).field("needs_key", &self.needs_key).finish()
    }
}

/// The API keys configured for the enabled providers (key name → key value).
pub type ApiKeys = std::collections::HashMap<String, String>;

/// Universal movie aggregator.
pub struct UniversalMovieScraper;
/// Universal TV-show aggregator.
pub struct UniversalTvShowScraper;

impl UniversalMovieScraper {
    pub fn new() -> Self {
        Self
    }
}

impl UniversalTvShowScraper {
    pub fn new() -> Self {
        Self
    }
}

/// Run a search across all *enabled* providers and merge the hits.
///
/// A provider is enabled when it either needs no key, or its key is present and
/// non-empty in `api_keys`. Providers that fail (network/no key) simply
/// contribute nothing. The results are de-duplicated (by title + year) and
/// ranked (higher vote first, then by title).
pub fn search_all(providers: &[ProviderSearch], api_keys: &ApiKeys) -> Vec<SearchHit> {
    let mut all: Vec<SearchHit> = Vec::new();
    for p in providers {
        let enabled = if p.needs_key {
            api_keys.get(&p.key).map(|v| !v.trim().is_empty()).unwrap_or(false)
        } else {
            true
        };
        if !enabled {
            continue;
        }
        all.extend((p.search)());
    }
    merge_hits(all)
}

/// De-duplicate and rank a list of hits.
///
/// Keeps the *first* (highest vote) occurrence of each `(title, year)` pair and
/// sorts the result by vote (descending) then title.
pub fn merge_hits(mut hits: Vec<SearchHit>) -> Vec<SearchHit> {
    // Sort so the best hit of a (title, year) is kept first.
    hits.sort_by(|a, b| {
        b.vote
            .partial_cmp(&a.vote)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.cmp(&b.title))
    });
    let mut seen: std::collections::HashSet<(String, i32)> = std::collections::HashSet::new();
    hits.retain(|h| {
        let key = (h.title.to_lowercase(), h.year);
        seen.insert(key)
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(provider: &str, id: &str, title: &str, vote: f32, year: i32) -> SearchHit {
        SearchHit { provider: provider.into(), id: id.into(), title: title.into(), vote, year, ..Default::default() }
    }

    #[test]
    fn merge_dedupes_and_ranks() {
        let hits = vec![
            hit("ofdb", "1", "Inception", 6.0, 2010),
            hit("tmdb", "2", "Inception", 8.5, 2010),
            hit("imdb", "3", "Inception", 8.8, 2010),
            hit("tmdb", "4", "Interstellar", 8.7, 2014),
        ];
        let merged = merge_hits(hits);
        // 2010 Inception kept once (the 8.8 one), Interstellar kept.
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].title, "Inception");
        assert!(merged[0].vote >= 8.5);
        assert_eq!(merged[1].title, "Interstellar");
    }

    #[test]
    fn search_all_uses_only_enabled_providers() {
        let mut keys = ApiKeys::new();
        keys.insert("tmdb".to_string(), "secret".to_string());
        // ofdb has no key -> stays disabled.

        let providers = vec![
            ProviderSearch {
                key: "tmdb".to_string(),
                needs_key: true,
                search: Box::new(|| vec![hit("tmdb", "1", "Inception", 8.5, 2010)]),
            },
            ProviderSearch {
                key: "ofdb".to_string(),
                needs_key: false,
                search: Box::new(|| vec![hit("ofdb", "2", "Inception", 6.0, 2010)]),
            },
        ];
        // ofdb is keyless so it runs; both Inception hits collapse to one (the
        // higher-vote tmdb one).
        let all = search_all(&providers, &keys);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].vote, 8.5);
    }

    #[test]
    fn search_all_skips_keyless_needing_disabled() {
        let keys = ApiKeys::new(); // no keys at all
        let providers = vec![ProviderSearch {
            key: "omdb".to_string(),
            needs_key: true,
            search: Box::new(|| vec![hit("omdb", "9", "X", 5.0, 2000)]),
        }];
        let all = search_all(&providers, &keys);
        assert!(all.is_empty(), "keyless providers must be skipped");
    }
}
