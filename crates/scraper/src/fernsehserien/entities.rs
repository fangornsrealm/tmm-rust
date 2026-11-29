//! Fernsehserien.de (Fernsehserien) — German TV-show database, scraped from
//! HTML (no API key). Mirrors the `FernsehserienTvShowMetadataProvider` of
//! tinyMediaManager.
//!
//! Endpoints:
//! - `GET https://www.fernsehserien.de/suche/<query>` — search results
//!   (a `<ul class="suchergebnisse">` of `<li class="sendung ...">` items)
//! - `GET https://www.fernsehserien.de/<show>` — show detail page
//!   (og:title / serie-produktionsjahre / description / genrepillen /
//!   countryOfOrigin / alternateName / external id links)
//! - `GET https://www.fernsehserien.de/<show>/episodenguide` — the episode
//!   guide (one page for the whole show; `<itemprop name="&#34;containsSeason&#34;">` blocks)
//!
//! Parsing is split into pure functions over HTML snippets so it can be
//! unit-tested without network access.

use regex::Regex;

/// A search result from the Fernsehserien `suche` page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FsSearchResult {
    /// The show's relative URL (e.g. `sherlock` or `the-office`).
    pub show_path: String,
    pub title: String,
    /// The year, if known.
    pub year: Option<i32>,
    /// Poster URL, if available.
    pub poster_url: Option<String>,
    /// Whether this result is a TV show (`sendung`) as opposed to a movie
    /// (`film`).
    pub is_show: bool,
}

/// A single episode from the `/episodenguide` page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FsEpisode {
    /// The Fernsehserien episode id (`data-episode-id`).
    pub episode_id: Option<String>,
    pub season: i32,
    pub episode: i32,
    pub title: String,
    /// Original title (for dubs), if known.
    pub original_title: Option<String>,
    /// Release date as a "dd.mm.yyyy" string, empty if unknown.
    pub airdate: String,
}

/// Normalized Fernsehserien show details.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FsShowDetails {
    pub show_path: String,
    pub title: String,
    pub year: Option<i32>,
    pub year_end: Option<i32>,
    pub original_title: Option<String>,
    pub original_language: Option<String>,
    pub plot: String,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub poster_url: Option<String>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
    pub tvmaze_id: Option<String>,
    pub episodes: Vec<FsEpisode>,
}

/// Extract the first capture group of `pattern` from `haystack`, or `None`.
pub fn substr(haystack: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    Some(re.captures(haystack)?.get(1)?.as_str().to_string())
}

/// Return the full (group 0) match of `pattern` in `haystack`, or `None`.
pub fn find(haystack: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    Some(re.find(haystack)?.as_str().to_string())
}

