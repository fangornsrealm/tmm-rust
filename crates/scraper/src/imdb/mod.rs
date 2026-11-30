//! IMDb scraper - movie + TV search and details via the web site.
//!
//! Mirrors the `ImdbMovieMetadataProvider` / `ImdbTvShowMetadataProvider` flow
//! of tinyMediaManager, which searches `https://www.imdb.com/find/?q=…` and
//! reads details from the `https://www.imdb.com/title/tt…` page. The site is
//! server-rendered Next.js HTML carrying an embedded `__NEXT_DATA__` JSON blob
//! that we parse for search, and plain HTML (microdata / JSON-LD) for details.
//!
//! Parsing is split into pure functions over the raw HTML/JSON strings so it
//! can be unit-tested without network access.

use regex::Regex;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ImdbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no IMDb match found for '{0}'")]
    NotFound(String),

    #[error("IMDb error: {0}")]
    Api(String),
}

pub type ImdbResult<T> = std::result::Result<T, ImdbError>;

mod entities;
pub use entities::*;

/// IMDb Scraper (no API key required; searches the public site).
pub struct ImdbScraper {
    base_url: String,
}

impl Default for ImdbScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl ImdbScraper {
    /// Create a new ImdbScraper against the live site.
    pub fn new() -> Self {
        Self { base_url: "https://www.imdb.com".to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { base_url }
    }

    fn get(&self, url: &str) -> ImdbResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (X11; Linux x86_64; tinyMediaManager)")
            .build()
            .map_err(ImdbError::Http)?;
        let body = client
            .get(url)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .map_err(ImdbError::Http)?
            .text()
            .map_err(ImdbError::Http)?;
        Ok(body)
    }

    /// Search for movies / TV shows by title using the fuzzy `/find` endpoint.
    pub fn search(&self, query: &str, kind: Option<&str>) -> ImdbResult<Vec<ImdbSearchResult>> {
        let q = urlencoding::encode(query.trim());
        let url = format!("{}/find/?q={}", self.base_url.trim_end_matches('/'), q);
        let html = self.get(&url)?;
        let mut results = parse_find_page(&html);
        if let Some(kind) = kind.filter(|k| !k.is_empty()) {
            results.retain(|r| r.kind.starts_with(kind));
        }
        results.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal));
        Ok(results)
    }

    /// Fetch the detail page for an IMDb id (`tt…`).
    pub fn get_details(&self, id: &str) -> ImdbResult<ImdbDetails> {
        let clean = id.trim().trim_start_matches("tt");
        let id = if clean.is_empty() { id.to_string() } else { format!("tt{clean}") };
        let url = format!("{}/title/{id}/", self.base_url.trim_end_matches('/'));
        let html = self.get(&url)?;
        Ok(parse_detail_page(&html, &id))
    }

    /// Scrape a movie: search by title, pick the best movie-kind match, fetch
    /// details and apply them to the `Movie`.
    pub fn scrape_movie(
        &self,
        movie: &tmm_core::movie::Movie,
    ) -> ImdbResult<tmm_core::movie::Movie> {
        let results = self.search(&movie.title, Some("movie"))?;
        let best = results
            .into_iter()
            .max_by(|a, b| a.rating.partial_cmp(&b.rating).unwrap_or(std::cmp::Ordering::Equal))
            .ok_or_else(|| ImdbError::NotFound(movie.title.clone()))?;
        let d = self.get_details(&best.id)?;
        Ok(apply_details_to_movie(d, movie))
    }
}

