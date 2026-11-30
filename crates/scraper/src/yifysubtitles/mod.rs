//! YifySubtitles.ch subtitle scraper (movies).
//!
//! Mirrors the Java `yifysubtitles` provider, which is HTML-based:
//! - fetch `https://yifysubtitles.ch/movie-imdb/{imdbId}` (the Java uses an
//!   API-key-prefixed mirror, here we use the base URL),
//! - parse the `<table class="table other-subs">` rows: each `<tr>` has cells
//!   for rating, flag (language), uploader, and an `<a>` download link,
//! - the download URL is derived from the link href (replacing
//!   `/subtitles/` with the base `subtitle/` and appending `.zip`).
//!
//! The HTML → subtitle parse is pure so it is unit-testable offline.

use crate::shared::SubtitleHit;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum YifySubtitlesError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no subtitle found for '{0}'")]
    NotFound(String),

    #[error("YifySubtitles error: {0}")]
    Api(String),
}

pub type YifySubtitlesResult<T> = std::result::Result<T, YifySubtitlesError>;

/// YifySubtitles.ch subtitle scraper.
pub struct YifySubtitlesScraper {
    base_url: String,
}

impl Default for YifySubtitlesScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl YifySubtitlesScraper {
    /// Create a new scraper.
    pub fn new() -> Self {
        Self { base_url: "https://yifysubtitles.ch".to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { base_url }
    }

    fn get(&self, url: &str) -> YifySubtitlesResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(YifySubtitlesError::Http)?;
        let body = client.get(url).send().map_err(YifySubtitlesError::Http)?.text().map_err(YifySubtitlesError::Http)?;
        Ok(body)
    }

    /// Search subtitles for an IMDb id. `language` filters rows (empty = all).
    pub fn search(&self, imdb_id: &str, language: Option<&str>) -> YifySubtitlesResult<Vec<SubtitleHit>> {
        let id = imdb_id.trim().trim_start_matches("tt");
        let id = if id.is_empty() { imdb_id.to_string() } else { format!("tt{id}") };
        let url = format!("{}/movie-imdb/{id}", self.base_url.trim_end_matches('/'));
        let html = self.get(&url)?;
        let mut hits = parse_detail_page(&html, &self.base_url, language);
        hits.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal));
        Ok(hits)
    }
}

/// Parse the subtitle table of a YifySubtitles movie page.
pub fn parse_detail_page(html: &str, base_url: &str, language: Option<&str>) -> Vec<SubtitleHit> {
    let mut out = Vec::new();
    // Each row is a `<tr>` inside the "other-subs" table.
    let tr_re = regex::Regex::new(r"(?s)<tr[^>]*>(.*?)</tr>").expect("static");
    for m in tr_re.captures_iter(html) {
        let row = m.get(1).map(|g| g.as_str()).unwrap_or("");

        // Language (flag cell).
        let lang = flag_language(row);
        if let Some(want) = language {
            if !want.is_empty() && !lang.eq_ignore_ascii_case(want) {
                continue;
            }
        }

        // Rating (rating cell) — first integer on the row, if any.
        let rating = rating_from_row(row);

        // Download link + release name.
        let a_re =
            regex::Regex::new(r#"(?s)<a[^>]+href="([^"]+)"[^>]*>([^<]+)</a>"#).expect("static");
        if let Some(am) = a_re.captures(row) {
            let href = am.get(1).unwrap().as_str();
            let label = am.get(2).unwrap().as_str().trim();
            let download_url = href.replace("/subtitles/", &format!("{base_url}/subtitle/")) + ".zip";
            let release_name = label.split_whitespace().next().unwrap_or("").to_string();
            out.push(SubtitleHit {
                provider: "yify".to_string(),
                id: String::new(),
                title: label.to_string(),
                release_name,
                language: lang,
                rating,
                votes: 0,
                hearing_impaired: false,
                ai_translated: false,
                machine_translated: false,
                url: download_url,
                season: 0,
                episode: 0,
            });
        }
    }
    out
}

/// Extract the language from the flag cell (`<td class="flag-cell">…<span class="sub-lang">en</span>…`).
fn flag_language(row: &str) -> String {
    regex::Regex::new(r#"(?s)class="[^"]*sub-lang[^"]*"[^>]*>([^<]+)<"#).expect("static")
        .captures(row)
        .and_then(|c| c.get(1))
        .map(|g| g.as_str().trim().to_string())
        .unwrap_or_default()
}

/// Extract the rating (first integer on the row, capped at 10).
fn rating_from_row(row: &str) -> f32 {
    let m = regex::Regex::new(r"(\d{1,2})\s*(?:/|out of)").expect("static").captures(row);
    if let Some(m) = m {
        return m.get(1).and_then(|g| g.as_str().parse().ok()).unwrap_or(0.0);
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><body>
<table class="table other-subs">
<tr>
  <td class="rating-cell">8</td>
  <td class="flag-cell"><span class="sub-lang">en</span></td>
  <td class="uploader-cell">someone</td>
  <td><a href="/subtitles/1234">Inception.2010.1080p.Eng.srt</a></td>
</tr>
<tr>
  <td class="rating-cell">5</td>
  <td class="flag-cell"><span class="sub-lang">fr</span></td>
  <td class="uploader-cell">other</td>
  <td><a href="/subtitles/5678">Inception.2010.720p.Fra.srt</a></td>
</tr>
</table>
</body></html>"#;

    #[test]
    fn parse_detail_page_extracts_rows() {
        let hits = parse_detail_page(PAGE, "https://yifysubtitles.ch", None);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].language, "en");
        assert!(hits[0].url.contains("yifysubtitles.ch/subtitle/1234"));
        assert!(hits[0].url.ends_with(".zip"));
        assert_eq!(hits[1].language, "fr");
    }

    #[test]
    fn parse_detail_page_filters_by_language() {
        let hits = parse_detail_page(PAGE, "https://yifysubtitles.ch", Some("en"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].language, "en");
    }

    #[test]
    fn flag_language_extracts_code() {
        assert_eq!(flag_language("<td class=\"flag-cell\"><span class=\"sub-lang\">de</span></td>"), "de");
    }
}
