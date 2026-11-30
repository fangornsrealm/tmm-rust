//! HD-Trailers.net trailer scraper (movies).
//!
//! Mirrors the `HdTrailersNetMovieTrailerProvider` of tinyMediaManager:
//! - the "API key" is actually the base URL of the site (Java stores the full
//!   prefix there, e.g. `https://www.hd-trailers.net/movies/en/`);
//! - a movie is looked up by slugifying its title
//!   (`[^a-zA-Z0-9]` → `-`, collapse `-`, lowercase) and fetching
//!   `{base}{slug}/`;
//! - trailers are rows with `itemprop="trailer"`, each holding a title, a date
//!   and one or more resolution links (`bottomTableResolution`);
//! - a `yahoo-redir.php?id=…&resolution=…` link is resolved through Yahoo's
//!   video API (`/v1/video/sapi/streams/{id}`).
//!
//! The HTML → trailer parse and the slugify are pure functions so they can be
//! unit-tested offline.

use regex::Regex;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum HdTrailersNetError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no trailer found for '{0}'")]
    NotFound(String),

    #[error("HD-Trailers.net error: {0}")]
    Api(String),
}

pub type HdTrailersNetResult<T> = std::result::Result<T, HdTrailersNetError>;

mod entities;
pub use entities::*;

const YAHOO_API: &str = "https://video.media.yql.yahoo.com/v1/video/sapi";

/// HD-Trailers.net trailer scraper.
pub struct HdTrailersNetScraper {
    /// The site base URL (Java stores the full prefix in the "API key").
    base_url: String,
}

impl HdTrailersNetScraper {
    /// Create a new scraper. `base_url` is the site prefix, e.g.
    /// `https://www.hd-trailers.net/movies/en/`.
    pub fn new(base_url: impl Into<String>) -> Self {
        Self { base_url: base_url.into() }
    }

    fn get(&self, url: &str) -> HdTrailersNetResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(HdTrailersNetError::Http)?;
        let body = client.get(url).send().map_err(HdTrailersNetError::Http)?.text().map_err(HdTrailersNetError::Http)?;
        Ok(body)
    }

    /// Fetch trailers for a movie (by title). The title is slugified and
    /// appended to the base URL.
    pub fn get_trailers(&self, title: &str) -> HdTrailersNetResult<Vec<HdTrailersTrailer>> {
        let slug = slugify(title);
        let url = format!("{}{}{}", self.base_url.trim_end_matches('/'), if self.base_url.ends_with('/') { "" } else { "/" }, slug);
        let html = self.get(&url)?;
        let mut trailers = parse_trailers(&html);
        trailers.retain(|t| !t.url.is_empty() && !t.name.is_empty());
        Ok(trailers)
    }

    /// Resolve a `yahoo-redir` URL to a direct stream URL via Yahoo's API.
    pub fn resolve_yahoo(&self, id: &str, quality: &str) -> HdTrailersNetResult<String> {
        let q = quality.replace('p', "").replace("480", "540");
        let url = format!("{YAHOO_API}/streams/{id}?cprotocol=http&format=mp4");
        let body = self.get(&url)?;
        // Best-effort: find the matching stream height and its host/path.
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else {
            return Ok(String::new());
        };
        let Some(media) = json.pointer("/query/results/mediaObj").and_then(|m| m.get(0)) else {
            return Ok(String::new());
        };
        if let Some(streams) = media.get("streams").and_then(|s| s.as_array()) {
            for s in streams {
                let h = s.get("height").and_then(|h| h.as_i64()).unwrap_or(0);
                if h.to_string() == q {
                    let host = s.get("host").and_then(|h| h.as_str()).unwrap_or("");
                    let path = s.get("path").and_then(|p| p.as_str()).unwrap_or("");
                    return Ok(format!("{host}{path}"));
                }
            }
        }
        Ok(String::new())
    }
}

/// Slugify a title the way the Java provider does: replace every
/// non-alphanumeric with `-`, collapse runs of `-`, lowercase.
pub fn slugify(title: &str) -> String {
    let s: String = title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let mut out = String::new();
    let mut prev_dash = false;
    for c in s.chars() {
        if c == '-' {
            if !prev_dash {
                out.push('-');
            }
            prev_dash = true;
        } else {
            out.push(c.to_ascii_lowercase());
            prev_dash = false;
        }
    }
    out
}