/// Extract the JSON blob of the `<script id="__NEXT_DATA__" …>…</script>` tag.
/// Returns `None` when the tag is absent.
pub fn extract_next_data(html: &str) -> Option<String> {
    let re =
        Regex::new(r#"(?s)id="__NEXT_DATA__"[^>]*?>(.*?)</script>"#).expect("static regex compiles");
    let cap = re.captures(html)?;
    Some(cap.get(1)?.as_str().to_string())
}

fn json_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!(r#""{}"\s*:\s*"([^"]*)""#, regex::escape(key));
    let Ok(re) = Regex::new(&pattern) else { return None };
    let cap = re.captures(json)?;
    Some(cap.get(1)?.as_str())
}

fn json_number(json: &str, key: &str) -> Option<f64> {
    let pattern = format!(r#""{}"\s*:\s*(-?\d+\.?\d*)"#, regex::escape(key));
    let Ok(re) = Regex::new(&pattern) else { return None };
    let cap = re.captures(json)?;
    cap.get(1)?.as_str().parse().ok()
}

/// Parse an IMDb `/find/?q=…` page (the embedded `__NEXT_DATA__` JSON) into
/// search hits. Tolerant of the two shapes (`titleResults.results` and
/// `searchResults.titleResults.titleListItems`).
pub fn parse_find_page(html: &str) -> Vec<ImdbSearchResult> {
    let Some(json) = extract_next_data(html) else {
        return Vec::new();
    };
    // Split the JSON into one block per result item (delimited by `"id":"tt…"`).
    let Ok(id_re) = Regex::new(r#""id"\s*:\s*"(tt\d+)""#) else {
        return Vec::new();
    };
    let id_spans: Vec<usize> = id_re.find_iter(&json).map(|m| m.start()).collect();

    let mut out = Vec::new();
    for (i, start) in id_spans.iter().enumerate() {
        let end = id_spans.get(i + 1).copied().unwrap_or(json.len());
        let block = &json[*start..end];
        let id = id_re.captures(block).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()).unwrap_or_default();
        let title = json_field(block, "title").unwrap_or_default().to_string();
        let kind = json_field(block, "kindLabel").unwrap_or_else(|| json_field(block, "kind").unwrap_or_default()).to_string();
        let year = json_number(block, "year").unwrap_or(0.0) as i32;
        let rating = json_number(block, "rating").unwrap_or(0.0) as f32;
        let poster = json_field(block, "src").unwrap_or_default().to_string();
        let overview = json_field(block, "originalTitle").unwrap_or_default().to_string();
        out.push(ImdbSearchResult { id, title, year, kind, rating, poster_url: poster, overview });
    }
    out
}

/// Parse an IMDb detail page into normalized details. Tries the embedded
/// `__NEXT_DATA__` JSON first, then falls back to HTML microdata / meta tags.
pub fn parse_detail_page(html: &str, id: &str) -> ImdbDetails {
    let mut d = ImdbDetails { id: id.to_string(), ..Default::default() };

    if let Some(json) = extract_next_data(html) {
        d.title = json_field(&json, "title").unwrap_or_default().to_string();
        d.original_title = json_field(&json, "originalTitle").unwrap_or_default().to_string();
        d.year = json_field(&json, "releaseYear").and_then(|y| y.parse().ok()).unwrap_or(0);
        d.release_date = json_field(&json, "releaseDate").unwrap_or_default().to_string();
        d.plot = json_field(&json, "plotText").unwrap_or_default().to_string();
        d.rating = json_number(&json, "rating").unwrap_or(0.0) as f32;
        d.votes = json_number(&json, "votes").unwrap_or(0.0) as u64;
        d.tagline = json_field(&json, "tagline").unwrap_or_default().to_string();
    }

    // HTML fallback / supplement for fields the JSON may not expose.
    if d.title.is_empty() {
        d.title = first_capture(html, &[
            r#"<meta[^>]+property="og:title"[^>]+content="([^"]*)""#,
            r#"<title>(.*?) - IMDb</title>"#,
        ])
        .unwrap_or_default();
    }
    if d.plot.is_empty() {
        d.plot = first_capture(html, &[
            r#"<meta[^>]+property="og:description"[^>]+content="([^"]*)""#,
            r#"id="plot"[^>]*>([^<]+)<"#,
        ])
        .map(|s| strip_html(&s))
        .unwrap_or_default();
    }
    if d.year == 0 {
        d.year = first_capture(html, &[
            r#"<meta[^>]+itemprop="datePublished"[^>]+content="(\d{4})"#,
            r#"(?:Full cast|Watch)\s*(\d{4})"#,
        ])
        .and_then(|y| y.parse().ok())
        .unwrap_or(0);
    }
    if d.rating <= 0.0 {
        d.rating = first_capture(html, &[
            r#"itemprop="ratingValue"[^>]+content="([0-9.]+)"#,
        ])
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    }
    if d.actors.is_empty() {
        d.actors = parse_cast(html);
    }
    d
}

/// Try each pattern in order and return the first capture group found.
fn first_capture<'a>(html: &'a str, patterns: &[&str]) -> Option<String> {
    for p in patterns {
        let Ok(re) = Regex::new(p) else { continue };
        if let Some(cap) = re.captures(html) {
            if let Some(g) = cap.get(1) {
                return Some(g.as_str().to_string());
            }
        }
    }
    None
}

