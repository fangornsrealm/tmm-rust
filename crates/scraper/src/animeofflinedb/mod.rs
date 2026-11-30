//! AnimeOfflineDb - offline cross-database id lookup.
//!
//! Mirrors the Java `animeofflinedb` provider of tinyMediaManager. It loads a
//! JSONL database (`anime-offline-database.jsonl`) whose lines look like:
//!
//! ```json
//! {"title":"Patlabor Movie 1","sources":["https://anidb.net/anime/4598","https://www.imdb.com/title/tt0092659","https://www.animenewsnetwork.com/encyclopedia/anime.php?id=1234"]}
//! ```
//!
//! and builds an in-memory index mapping `(source, value) -> {other ids}` so a
//! lookup by one provider's id returns the equivalent ids from the others
//! (anidb, tmdb, imdb, tvmaze, thetvdb, …).
//!
//! Parsing the JSONL lines is a pure function so it is unit-testable offline.

use std::collections::BTreeMap;

use serde::Deserialize;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum AnimeOfflineDbError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no offline-database entry found for '{0}'")]
    NotFound(String),
}

pub type AnimeOfflineDbResult<T> = std::result::Result<T, AnimeOfflineDbError>;

/// One line of the `anime-offline-database.jsonl` file.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct AnimeOfflineEntry {
    /// The anime's display title (empty lines are skipped).
    #[serde(default)]
    pub title: String,
    /// URLs that identify the anime in other databases (anidb/imdb/tmdb/…).
    #[serde(default)]
    pub sources: Vec<String>,
}

/// A normalized cross-database id lookup entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimeOfflineHit {
    pub title: String,
    /// Normalized `provider -> value` ids (e.g. `anidb -> 4598`, `imdb -> tt0092659`).
    pub ids: BTreeMap<String, String>,
}

/// In-memory index over the offline database.
pub struct AnimeOfflineDb {
    /// key: `"{provider}:{value}"`, value: normalized hit (title + id map).
    index: BTreeMap<String, AnimeOfflineHit>,
}

impl AnimeOfflineDb {
    /// Load the database from a JSONL file path.
    pub fn load_from_file(path: impl AsRef<std::path::Path>) -> AnimeOfflineDbResult<Self> {
        let bytes = std::fs::read(path.as_ref())?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Self::from_jsonl(&text))
    }

    /// Build the index from a JSONL string (pure, offline-testable).
    pub fn from_jsonl(jsonl: &str) -> Self {
        let mut db = Self { index: BTreeMap::new() };
        for line in jsonl.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(entry) = serde_json::from_str::<AnimeOfflineEntry>(line) else {
                continue;
            };
            if entry.title.trim().is_empty() {
                continue;
            }
            let ids = normalize_sources(&entry.sources);
            if ids.is_empty() {
                continue;
            }
            let hit = AnimeOfflineHit { title: entry.title.clone(), ids: ids.clone() };
            for (provider, value) in ids.iter() {
                db.index.insert(format!("{provider}:{value}"), hit.clone());
            }
        }
        db
    }

    /// Look up an anime by one of its ids. Returns the normalized id map plus
    /// the display title.
    pub fn get_ids_for(&self, provider: &str, value: &str) -> Option<AnimeOfflineHit> {
        self.index.get(&format!("{provider}:{value}")).cloned()
    }

    /// Search the database by a case-insensitive title substring.
    pub fn search(&self, query: &str) -> Vec<AnimeOfflineHit> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut out = Vec::new();
        for hit in self.index.values() {
            let key = hit.title.to_lowercase();
            if key.contains(&q) && seen.insert(key) {
                out.push(hit.clone());
            }
        }
        out
    }
}

/// Turn a list of source URLs into a normalized `provider -> value` map.
///
/// Provider names are the host with the TLD stripped and non-alphanumerics
/// removed (matching the Java `parseIds`): `anidb.net/anime/4598` → `anidb:4598`,
/// `imdb.com/title/tt0092659` → `imdb:tt0092659`, etc.
pub fn normalize_sources(sources: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for url in sources {
        if let Some((host, value)) = parse_source(url) {
            out.insert(host, value);
        }
    }
    out
}

