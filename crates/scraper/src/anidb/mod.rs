//! AniDB scraper - anime movie + TV show search and details.
//!
//! Mirrors the `AniDbMovieMetadataProvider` / `AniDbTvShowMetadataProvider` of
//! tinyMediaManager:
//! - **search**: download the gzipped `anime-titles.dat` index
//!   (`<aid>|<type>|<language>|<title>` lines), build an in-memory list and
//!   score titles against the query;
//! - **details**: `GET http://api.anidb.net:9001/httpapi?request=anime&apikey…&aid=N`
//!   (XML) and parse the anime document (titles, description, ratings, picture,
//!   episodes).
//!
//! Both the title-index parse and the XML parse are pure functions so they can
//! be unit-tested offline.

use std::io::Read;

use flate2::read::GzDecoder;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use regex::Regex;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum AniDbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("no AniDB match found for '{0}'")]
    NotFound(String),

    #[error("AniDB error: {0}")]
    Api(String),
}

pub type AniDbResult<T> = std::result::Result<T, AniDbError>;

mod entities;
pub use entities::*;

const ANIME_TITLES_URL: &str = "https://anidb.net/api/anime-titles.dat.gz";
const API_BASE: &str = "http://api.anidb.net:9001/httpapi";
/// Public read-only API key (tinyMediaManager ships a shared one; any valid
/// AniDB API key works for the public `anime` request).
const DEFAULT_API_KEY: &str = "anidb_tinymediamanager";

/// AniDB Scraper.
pub struct AniDbScraper {
    api_key: String,
    base_url: String,
}

impl Default for AniDbScraper {
    fn default() -> Self {
        Self::new()
    }
}

impl AniDbScraper {
    /// Create a new AniDbScraper with the public API key.
    pub fn new() -> Self {
        Self { api_key: DEFAULT_API_KEY.to_string(), base_url: API_BASE.to_string() }
    }

    /// Create a scraper with a custom API key.
    pub fn with_api_key(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url: API_BASE.to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { api_key: DEFAULT_API_KEY.to_string(), base_url }
    }

    /// Load the full title index (search corpus). Returns an empty list on
    /// network failure; the caller can then fall back to an empty result set.
    pub fn load_title_index(&self) -> Vec<AniDbTitle> {
        let Ok(client) = reqwest::blocking::Client::builder().user_agent("Mozilla/5.0 (tinyMediaManager)").build() else {
            return Vec::new();
        };
        let Ok(bytes) = client.get(ANIME_TITLES_URL).send().and_then(|r| r.bytes()) else {
            return Vec::new();
        };
        parse_title_index_bytes(&bytes)
    }

    /// Search the title index for `query`. `titles` is the pre-loaded index.
    pub fn search(&self, titles: &[AniDbTitle], query: &str) -> Vec<AniDbTitle> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(f32, AniDbTitle)> = titles
            .iter()
            .filter(|t| t.title.to_lowercase().contains(&q))
            .map(|t| (title_score(t.title.as_str(), &q), t.clone()))
            .collect();
        hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        hits.into_iter().map(|(_, t)| t).collect()
    }

    /// Fetch the anime XML document for an AniDB id.
    pub fn get_anime_xml(&self, ani_db_id: i32) -> AniDbResult<String> {
        let url = format!(
            "{}/request=anime/{}?aid={}",
            self.base_url.trim_end_matches('/'),
            self.api_key,
            ani_db_id
        );
        let client = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .build()
            .map_err(AniDbError::Http)?;
        let body = client.get(&url).send().map_err(AniDbError::Http)?.text().map_err(AniDbError::Http)?;
        if body.contains("<error") {
            return Err(AniDbError::Api(body.trim().to_string()));
        }
        Ok(body)
    }

    /// Fetch and parse the full anime details for an AniDB id.
    pub fn get_anime(&self, ani_db_id: i32) -> AniDbResult<AniDbAnime> {
        let xml = self.get_anime_xml(ani_db_id)?;
        let a = parse_anime_xml(&xml, ani_db_id);
        if a.title.is_empty() && a.episodes.is_empty() {
            return Err(AniDbError::NotFound(ani_db_id.to_string()));
        }
        Ok(a)
    }

    /// Scrape a movie: search by title, pick the top hit, fetch details and
    /// apply them to the `Movie`.
    pub fn scrape_movie(
        &self,
        titles: &[AniDbTitle],
        movie: &tmm_core::movie::Movie,
    ) -> AniDbResult<tmm_core::movie::Movie> {
        let hits = self.search(titles, &movie.title);
        let best = hits.into_iter().next().ok_or_else(|| AniDbError::NotFound(movie.title.clone()))?;
        let a = self.get_anime(best.ani_db_id)?;
        Ok(apply_details_to_movie(a, movie))
    }
}