/// Derive the provider/source name from a trailer URL (mirrors the Java
/// `getProviderFromUrl`).
pub fn provider_from_url(url: &str) -> String {
    let u = url.to_lowercase();
    if u.contains("youtube.com") || u.contains("youtu.be") {
        "youtube".to_string()
    } else if u.contains("hd-trailers.net") {
        "hdtrailers".to_string()
    } else if u.contains("mtv.com") {
        "mtv".to_string()
    } else if u.contains("ign.com") {
        "ign".to_string()
    } else {
        "unknown".to_string()
    }
}

/// Parse the trailers table of an HD-Trailers.net movie page.
pub fn parse_trailers(html: &str) -> Vec<HdTrailersTrailer> {
    let mut out = Vec::new();
    // Split into rows: each trailer is `<tr …itemprop="trailer" …>…</tr>`.
    // The trailer's fields (date, name, resolution links) sit between one such
    // start tag and the next.
    let start_re = Regex::new(r#"<tr[^>]*itemprop="trailer"[^>]*>"#).expect("static");
    let mut rows: Vec<&str> = vec![];
    let mut rest = html;
    while let Some(m) = start_re.find(rest) {
        let after = &rest[m.end()..];
        if let Some(next) = start_re.find(after) {
            rows.push(&after[..next.start()]);
        } else {
            rows.push(after);
        }
        rest = after;
    }
    for row in &rows {
        let date = capture(row, r#"(?s)<td[^>]+class="[^"]*bottomTableDate[^"]*"[^>]*>\s*([^<]+?)\s*<"#);
        let title = capture(row, r#"(?s)<td[^>]+class="[^"]*bottomTableName[^"]*"[^>]*>\s*<span[^>]*>\s*([^<]+?)\s*<"#);
        let name = if title.trim().is_empty() {
            String::new()
        } else if date.trim().is_empty() {
            title.clone()
        } else {
            format!("{title} ({date})")
        };

        let link_re =
            Regex::new(r#"(?s)<[^>]+class="[^"]*bottomTableResolution[^"]*"[^>]*>.*?<a[^>]+href="([^"]+)"[^>]*>([^<]*)"#).expect("static");
        for lm in link_re.captures_iter(row) {
            let href = lm.get(1).unwrap().as_str();
            let quality = lm.get(2).map(|g| g.as_str().trim().to_string()).unwrap_or_default();

            let (provider, resolved, keep) = if href.contains("yahoo-redir") {
                // A redirect link: keep it flagged so the caller can resolve it
                // via `resolve_yahoo` using the `id` we stored in `url`.
                let id = capture(href, r"id=([^&]+)");
                ("yahoo".to_string(), id, true)
            } else {
                let p = provider_from_url(href);
                let keep = p != "XXX";
                (p, href.to_string(), keep)
            };
            if !keep {
                continue;
            }
            out.push(HdTrailersTrailer { name: name.clone(), date: date.clone(), quality, url: resolved, provider });
        }
    }
    out
}

/// Return capture group 1 of `pattern` in `s`, or `""`.
fn capture(s: &str, pattern: &str) -> String {
    Regex::new(pattern).ok().and_then(|re| re.captures(s)).and_then(|c| c.get(1)).map(|g| g.as_str().trim().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_normalizes_title() {
        assert_eq!(slugify("The Dark Knight"), "the-dark-knight");
        assert_eq!(slugify("Inception 2: Revenge"), "inception-2-revenge");
        assert_eq!(slugify("a--b  c"), "a-b-c");
    }

    #[test]
    fn provider_from_url_classifies_sources() {
        assert_eq!(provider_from_url("https://www.youtube.com/watch?v=x"), "youtube");
        assert_eq!(provider_from_url("https://www.hd-trailers.net/xxx"), "hdtrailers");
        assert_eq!(provider_from_url("https://random.example.com"), "unknown");
    }

    const MOVIE_HTML: &str = r#"<table>
<tr itemprop="trailer">
  <td class="bottomTableDate">2010-07-15</td>
  <td class="bottomTableName"><span>Trailer</span></td>
  <div class="bottomTableResolution">
    <span>480p</span>
    <a href="https://www.hd-trailers.net/video/en/xxx/480">480</a>
  </div>
</tr>
</table>"#;

    #[test]
    fn parse_trailers_extracts_rows() {
        let t = parse_trailers(MOVIE_HTML);
        assert!(!t.is_empty());
        assert!(t[0].name.contains("Trailer"));
        assert!(!t[0].date.is_empty());
        assert!(t[0].url.contains("hd-trailers.net"));
        assert_eq!(t[0].provider, "hdtrailers");
    }
}