/// Parse a single source URL into `(provider, value)`.
pub fn parse_source(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    // Strip scheme.
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let (host, tail) = match rest.split_once('/') {
        Some((h, t)) => (h, t),
        None => return None,
    };
    // Provider = host without the TLD and without a leading `www`, non-alphanumeric
    // characters removed. e.g. `www.imdb.com` -> `imdb`, `animenewsnetwork.com`
    // -> `animenewsnetwork`, `anidb.net` -> `anidb`.
    let host_base = host.rsplit_once('.').map(|(h, _)| h).unwrap_or(host).to_string();
    let host = host_base
        .split('.')
        .filter(|seg| !seg.is_empty() && !seg.eq_ignore_ascii_case("www"))
        .map(|seg| seg.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>())
        .collect::<String>();
    if host.is_empty() {
        return None;
    }
    // Value: last path segment (or the `?id=` query value for ANN-style URLs).
    let value = if let Some(idx) = tail.find('?') {
        let q = &tail[idx + 1..];
        if let Some(pairs) = q.split('&').find(|p| p.contains('=')) {
            pairs.split('=').nth(1).unwrap_or("").to_string()
        } else {
            tail.rsplit('/').next().unwrap_or("").to_string()
        }
    } else {
        tail.rsplit('/').next().unwrap_or("").to_string()
    };
    if value.trim().is_empty() {
        return None;
    }
    Some((host, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSONL: &str = r#"
{"title":"Patlabor Movie 1","sources":["https://anidb.net/anime/4598","https://www.imdb.com/title/tt0092659","https://www.animenewsnetwork.com/encyclopedia/anime.php?id=1234"]}
{"title":"Cowboy Bebop","sources":["https://anidb.net/anime/4","https://www.imdb.com/title/tt0175875","https://www.animenewsnetwork.com/encyclopedia/anime.php?id=283"]}
"#;

    #[test]
    fn parse_source_extracts_provider_and_value() {
        assert_eq!(
            parse_source("https://anidb.net/anime/4598"),
            Some(("anidb".to_string(), "4598".to_string()))
        );
        assert_eq!(
            parse_source("https://www.imdb.com/title/tt0092659"),
            Some(("imdb".to_string(), "tt0092659".to_string()))
        );
        // ANN-style URL uses `?id=…`
        assert_eq!(
            parse_source("https://www.animenewsnetwork.com/encyclopedia/anime.php?id=1234"),
            Some(("animenewsnetwork".to_string(), "1234".to_string()))
        );
    }

    #[test]
    fn normalize_sources_builds_id_map() {
        let sources = vec![
            "https://anidb.net/anime/4598".to_string(),
            "https://www.imdb.com/title/tt0092659".to_string(),
        ];
        let ids = normalize_sources(&sources);
        assert_eq!(ids.get("anidb").map(|s| s.as_str()), Some("4598"));
        assert_eq!(ids.get("imdb").map(|s| s.as_str()), Some("tt0092659"));
    }

    #[test]
    fn db_lookup_returns_cross_ids() {
        let db = AnimeOfflineDb::from_jsonl(JSONL);
        let hit = db.get_ids_for("anidb", "4598").expect("should find by anidb id");
        assert!(hit.title.to_lowercase().contains("patlabor"));
        assert_eq!(hit.ids.get("imdb").map(|s| s.as_str()), Some("tt0092659"));
        assert_eq!(hit.ids.get("animenewsnetwork").map(|s| s.as_str()), Some("1234"));

        // Cross lookup in the other direction.
        let hit2 = db.get_ids_for("imdb", "tt0175875").expect("should find by imdb id");
        assert_eq!(hit2.ids.get("anidb").map(|s| s.as_str()), Some("4"));
    }

    #[test]
    fn db_search_finds_by_title() {
        let db = AnimeOfflineDb::from_jsonl(JSONL);
        let hits = db.search("bebop");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].title.to_lowercase().contains("cowboy"));
    }
}