/// Parse the raw (possibly gzipped) `anime-titles.dat` bytes into title rows.
/// The file is gzip-compressed; lines match `<aid>|<type>|<lang>|<title>`.
pub fn parse_title_index_bytes(bytes: &[u8]) -> Vec<AniDbTitle> {
    let is_gzip = bytes.len() > 2 && bytes[0] == 0x1f && bytes[1] == 0x8b;
    let text: String = if is_gzip {
        let mut dec = GzDecoder::new(bytes);
        let mut buf = String::new();
        let _ = dec.read_to_string(&mut buf);
        buf
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    parse_title_index(&text)
}

/// Parse the (already-decoded) `anime-titles.dat` text into title rows.
/// Lines match the Java regex `^(?!#)(\d+)[|](\d)[|]([\w-]+)[|](.+)$` — i.e. a
/// numeric id, then a single digit type, a language code, and a title. Comment
/// lines (starting with `#`) are skipped.
pub fn parse_title_index(text: &str) -> Vec<AniDbTitle> {
    let re = Regex::new(r"^(\d+)[|](\d)[|]([\w-]+)[|](.+)$").expect("valid regex");
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        if let Some(c) = re.captures(line) {
            out.push(AniDbTitle {
                ani_db_id: c[1].parse().unwrap_or(0),
                kind: c[2].parse().unwrap_or(0),
                language: c[3].to_string(),
                title: c[4].to_string(),
            });
        }
    }
    out
}

/// A simple containment + position score in [0, 1]; mirrors the spirit of the
/// Java `MetadataUtil.calculateScore`.
pub fn title_score(title: &str, query: &str) -> f32 {
    let t = title.to_lowercase();
    let q = query.to_lowercase();
    if q.is_empty() {
        return 0.0;
    }
    if t == q {
        return 1.0;
    }
    if t.starts_with(&q) {
        return 0.9;
    }
    if let Some(pos) = t.find(&q) {
        return 0.7 + (1.0 - pos as f32 / t.len().max(1) as f32) * 0.2;
    }
    0.0
}

