//! OFDB scraper - German movie metadata via ofdb.de (no API key, HTML).
//!
//! Mirrors the `OfdbMovieMetadataProvider` flow of tinyMediaManager:
//! - `GET https://www.ofdb.de/suchergebnis/?<query>` for search (HTML table)
//! - `GET https://www.ofdb.de/film/<id>` for the detail page (microdata)
//! - `GET https://www.ofdb.de/film/<id>/details` for the cast/crew page
//!
//! OFDB is a German site: titles, genres and crew roles are in German and are
//! mapped/translated to the TMM core model. Parsing helpers are pure functions
//! over HTML snippets so they can be unit-tested without network access.

use tmm_core::movie::{Movie, Person, PersonType, Rating};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum OfdbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no OFDB match found for '{0}'")]
    NotFound(String),

    #[error("could not parse OFDB response: {0}")]
    Parse(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type OfdbResult<T> = std::result::Result<T, OfdbError>;

mod entities;
pub use entities::*;

/// A person kind bucket as used by the detail-page parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonKind {
    Actor,
    Director,
    Writer,
    Producer,
    Composer,
    Editor,
    Other,
}

impl PersonKind {
    fn from_role(role: &str) -> Self {
        let r = role.to_lowercase();
        if r.contains("regie") || r.contains("director") {
            PersonKind::Director
        } else if r.contains("drehbuch") || r.contains("writer") || r.contains("autor") {
            PersonKind::Writer
        } else if r.contains("produzent") || r.contains("producer") {
            PersonKind::Producer
        } else if r.contains("komponist") || r.contains("composer") || r.contains("musik") {
            PersonKind::Composer
        } else if r.contains("schnitt") || r.contains("cutter") || r.contains("editor") {
            PersonKind::Editor
        } else if r.contains("darsteller") || r.contains("sprecher") || r.contains("cast") || r.contains("actor") || r.is_empty() {
            PersonKind::Actor
        } else {
            PersonKind::Other
        }
    }
}

/// OFDB Scraper.
pub struct OfdbScraper {
    base_url: String,
}

impl Default for OfdbScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl OfdbScraper {
    /// Create a new OfdbScraper with the live ofdb.de endpoints.
    pub fn new() -> Self {
        Self { base_url: "https://www.ofdb.de/".to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { base_url }
    }

    /// GET a page as text.
    fn get(&self, url: &str) -> OfdbResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(OfdbError::Http)?;
        let body = client
            .get(url)
            .send()
            .map_err(OfdbError::Http)?
            .text()
            .map_err(OfdbError::Http)?;
        Ok(body)
    }

    #[allow(dead_code)] // helper for building absolute ofdb URLs; reserved for future use
    fn absolute(&self, path: &str) -> String {
        let p = path.trim_start_matches("./").trim_start_matches(' ');
        if p.starts_with("http") {
            p.to_string()
        } else {
            format!("{}{}", self.base_url, p.trim_start_matches('/'))
        }
    }

    /// Search movies by title on ofdb.de.
    pub fn search_movies(&self, query: &str) -> OfdbResult<Vec<OfdbSearchResult>> {
        let url = format!(
            "{}suchergebnis/?{}",
            self.base_url,
            urlencoding::encode(clean_search(query).as_str())
        );
        let html = self.get(&url)?;
        Ok(parse_search_table(&html, &self.base_url))
    }

    /// Fetch full movie details (detail page + `/details` cast page).
    pub fn get_movie(&self, ofdb_id: &str) -> OfdbResult<OfdbMovieDetails> {
        let detail_url = format!("{}film/{ofdb_id}", self.base_url);
        let html = self.get(&detail_url)?;
        let mut d = parse_detail_page(&html, ofdb_id, &self.base_url);

        // Best-effort cast/crew page (a separate request).
        if let Ok(details_html) = self.get(&format!("{}film/{ofdb_id}/details", self.base_url)) {
            d.people = parse_cast_page(&details_html);
        }
        Ok(d)
    }