/// Extract the "Top Cast" / credited actor names from the detail page HTML.
pub fn parse_cast(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(re) = Regex::new(r#"<a[^>]+href="(/name/nm\d+/[^"]*)"[^>]*>([^<]+)</a>"#) else {
        return out;
    };
    for m in re.captures_iter(html) {
        let name = m.get(2).map(|g| g.as_str().trim().to_string()).unwrap_or_default();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Strip HTML tags: `<br>` / `</p>` become newlines, other tags are removed.
pub fn strip_html(s: &str) -> String {
    let re_br = Regex::new(r"(?i)<br\s*/?>|</p>").unwrap();
    let s = re_br.replace_all(s, "\n");
    let re_tag = Regex::new(r"<[^>]+>").unwrap();
    let s = re_tag.replace_all(&s, "");
    s.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Apply IMDb details onto a `Movie` (filling empty fields, mirroring how the
/// Java applies `MediaMetadata`).
pub fn apply_details_to_movie(d: ImdbDetails, movie: &tmm_core::movie::Movie) -> tmm_core::movie::Movie {
    use tmm_core::movie::{Person, PersonType, Rating};
    let mut m = movie.clone();
    m.ids.imdb_id = Some(d.id.clone());
    if m.title.is_empty() {
        m.title = d.title.clone();
        m.sort_title = d.title.clone();
    }
    if m.original_title.is_none() && !d.original_title.is_empty() {
        m.original_title = Some(d.original_title.clone());
    }
    if m.year.is_none() && d.year > 0 {
        m.year = Some(d.year);
    }
    if m.plot.is_none() && !d.plot.is_empty() {
        m.plot = Some(d.plot.clone());
    }
    if m.tagline.is_none() && !d.tagline.is_empty() {
        m.tagline = Some(d.tagline.clone());
    }
    if m.mpaa.is_none() && !d.mpaa.is_empty() {
        m.mpaa = Some(d.mpaa.clone());
    }
    if m.studio.is_none() && !d.studio.is_empty() {
        m.studio = Some(d.studio.clone());
    }
    if m.directors.is_empty() {
        m.directors = d
            .directors
            .into_iter()
            .map(|name| Person { name, person_type: PersonType::Director, ..Default::default() })
            .collect();
    }
    if m.actors.is_empty() {
        m.actors = d
            .actors
            .into_iter()
            .map(|name| Person { name, person_type: PersonType::Actor, ..Default::default() })
            .collect();
    }
    if d.rating > 0.0 {
        m.ratings.push(Rating { source: "IMDb".to_string(), value: d.rating, votes: Some(d.votes as u32), user: false, max_value: 10 });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIND_HTML: &str = r#"<html><head>
<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"titleResults":{"results":[
 {"id":"tt0111161","title":"The Shawshank Redemption","year":1994,"kindLabel":"movie","originalTitle":"The Shawshank Redemption","src":"https://m.media-amazon.com/images/M/xxx.jpg","rating":9.3},
 {"id":"tt0468569","title":"The Dark Knight","year":2008,"kindLabel":"movie","originalTitle":"The Dark Knight","src":"https://m.media-amazon.com/images/M/yyy.jpg","rating":9.0}
]}}}}</script>
</head><body></body></html>"#;

    #[test]
    fn extract_next_data_finds_json_blob() {
        let json = extract_next_data(FIND_HTML).expect("should find __NEXT_DATA__");
        assert!(json.contains("titleResults"));
        assert!(json.contains("tt0111161"));
    }

    #[test]
    fn parse_find_page_returns_hits() {
        let r = parse_find_page(FIND_HTML);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "tt0111161");
        assert_eq!(r[0].title, "The Shawshank Redemption");
        assert_eq!(r[0].year, 1994);
        assert!(r[0].rating > 9.0);
        assert!(r[0].poster_url.starts_with("https://"));
        assert_eq!(r[1].id, "tt0468569");
    }

    #[test]
    fn parse_find_page_handles_no_next_data() {
        assert!(parse_find_page("<html><body>no json</body></html>").is_empty());
    }

    const DETAIL_HTML: &str = r#"<html><head>
<meta property="og:title" content="The Shawshank Redemption (1994)"/>
<meta property="og:description" content="Two imprisoned men bond over a number of years."/>
<meta itemprop="datePublished" content="1994-09-14"/>
</head><body>
<span itemprop="ratingValue" content="9.3"></span>
<div class="ipl-creative-credit-group-Desktop"><a href="/name/nm0000129/">Morgan Freeman</a></div>
<div class="ipl-creative-credit-group-Desktop"><a href="/name/nm0000158/">Tim Robbins</a></div>
</body></html>"#;

    #[test]
    fn parse_detail_page_extracts_core_fields() {
        let d = parse_detail_page(DETAIL_HTML, "tt0111161");
        assert_eq!(d.id, "tt0111161");
        assert!(d.title.to_lowercase().contains("shawshank"));
        assert!(d.rating >= 9.0);
        assert!(!d.plot.is_empty());
        assert!(!d.actors.is_empty());
        assert!(d.actors.iter().any(|a| a.contains("Freeman")));
    }

    #[test]
    fn strip_html_removes_tags_and_br() {
        assert_eq!(strip_html("a<br />b"), "a\nb");
        assert_eq!(strip_html("a<i>b</i>"), "ab");
    }

    #[test]
    fn apply_details_to_movie_fills_fields() {
        let m = tmm_core::movie::Movie::default();
        let d = ImdbDetails {
            id: "tt0111161".into(),
            title: "The Shawshank Redemption".into(),
            year: 1994,
            rating: 9.3,
            votes: 2_900_000,
            actors: vec!["Morgan Freeman".into()],
            ..Default::default()
        };
        let out = apply_details_to_movie(d, &m);
        assert_eq!(out.ids.imdb_id.as_deref(), Some("tt0111161"));
        assert_eq!(out.title, "The Shawshank Redemption");
        assert_eq!(out.year, Some(1994));
        assert!(out.ratings.iter().any(|r| r.source == "IMDb"));
    }
}