/// Parse the AniDB anime XML document into normalized details.
///
/// We use a streaming `quick-xml` reader and a small state machine driven by
/// the well-known section names (`titles`, `ratings`, `tags`, `episodes`,
/// `description`, `picture`).
pub fn parse_anime_xml(xml: &str, fallback_id: i32) -> AniDbAnime {
    let mut a = AniDbAnime { ani_db_id: fallback_id, ..Default::default() };

    let mut reader = Reader::from_str(xml);

    // Section context.
    let mut in_titles = false;
    let mut in_ratings = false;
    let mut in_tags = false;
    let mut in_description = false;
    let mut in_picture = false;
    let mut in_episode = false;
    let mut episode_title_pending = false;
    let mut episode_summary_pending = false;
    let mut episode_rating_pending = false;

    // Anime-level fields filled from text.
    let mut title_main = String::new();
    let mut title_en = String::new();
    let mut picture_file = String::new();
    let mut pending_title_lang = Option::<(String, String)>::None;

    // Episode-level state.
    let mut ep = Option::<AniDbEpisode>::None;
    let mut ep_votes: u32 = 0;

    // Depth of the root `<anime>` element: `<picture>` can itself contain a
    // nested `<anime>` block, so we only stop when the *outermost* one closes.
    let mut anime_depth: i32 = 0;

    while let Ok(event) = reader.read_event() {
        match &event {
            Event::Start(e) => {
                if e.name().into_inner() == b"anime" {
                    anime_depth += 1;
                }
                match e.name().into_inner() {
                b"titles" => in_titles = true,
                b"ratings" => in_ratings = true,
                b"tags" => in_tags = true,
                b"description" => in_description = true,
                b"picture" => in_picture = true,
                b"episode" => {
                    let mut e0 = AniDbEpisode::default();
                    e0.id = attr_i32(e, b"id").map(|v| v as i32).unwrap_or(0);
                    e0.epno = attr_i32(e, b"epno").map(|v| v as i32).unwrap_or(0);
                    e0.season = attr_i32(e, b"season").map(|v| v as i32).unwrap_or(0);
                    e0.episode_in_season = attr_i32(e, b"episode").map(|v| v as i32).unwrap_or(0);
                    e0.airdate = attr_str(e, b"airdate").unwrap_or_default();
                    e0.runtime = attr_i32(e, b"runtime").map(|v| v as u32).unwrap_or(0);
                    ep = Some(e0);
                    in_episode = true;
                    ep_votes = 0;
                }
                b"title" if in_titles => {
                    let lang = attr_str(e, b"xml:lang").or_else(|| attr_str(e, b"lang")).unwrap_or_default();
                    let kind = attr_str(e, b"type").unwrap_or_default();
                    pending_title_lang = Some((lang, kind));
                }
                b"title" if in_episode => episode_title_pending = true,
                b"summary" if in_episode => episode_summary_pending = true,
                b"rating" if in_episode => {
                    ep_votes = attr_i32(e, b"count").map(|v| v as u32).unwrap_or(0);
                    episode_rating_pending = true;
                }
                b"tag" if in_tags => {
                }
                b"temporary" if in_ratings => {
                    ep_votes = attr_i32(e, b"count").map(|v| v as u32).unwrap_or(0);
                }
                _ => {}
                }
            }
            Event::Text(t) => {
                let text = t.unescape().unwrap_or_default().to_string();
                handle_text(
                    &text,
                    &mut a,
                    &mut ep,
                    &mut pending_title_lang,
                    &mut title_en,
                    &mut title_main,
                    in_description,
                    in_ratings,
                    in_picture,
                    in_tags,
                    in_episode,
                    episode_title_pending,
                    episode_summary_pending,
                    episode_rating_pending,
                    &mut picture_file,
                    ep_votes,
                );
            }
            Event::CData(t) => {
                let text = String::from_utf8_lossy(&t).to_string();
                handle_text(
                    &text,
                    &mut a,
                    &mut ep,
                    &mut pending_title_lang,
                    &mut title_en,
                    &mut title_main,
                    in_description,
                    in_ratings,
                    in_picture,
                    in_tags,
                    in_episode,
                    episode_title_pending,
                    episode_summary_pending,
                    episode_rating_pending,
                    &mut picture_file,
                    ep_votes,
                );
            }
            Event::End(e) => match e.name().into_inner() {
                b"titles" => in_titles = false,
                b"ratings" => in_ratings = false,
                b"tags" => in_tags = false,
                b"description" => in_description = false,
                b"picture" => in_picture = false,
                b"episode" => {
                    if let Some(ep0) = ep.take() {
                        a.episodes.push(ep0);
                    }
                    in_episode = false;
                    episode_title_pending = false;
                    episode_summary_pending = false;
                    episode_rating_pending = false;
                }
                b"title" if in_episode => episode_title_pending = false,
                b"summary" if in_episode => episode_summary_pending = false,
                b"rating" if in_episode => episode_rating_pending = false,
                b"anime" => {
                    anime_depth -= 1;
                    if anime_depth <= 0 {
                        break;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    a.title = if !title_en.is_empty() { title_en.clone() } else { title_main.clone() };
    a.original_title = title_main;
    a.english_title = title_en;
    if !picture_file.is_empty() {
        a.poster_url = format!("http://img7.anidb.net/pics/anime/{picture_file}");
    }
    a
}

/// Handle a text node, filling the anime/episode fields depending on which
/// section we're inside.
fn handle_text(
    text: &str,
    a: &mut AniDbAnime,
    ep: &mut Option<AniDbEpisode>,
    pending_title_lang: &mut Option<(String, String)>,
    title_en: &mut String,
    title_main: &mut String,
    in_description: bool,
    in_ratings: bool,
    in_picture: bool,
    in_tags: bool,
    in_episode: bool,
    episode_title_pending: bool,
    episode_summary_pending: bool,
    episode_rating_pending: bool,
    picture_file: &mut String,
    ep_votes: u32,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some((lang, kind)) = pending_title_lang.take() {
        if lang == "en" && kind != "short" && title_en.is_empty() {
            *title_en = trimmed.to_string();
        }
        if kind == "main" {
            *title_main = trimmed.to_string();
        }
    } else if in_description {
        a.plot = trimmed.to_string();
    } else if in_ratings && a.rating <= 0.0 {
        a.rating = trimmed.parse().unwrap_or(0.0);
        a.votes = ep_votes;
    } else if in_picture && picture_file.is_empty() {
        *picture_file = trimmed.to_string();
    } else if in_tags {
        if !trimmed.is_empty() && !a.tags.contains(&trimmed.to_string()) {
            a.tags.push(trimmed.to_string());
        }
    } else if in_episode {
        if let Some(ep0) = ep.as_mut() {
            if episode_title_pending && ep0.title.is_empty() {
                ep0.title = trimmed.to_string();
            }
            if episode_summary_pending && ep0.summary.is_empty() {
                ep0.summary = trimmed.to_string();
            }
            if episode_rating_pending && ep0.rating <= 0.0 {
                ep0.rating = trimmed.parse().unwrap_or(0.0);
                ep0.votes = ep_votes;
            }
        }
    }
}

fn attr_str(e: &BytesStart, key: &[u8]) -> Option<String> {
    for a in e.attributes() {
        let a = a.ok()?;
        // `QName` is `struct QName(&'a [u8])` — the raw (possibly prefixed) name.
        if a.key.0 == key {
            return Some(String::from_utf8_lossy(&a.value).to_string());
        }
    }
    None
}

fn attr_i32(e: &BytesStart, key: &[u8]) -> Option<i64> {
    attr_str(e, key)?.parse().ok()
}

/// Apply AniDB anime details onto a `Movie` (filling empty fields).
pub fn apply_details_to_movie(a: AniDbAnime, movie: &tmm_core::movie::Movie) -> tmm_core::movie::Movie {
    let mut m = movie.clone();
    m.ids.extra.insert("anidb".to_string(), a.ani_db_id.to_string());
    if m.title.is_empty() {
        m.title = a.title.clone();
        m.sort_title = a.title.clone();
    }
    if m.original_title.is_none() && !a.original_title.is_empty() {
        m.original_title = Some(a.original_title.clone());
    }
    if m.english_title.is_none() && !a.english_title.is_empty() {
        m.english_title = Some(a.english_title.clone());
    }
    if m.year.is_none() && a.year > 0 {
        m.year = Some(a.year);
    }
    if m.plot.is_none() && !a.plot.is_empty() {
        m.plot = Some(a.plot.clone());
    }
    if a.rating > 0.0 {
        m.ratings.push(tmm_core::movie::Rating { source: "AniDB".to_string(), value: a.rating, votes: Some(a.votes), user: false, max_value: 10 });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_title_index_skips_comments() {
        let text = "# created: Tue May 3 03:00:02 2022\n\
                    # <aid>|<type>|<language>|<title>\n\
                    4598|2|x-jat|_summer\n\
                    4598|2|ru|_Лето\n\
                    10004|2|en|-Dark night at NTR Village-, Kagachi-sama\n\
                    12|1|en|Patlabor Movie 1\n";
        let rows = parse_title_index(text);
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.ani_db_id > 0));
        assert!(rows.iter().any(|r| r.title == "Patlabor Movie 1"));
        assert!(rows.iter().any(|r| r.language == "ru"));
    }

    #[test]
    fn parse_title_index_bytes_handles_plain_and_gzip() {
        let plain = "12|1|en|Test Anime\n34|2|ja|テスト\n";
        assert_eq!(parse_title_index_bytes(plain.as_bytes()).len(), 2);

        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        use std::io::Write;
        enc.write_all(plain.as_bytes()).unwrap();
        let gz = enc.finish().unwrap();
        let rows = parse_title_index_bytes(&gz);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Test Anime");
    }

    #[test]
    fn title_score_orders_exact_and_prefix_higher() {
        assert_eq!(title_score("Patlabor Movie 1", "patlabor movie 1"), 1.0);
        assert!(title_score("Patlabor Movie 1", "patlabor") > 0.8);
        assert!(title_score("A Patlabor Story", "patlabor") > 0.0);
        assert_eq!(title_score("Something", "patlabor"), 0.0);
    }

    const ANIME_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<anime id="4598" restricted="false">
  <episodecount>24</episodecount>
  <startdate>2014-04-06</startdate>
  <titles>
    <title xml:lang="x-jat" type="main">Naruto Shippuden</title>
    <title xml:lang="en" type="synonym">Naruto: Shippuden</title>
    <title xml:lang="ja" type="official">NARUTO -ナルト- 疾風伝</title>
  </titles>
  <description xml:lang="en">Naruto and his friends continue their ninja training.</description>
  <ratings>
    <temporary count="12345">8.2</temporary>
  </ratings>
  <picture>
    <anime><title>4598.jpg</title></anime>
  </picture>
  <tags>
    <tag language="en" weight="1000">shonen</tag>
    <tag language="en" weight="500">action</tag>
  </tags>
  <episodes>
    <episode id="1" epno="1" season="1" episode="1" airdate="2014-04-06" runtime="1200">
      <title xml:lang="en">The Return of Sasuke</title>
      <summary xml:lang="en">Sasuke returns to the village.</summary>
      <rating count="500">8.5</rating>
    </episode>
    <episode id="2" epno="2" season="1" episode="2" airdate="2014-04-13" runtime="1200">
      <title xml:lang="en">The Sound of the Thunder</title>
      <summary xml:lang="en">The team faces a new enemy.</summary>
      <rating count="400">7.9</rating>
    </episode>
  </episodes>
</anime>"#;

    #[test]
    fn parse_anime_xml_extracts_fields() {
        let a = parse_anime_xml(ANIME_XML, 4598);
        assert_eq!(a.ani_db_id, 4598);
        assert!(!a.title.is_empty());
        assert_eq!(a.original_title, "Naruto Shippuden");
        assert_eq!(a.english_title, "Naruto: Shippuden");
        assert!(a.plot.contains("ninja training"));
        assert!(a.rating > 8.0);
        assert_eq!(a.episodes.len(), 2);
        assert_eq!(a.episodes[0].epno, 1);
        assert!(!a.episodes[0].title.is_empty());
        assert_eq!(a.episodes[0].runtime, 1200);
        assert!(a.poster_url.contains("4598.jpg"));
        assert!(a.tags.contains(&"action".to_string()));
    }
}