    /// Scrape a movie: search by title, take the best (highest score) match,
    /// fetch details and apply them.
    pub fn scrape_movie(&self, movie: &Movie) -> OfdbResult<Movie> {
        let results = self.search_movies(&movie.title)?;
        let best = results
            .iter()
            .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
            .ok_or_else(|| OfdbError::NotFound(movie.title.clone()))?;
        let details = self.get_movie(&best.ofdb_id)?;
        Ok(apply_details_to_movie(details, movie))
    }
}

/// Remove German stopwords / articles from a search query, mirroring the Java
/// `cleanSearch` (drops "der|die|das|the|a" and punctuation).
pub fn clean_search(query: &str) -> String {
    let lowered = query.to_lowercase();
    let words = lowered
        .split_whitespace()
        .filter(|w| !matches!(*w, "der" | "die" | "das" | "the" | "a" | "an"));
    let out: Vec<&str> = words.collect();
    out.join(" ")
}

/// Parse an OFDB `suchergebnis` results `<tbody id="TabelleBody">` table.
///
/// Each row has three `<td>` cells: match % (e.g. "87%"), title (with an
/// `<a href="...film/<id>...">`) and the year.
pub fn parse_search_table(html: &str, base_url: &str) -> Vec<OfdbSearchResult> {
    let tbody = match html.split_once("id=\"TabelleBody\"") {
        Some((_, rest)) => rest,
        None => return Vec::new(),
    };

    let mut results = Vec::new();
    let row_re = regex::Regex::new(r"(?s)<tr[^>]*>(.*?)</tr>").unwrap();
    for row in row_re.captures_iter(tbody) {
        let row = &row[1];
        let td_re = regex::Regex::new(r"(?s)<td[^>]*>(.*?)</td>").unwrap();
        let mut tds = td_re.captures_iter(row).map(|c| c[1].to_string());

        // 1) match %  2) title  3) year
        let score_cell = tds.next().unwrap_or_default();
        let title_cell = match tds.next() {
            Some(t) => t,
            None => continue,
        };
        let year_cell = tds.next().unwrap_or_default();

        // link href -> ofdb id
        let href = match substr(&title_cell, r#"href="([^"]*film/\d+,[^"]*)""#) {
            Some(h) => h,
            None => continue,
        };
        let ofdb_id = match substr(&href, r"film/(\d+),") {
            Some(id) => id,
            None => continue,
        };

        // title text (first <a>'s text)
        let title = extract_first_tag_text(&title_cell, "a");
        // poster from the tooltip span's title attr (raw HTML, src='...')
        let poster = title_cell
            .split("src='")
            .nth(1)
            .and_then(|s| s.split('\'').next())
            .map(|p| format!("{}{}", base_url, p.trim_start_matches("./")));

        // match % lives in the FIRST cell (e.g. "87%")
        let score = score_cell
            .trim()
            .strip_suffix('%')
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v / 100.0)
            .unwrap_or(0.0);

        results.push(OfdbSearchResult {
            ofdb_id,
            title: remove_sortable_name(&title),
            year: parse_int(&year_cell),
            poster_url: poster,
            score,
            detail_url: if href.starts_with("http") { href.clone() } else { format!("{}{href}", base_url) },
        });
    }
    results
}