/// Remove inline HTML tags and decode common entities.
pub fn strip_tags(s: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    re.replace_all(s, "")
        .to_string()
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

/// Parse the Fernsehserien search-results page (`/suche/<query>`).
///
/// Only TV-show results (`<li class="sendung ...">`) are returned; movie
/// results (`<li class="film ...">`) are skipped (the caller may request them
/// separately if desired).
pub fn parse_search(html: &str, base_url: &str) -> Vec<FsSearchResult> {
    let mut out = Vec::new();

    let ul = match find(html, r#"(?s)<ul[^>]*class="suchergebnisse"[^>]*>(.*?)(</ul>|$)"#) {
        Some(ul) => ul,
        None => return out,
    };

    let li_re = Regex::new(r#"(?s)<li[^>]*class="([^"]*)"[^>]*>(.*?)</li>"#).unwrap();
    for li in li_re.captures_iter(&ul) {
        let classes = &li[1];
        let body = &li[2];
        let is_show = classes.contains("sendung");
        let is_film = classes.contains("film");
        if !is_show && is_film {
            continue; // skip movie results
        }

        // title + href from the first <a>
        let title = substr(body, r#"<a[^>]*title="([^"]*)""#).unwrap_or_default();
        let href = substr(body, r#"<a[^>]*href="([^"]*)""#).unwrap_or_default();
        let show_path = href
            .trim_start_matches("./")
            .trim_start_matches('/')
            .to_string();

        // year from any <dd> that contains a 4-digit number (first one wins, e.g. "2010 – 2017")
        let year = body
            .split("<dd")
            .filter_map(|seg| seg.split("</dd>").next())
            .find_map(|seg| {
                let re = Regex::new(r"(\d{4})").ok()?;
                re.find(seg).map(|m| m.as_str().parse::<i32>().ok())
            })
            .flatten();

        // poster from <div data-src="...">
        let poster = substr(body, r#"data-src="([^"]*)""#)
            .map(|p| format!("{}{}", base_url, p.trim_start_matches("./")));

        out.push(FsSearchResult {
            show_path,
            title,
            year,
            poster_url: poster,
            is_show,
        });
    }
    out
}

/// Parse a Fernsehserien show detail page.
pub fn parse_show(html: &str, show_path: &str) -> FsShowDetails {
    let mut d = FsShowDetails {
        show_path: show_path.to_string(),
        ..Default::default()
    };

    // title + year: <meta name="title" content="Sherlock (2010)">
    if let Some(raw) = substr(html, r#"<meta[^>]*name="title"[^>]*content="([^"]*)""#)
        .or_else(|| substr(html, r#"<meta[^>]*property="og:title"[^>]*content="([^"]*)""#))
    {
        let raw = strip_tags(&raw);
        let (title, year) = split_title_year(&raw);
        d.title = title;
        d.year = year;
    }

    // year range: <div class="serie-produktionsjahre">2006–2013</div>
    if let Some(ytext) = substr(html, r#"class="serie-produktionsjahre"[^>]*>([^<]*)<"#) {
        let parts: Vec<&str> = ytext.split(|c: char| !c.is_ascii_digit()).collect();
        if let Some(first) = parts.iter().find(|p| p.len() == 4) {
            if let Ok(y) = first.parse() {
                d.year = Some(y);
            }
        }
        if let Some(second) = parts.iter().skip(1).find(|p| p.len() == 4) {
            if let Ok(y) = second.parse() {
                d.year_end = Some(y);
            }
        }
    }

    // original title: <meta itemprop="alternateName" content="..."> or <...>text
    if let Some(ot) = substr(html, r#"<meta[^>]*itemprop="alternateName"[^>]*content="([^"]*)""#) {
        d.original_title = Some(strip_tags(&ot));
    } else if let Some(ot) = substr(html, r#"itemprop="alternateName"[^>]*>([^<]+)<"#) {
        d.original_title = Some(strip_tags(&ot).trim().to_string());
    }

    // original language: <meta itemprop="inLanguage" content="en">
    if let Some(l) = substr(html, r#"<meta[^>]*itemprop="inLanguage"[^>]*content="([^"]*)""#) {
        d.original_language = Some(l);
    }

    // countries: <meta itemprop="countryOfOrigin" title="Germany">
    let re = Regex::new(r#"<meta[^>]*itemprop="countryOfOrigin"[^>]*title="([^"]*)""#).unwrap();
    for c in re.captures_iter(html) {
        d.countries.push(strip_tags(&c[1]));
    }

    // plot: <div itemprop="description">...</div>
    if let Some(raw) = substr(html, r#"(?s)<div[^>]*itemprop="description"[^>]*>(.*?)</div>"#) {
        d.plot = strip_tags(&raw).trim().to_string();
    }

    // genres: <ul class="genrepillen"><li>Kriminal</li>...</ul>
    if let Some(genres_block) = find(html, r#"(?s)<ul[^>]*class="genrepillen"[^>]*>(.*?)</ul>"#) {
        let re = Regex::new(r#"<li[^>]*>([^<]+)</li>"#).unwrap();
        for c in re.captures_iter(&genres_block) {
            d.genres.push(strip_tags(&c[1]).trim().to_string());
        }
    }

    // poster: the first <img> in the plot figure or on the page
    if let Some(src) = substr(html, r#"<figure[^>]*>.*?<img[^>]*src="([^"]+)""#)
        .or_else(|| substr(html, r#"<img[^>]*class="poster"[^>]*src="([^"]+)""#))
    {
        d.poster_url = Some(src);
    }

    // external ids: <a href="https://www.imdb.com/title/tt....">, /title/... (tvdb), /show/... (tvmaze)
    if let Some(digits) = substr(html, r#"href="[^"]*imdb\.com/title/tt(\d+)[^"]*""#) {
        d.imdb_id = Some(format!("tt{digits}"));
    }
    if let Some(id) = substr(html, r#"href="[^"]*thetvdb\.com/series/(\d+)[^"]*""#)
        .or_else(|| substr(html, r#"href="[^"]*thetvdb\.com/title/(\d+)[^"]*""#))
    {
        d.tvdb_id = Some(id);
    }
    if let Some(id) = substr(html, r#"href="[^"]*tvmaze\.com/shows/(\d+)[^"]*""#) {
        d.tvmaze_id = Some(id);
    }

    d
}

/// Parse a Fernsehserien `/episodenguide` page into episodes (flattened).
pub fn parse_episode_guide(html: &str) -> Vec<FsEpisode> {
    let mut out = Vec::new();

    // Split into season blocks on the containsSeason markers.
    let season_blocks: Vec<&str> = html
        .split("itemprop=\"containsSeason\"")
        .collect();

    for block in season_blocks.iter().skip(1) {
        // season number
        let season_no = substr(block, r#"<meta[^>]*itemprop="seasonNumber"[^>]*content="(\d+)"#)
            .or_else(|| substr(block, r#"itemprop="seasonNumber"[^>]*>(\d+)<"#))
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);

        // split into episode blocks
        let ep_blocks: Vec<&str> = block
            .split("itemprop=\"episode\"")
            .collect();
        for e in ep_blocks.iter().skip(1) {
            let episode_id = substr(e, r#"data-episode-id="([^"]*)""#);
            let episode_no = substr(e, r#"<meta[^>]*itemprop="episodeNumber"[^>]*content="(\d+)"#)
                .or_else(|| substr(e, r#"itemprop="episodeNumber"[^>]*>(\d+)<"#))
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);

            let title = substr(e, r#"<meta[^>]*itemprop="name"[^>]*content="([^"]*)""#)
                .or_else(|| substr(e, r#"itemprop="name"[^>]*>([^<]+)<"#))
                .map(|t| strip_tags(&t).trim().to_string())
                .unwrap_or_default();

            let airdate = substr(e, r#"role="cell"[^>]*>\s*([0-9]{2}[.][0-9]{2}[.][0-9]{4})"#)
                .or_else(|| substr(e, r#"role="cell"[^>]*>\s*([0-9]{2}\s+\w{3}\s+[0-9]{4})"#))
                .unwrap_or_default();

            out.push(FsEpisode {
                episode_id,
                season: season_no,
                episode: episode_no,
                title,
                original_title: None,
                airdate,
            });
        }
    }
    out
}

/// Split a "Title (YEAR)" or "Title YEAR" heading into (title, year).
pub fn split_title_year(s: &str) -> (String, Option<i32>) {
    let re = Regex::new(r"^(.*?)\s*\(?(\d{4})\)?$").unwrap();
    if let Some(c) = re.captures(s.trim()) {
        (c[1].trim().to_string(), c[2].parse().ok())
    } else {
        (s.trim().to_string(), None)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const SEARCH_HTML: &str = r#"
    <html><body>
      <ul class="suchergebnisse">
        <li class="sendung sendung-serie">
          <a href="/sherlock" title="Sherlock">Sherlock</a>
          <div data-src="./images/show/1.jpg"></div>
          <dd>2010 – 2017</dd>
        </li>
        <li class="sendung sendung-serie">
          <a href="/the-office" title="The Office (UK)">The Office (UK)</a>
          <div data-src="./images/show/2.jpg"></div>
          <dd>2001</dd>
        </li>
        <li class="film">
          <a href="/ein-film" title="Some Movie">Some Movie</a>
          <dd>2020</dd>
        </li>
      </ul>
    </body></html>
    "#;

    pub const SHOW_HTML: &str = r#"
    <html>
    <head>
      <meta name="title" content="Sherlock (2010)">
      <meta itemprop="alternateName" content="Sherlock Holmes">
      <meta itemprop="inLanguage" content="en">
      <meta itemprop="countryOfOrigin" title="United Kingdom">
    </head>
    <body>
      <div class="serie-produktionsjahre">2010–2017</div>
      <div itemprop="description">
        <figure><img src="./images/sherlock-poster.jpg"></figure>
        <p>Mycroft and Sherlock Holmes are two consulting detectives for the British police.</p>
      </div>
      <ul class="genrepillen"><li>Kriminal</li><li>Drama</li></ul>
      <div class="sendung-spielfilm-person-links-optional">
        <a href="https://www.imdb.com/title/tt1475582">IMDb</a>
        <a href="https://www.thetvdb.com/series/181635">TVDB</a>
        <a href="https://www.tvmaze.com/shows/410">TVmaze</a>
      </div>
    </body></html>
    "#;

    pub const EPISODES_HTML: &str = r#"
    <html><body>
      <div itemprop="containsSeason">
        <meta itemprop="seasonNumber" content="1">
        <div itemprop="episode">
          <button data-episode-id="1111"></button>
          <meta itemprop="episodeNumber" content="1">
          <meta itemprop="name" content="A Study in Pink">
          <td role="cell">27 Jul 2010</td>
        </div>
        <div itemprop="episode">
          <button data-episode-id="2222"></button>
          <meta itemprop="episodeNumber" content="2">
          <meta itemprop="name" content="The Blind Banker">
          <td role="cell">03 Aug 2010</td>
        </div>
      </div>
      <div itemprop="containsSeason">
        <meta itemprop="seasonNumber" content="2">
        <div itemprop="episode">
          <button data-episode-id="3333"></button>
          <meta itemprop="episodeNumber" content="1">
          <meta itemprop="name" content="The Big Bang">
          <td role="cell">28 Jan 2011</td>
        </div>
      </div>
    </body></html>
    "#;

    #[test]
    fn split_title_year_helper() {
        assert_eq!(split_title_year("Sherlock (2010)"), ("Sherlock".to_string(), Some(2010)));
        assert_eq!(split_title_year("Matrix 1999"), ("Matrix".to_string(), Some(1999)));
        assert_eq!(split_title_year("No Year"), ("No Year".to_string(), None));
    }

    #[test]
    fn parse_search_filters_to_shows() {
        let r = parse_search(SEARCH_HTML, "https://www.fernsehserien.de/");
        // Only the two "sendung" entries (the "film" entry is dropped).
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].show_path, "sherlock");
        assert_eq!(r[0].title, "Sherlock");
        assert_eq!(r[0].year, Some(2010));
        assert!(r[0].poster_url.is_some());
        assert!(r[0].is_show);
        assert_eq!(r[1].show_path, "the-office");
    }

    #[test]
    fn parse_show_detail() {
        let d = parse_show(SHOW_HTML, "sherlock");
        assert_eq!(d.title, "Sherlock");
        assert_eq!(d.year, Some(2010));
        assert_eq!(d.year_end, Some(2017));
        assert_eq!(d.original_title.as_deref(), Some("Sherlock Holmes"));
        assert_eq!(d.original_language.as_deref(), Some("en"));
        assert!(d.countries.contains(&"United Kingdom".to_string()));
        assert!(d.plot.contains("detectives"));
        assert_eq!(d.genres, vec!["Kriminal".to_string(), "Drama".to_string()]);
        assert!(d.poster_url.as_deref().unwrap().contains("sherlock-poster.jpg"));
        assert_eq!(d.imdb_id.as_deref(), Some("tt1475582"));
        assert_eq!(d.tvdb_id.as_deref(), Some("181635"));
        assert_eq!(d.tvmaze_id.as_deref(), Some("410"));
    }

    #[test]
    fn parse_episode_guide_rows() {
        let eps = parse_episode_guide(EPISODES_HTML);
        assert_eq!(eps.len(), 3);
        assert_eq!(eps[0].season, 1);
        assert_eq!(eps[0].episode, 1);
        assert_eq!(eps[0].title, "A Study in Pink");
        assert_eq!(eps[0].episode_id.as_deref(), Some("1111"));
        assert_eq!(eps[1].title, "The Blind Banker");
        assert_eq!(eps[2].season, 2);
        assert_eq!(eps[2].episode, 1);
        assert_eq!(eps[2].title, "The Big Bang");
    }
}