/// Parse an OFDB detail page into movie metadata.
pub fn parse_detail_page(html: &str, ofdb_id: &str, base_url: &str) -> OfdbMovieDetails {
    let mut d = OfdbMovieDetails {
        ofdb_id: ofdb_id.to_string(),
        ..Default::default()
    };

    // IMDB id: first link containing imdb.com/title/tt....
    if let Some(href) = substr(html, r#"href="([^"]*imdb\.com/title/tt\d+[^"]*)""#) {
        if let Some(digits) = substr(&href, r"title/tt(\d+)") {
            d.imdb_id = Some(format!("tt{digits}"));
        }
    }

    // Title + year: <h1 itemprop="name">Avatar - Aufbruch nach Pandora (2009)</h1>
    if let Some(raw) = attr_content(html, "itemprop=\"name\"") {
        let (title, year) = parse_title(&strip_tags(&raw));
        d.title = remove_sortable_name(&title);
        d.year = year;
    }

    // Poster: <img src="./images/film.370px/188/188514.jpg" class="img-max" itemprop="image">
    // (the `src` attribute may appear before or after the `itemprop`)
    if let Some(img_tag) = find(html, r#"(?s)<img[^>]*itemprop="image"[^>]*>"#) {
        if let Some(src) = substr(&img_tag, r#"src="([^"]+)""#) {
            d.poster_url = Some(format!("{}{}", base_url, src.trim_start_matches("./")));
        }
    }

    // Genres: <a itemprop="genre">Drama</a> (collect all)
    let re = regex::Regex::new(r#"itemprop="genre"[^>]*>([^<]+)<"#).unwrap();
    for c in re.captures_iter(html) {
        if let Some(g) = map_genre(&strip_tags(&c[1])) {
            d.genres.push(g);
        }
    }

    // Countries: <a itemprop="countryOfOrigin">Deutschland</a>
    let re = regex::Regex::new(r#"itemprop="countryOfOrigin"[^>]*>([^<]+)<"#).unwrap();
    for c in re.captures_iter(html) {
        let ct = strip_tags(&c[1]).trim().to_string();
        if !ct.is_empty() {
            d.countries.push(ct);
        }
    }

    // Rating: <span itemprop="ratingValue">8.1</span> + <meta itemprop="ratingCount" content="123">
    if let Some(raw) = substr(html, r#"itemprop="ratingValue"[^>]*>([0-9.]+)<"#) {
        d.rating = raw.parse().ok();
    }
    if let Some(raw) = substr(html, r#"itemprop="ratingCount"[^>]*content="(\d+)"#) {
        d.votes = raw.parse().ok();
    }

    // Plot: <div itemprop="description">...</div>
    if let Some(raw) = attr_content(html, "itemprop=\"description\"") {
        d.plot = strip_tags(&raw).trim().to_string();
    }

    d
}

/// Parse an OFDB `/details` page into the cast/crew list.
///
/// The page is a flat list of `<h5>` role headings and `<div class="row">`
/// person blocks. We walk both in document order: each person inherits the
/// most recent preceding role heading (Regie / Darsteller / Drehbuchautor / ...).
pub fn parse_cast_page(html: &str) -> Vec<OfdbPerson> {
    let mut people = Vec::new();
    let mut current_role = String::new();

    // Collect all h5 role headings (with their position) and all person blocks.
    let mut tokens: Vec<(usize, String)> = Vec::new();
    let h5 = regex::Regex::new(r"(?s)<h5[^>]*>([^<]+)</h5>").unwrap();
    for c in h5.captures_iter(html) {
        tokens.push((c.get(0).unwrap().start(), strip_tags(&c[1]).trim().to_string()));
    }

    let person_re =
        regex::Regex::new(r#"(?s)<div[^>]*class="[^"]*row[^"]*"[^>]*>(.*?)</div>"#).unwrap();
    for c in person_re.captures_iter(html) {
        let block = &c[1];
        let pos = c.get(0).unwrap().start();

        let name = match extract_first_tag_text(block, "h4") {
            n if !n.is_empty() => n,
            _ => continue,
        };

        let ofdb_person_id = substr(block, r#"href="[^"]*person/(\d+),[^"]*"#);

        // The role is the most recent <h5> heading before this person.
        current_role = tokens
            .iter()
            .rev()
            .find(|(p, _)| *p < pos)
            .map(|(_, r)| r.to_string())
            .unwrap_or_else(|| current_role.clone());

        let kind = PersonKind::from_role(&current_role).to_string();
        people.push(OfdbPerson {
            name,
            ofdb_person_id,
            role: current_role.clone(),
            kind,
        });
    }
    people
}

impl std::fmt::Display for PersonKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            PersonKind::Actor => "actor",
            PersonKind::Director => "director",
            PersonKind::Writer => "writer",
            PersonKind::Producer => "producer",
            PersonKind::Composer => "composer",
            PersonKind::Editor => "editor",
            PersonKind::Other => "other",
        };
        write!(f, "{s}")
    }
}

/// Find the inner text of the first `<tag>...</tag>` in `html`.
fn extract_first_tag_text(html: &str, tag: &str) -> String {
    let re = regex::Regex::new(&format!(r"(?s)<{tag}[^>]*>(.*?)</{tag}>")).unwrap();
    re.captures(html).map(|c| strip_tags(&c[1]).trim().to_string()).unwrap_or_default()
}

/// Grab the inner text of the first element with the given attribute string.
fn attr_content(html: &str, attr: &str) -> Option<String> {
    let re = regex::Regex::new(&format!(r"(?s){attr}[^>]*>(.*?)</")).unwrap();
    re.captures(html).map(|c| c[1].to_string())
}

/// Apply OFDB details to a movie, preserving local file paths.
pub fn apply_details_to_movie(details: OfdbMovieDetails, movie: &Movie) -> Movie {
    let mut m = movie.clone();
    if !details.ofdb_id.is_empty() {
        m.ids.extra.insert("ofdb".to_string(), details.ofdb_id.clone());
    }
    if let Some(id) = &details.imdb_id {
        if id.starts_with("tt") {
            m.ids.imdb_id = Some(id.clone());
        }
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if let Some(y) = details.year {
        m.year = Some(y);
    }
    if let Some(t) = details.original_title {
        if !t.is_empty() {
            m.original_title = Some(t);
        }
    }
    if !details.plot.is_empty() {
        m.plot = Some(details.plot);
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if !details.countries.is_empty() {
        m.countries = details.countries;
    }
    if let Some(r) = details.rating {
        m.ratings.push(Rating {
            source: "ofdb".to_string(),
            value: r,
            votes: details.votes,
            max_value: 10,
            ..Default::default()
        });
    }
    // Actors, directors, writers from the cast page.
    m.actors = details
        .people
        .iter()
        .filter(|p| p.kind == "actor")
        .map(|p| Person { name: p.name.clone(), role: if p.role.is_empty() { None } else { Some(p.role.clone()) }, person_type: PersonType::Actor, ..Default::default() })
        .collect();
    m.directors = details
        .people
        .iter()
        .filter(|p| p.kind == "director")
        .map(|p| Person { name: p.name.clone(), role: Some("Regie".into()), person_type: PersonType::Director, ..Default::default() })
        .collect();
    m.writers = details
        .people
        .iter()
        .filter(|p| p.kind == "writer")
        .map(|p| Person { name: p.name.clone(), role: Some("Drehbuchautor".into()), person_type: PersonType::Writer, ..Default::default() })
        .collect();
    // Poster
    if let Some(u) = &details.poster_url {
        if !u.is_empty() {
            m.poster_path = Some(std::path::PathBuf::from(u.clone()));
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE_HTML: &str = r#"
    <div><tbody id="TabelleBody">
      <tr>
        <td>87%</td>
        <td><span class="tooltipster" title="&lt;img ... src='./images/film.185px/188/188514.jpg'&gt;"><a href="https://www.ofdb.de/film/188514,Avatar-Aufbruch-nach-Pandora">Avatar - Aufbruch nach Pandora</a></span></td>
        <td>2009</td>
      </tr>
      <tr>
        <td>42%</td>
        <td><a href="https://www.ofdb.de/film/222222,Other">Some Other Movie</a></td>
        <td>2015</td>
      </tr>
    </tbody></div>
    "#;

    const DETAIL_HTML: &str = r#"
    <html>
    <head>
      <link href="https://www.imdb.com/title/tt1650833" rel="mpn:related">
      <meta itemprop="ratingCount" content="12345">
    </head>
    <body>
      <h1 itemprop="name">Avatar - Aufbruch nach Pandora (2009)</h1>
      <img src="./images/film.370px/188/188514.jpg" class="img-max" itemprop="image">
      <a itemprop="genre">Science-Fiction</a>
      <a itemprop="genre">Action</a>
      <a itemprop="countryOfOrigin">USA</a>
      <span itemprop="ratingValue">8.1</span>
      <div itemprop="description">Jake Sully flies to Pandora to mine a precious mineral.</div>
    </body>
    </html>
    "#;

    const CAST_HTML: &str = r#"
    <html><body>
      <div class="flagline-lg"></div>
      <div>
        <h5>Regie:</h5>
        <div class="row"><h4>James Cameron</h4><a href="https://www.ofdb.de/person/12345,James-Cameron">...</a></div>
        <h5>Darsteller:</h5>
        <div class="row"><h4>Sam Worthington</h4><a href="https://www.ofdb.de/person/22222,Sam-Worthington">...</a></div>
        <div class="row"><h4>Zoe Saldana</h4><a href="https://www.ofdb.de/person/33333,Zoe-Saldana">...</a></div>
        <h5>Drehbuchautor:</h5>
        <div class="row"><h4>James Cameron</h4><a href="https://www.ofdb.de/person/12345,James-Cameron">...</a></div>
      </div>
    </body></html>
    "#;

    #[test]
    fn clean_search_drops_articles() {
        assert_eq!(clean_search("Der Mann im Mond"), "mann im mond");
        assert_eq!(clean_search("The Matrix"), "matrix");
        assert_eq!(clean_search("Inception"), "inception");
    }

    #[test]
    fn parse_search_table_rows() {
        let base = "https://www.ofdb.de/";
        let r = parse_search_table(TABLE_HTML, base);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].ofdb_id, "188514");
        assert_eq!(r[0].title, "Avatar - Aufbruch nach Pandora");
        assert_eq!(r[0].year, Some(2009));
        assert!((r[0].score - 0.87_f64).abs() < 0.0001);
        assert!(r[0].poster_url.is_some());
        assert_eq!(r[1].ofdb_id, "222222");
        assert!((r[1].score - 0.42_f64).abs() < 0.0001);
    }

    #[test]
    fn parse_detail_page_fields() {
        let d = parse_detail_page(DETAIL_HTML, "188514", "https://www.ofdb.de/");
        assert_eq!(d.ofdb_id, "188514");
        assert_eq!(d.imdb_id.as_deref(), Some("tt1650833"));
        assert_eq!(d.title, "Avatar - Aufbruch nach Pandora");
        assert_eq!(d.year, Some(2009));
        assert!(d.poster_url.as_deref().unwrap().contains("188514.jpg"));
        assert_eq!(d.genres, vec!["Science Fiction".to_string(), "Action".to_string()]);
        assert_eq!(d.countries, vec!["USA".to_string()]);
        assert!((d.rating.unwrap() - 8.1_f32).abs() < 0.001);
        assert_eq!(d.votes, Some(12345));
        assert!(d.plot.contains("Pandora"));
    }

    #[test]
    fn parse_cast_page_people() {
        let p = parse_cast_page(CAST_HTML);
        assert!(!p.is_empty());
        // The director (Regie group) should be tagged as director.
        assert!(p.iter().any(|x| x.name == "James Cameron" && x.kind == "director"));
        assert!(p.iter().any(|x| x.name == "Sam Worthington" && x.kind == "actor"));
        assert!(p.iter().any(|x| x.name == "Zoe Saldana" && x.kind == "actor"));
        // Person ids extracted.
        assert!(p.iter().any(|x| x.name == "James Cameron" && x.ofdb_person_id.as_deref() == Some("12345")));
    }

    #[test]
    fn apply_details_fills_movie_fields() {
        let mut d = parse_detail_page(DETAIL_HTML, "188514", "https://www.ofdb.de/");
        d.people = parse_cast_page(CAST_HTML);
        let mut movie = Movie::new();
        movie.title = "avatar".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/avatar.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.extra.get("ofdb").map(String::as_str), Some("188514"));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1650833"));
        assert_eq!(m.title, "Avatar - Aufbruch nach Pandora");
        assert_eq!(m.year, Some(2009));
        assert!(m.genres.contains(&"Action".to_string()));
        assert!(m.countries.contains(&"USA".to_string()));
        assert!(m.ratings.iter().any(|r| r.source == "ofdb" && (r.value - 8.1_f32).abs() < 0.001));
        assert!(m.actors.iter().any(|a| a.name == "Sam Worthington"));
        assert!(m.directors.iter().any(|a| a.name == "James Cameron"));
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/avatar.mkv")));
    }

    /// Live smoke test against ofdb.de (needs network).
    #[test]
    #[ignore]
    fn live_search_and_movie() {
        let s = OfdbScraper::new();
        let results = s.search_movies("Avatar").unwrap();
        assert!(!results.is_empty());
        let d = s.get_movie(&results[0].ofdb_id).unwrap();
        assert!(!d.title.is_empty());
    }
}
