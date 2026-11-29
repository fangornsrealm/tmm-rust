//! Shared parsing helpers used by all NFO parsers.
//!
//! These mirror the helpers the Java parsers rely on:
//! * `MetadataUtil.parseInt`   → [`parse_int`]
//! * `ParserUtils.split`       → [`split_list`]
//! * `DateUtils.parseDate`     → [`parse_date`]
//! * `MediaIdUtil.isValidImdbId` → [`is_valid_imdb_id`]
//! plus trailer URL rewriting (Kodi YouTube plugins, hdtrailers) and the
//! NFO-side `Person` / `Rating` / `Set` / fileinfo structures.

use std::collections::BTreeMap;

use crate::common::dom::Element;

// ── person / rating structures (NFO side) ─────────────────────────────

/// A person as it appears in NFO files (actor/director/crew).
#[derive(Debug, Clone, Default)]
pub struct NfoPerson {
    pub name: String,
    /// Type string for `<crew>` entries (e.g. "Director", "Writer").
    pub type_: String,
    pub role: String,
    pub thumb: String,
    pub profile: String,
    pub tmdb_id: String,
    pub imdb_id: String,
    pub tvdb_id: String,
    /// `<actor><type>GuestStar</type></actor>`
    pub guest_star: bool,
}

impl NfoPerson {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }
}

/// A rating entry (one of the three NFO styles).
#[derive(Debug, Clone)]
pub struct NfoRating {
    pub id: String,
    pub rating: f32,
    pub votes: i64,
    pub max_value: i32,
}

impl NfoRating {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), rating: 0.0, votes: 0, max_value: 10 }
    }
}

/// A movie set / collection.
#[derive(Debug, Clone, Default)]
pub struct NfoSet {
    pub name: String,
    pub overview: String,
    pub tmdb_id: i64,
}

// ── helpers ────────────────────────────────────────────────────────────

/// `MetadataUtil.parseInt`: strip `[,\.\s]` then parse as int.
pub fn parse_int(s: &str) -> Option<i64> {
    let cleaned: String = s.chars().filter(|c| !matches!(c, ',' | '.' | ' ' | '\t' | '\n' | '\r')).collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<i64>().ok()
}

/// `ParserUtils.split`: split on `[;,\/|]`, trim, drop blanks.
pub fn split_list(s: &str) -> Vec<String> {
    if s.trim().is_empty() {
        return Vec::new();
    }
    s.split(|c| matches!(c, ',' | ';' | '/' | '|'))
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// Split on `,` or `/` with whitespace removal (Java `\\s*[,\\/]\\s*`),
/// used for studios/countries/credits in some parsers.
pub fn split_comma_or_slash(s: &str) -> Vec<String> {
    if s.trim().is_empty() {
        return Vec::new();
    }
    s.split([',', '/'])
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// `MediaIdUtil.isValidImdbId`: `^tt\d{6,}$`.
pub fn is_valid_imdb_id(id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    let id = id.trim();
    id.len() >= 8
        && id.starts_with("tt")
        && id[2..].chars().all(|c| c.is_ascii_digit())
}

/// `true` if the string is an `http(s)://` URL.
pub fn is_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// Java `StringUtils.isNotBlank`.
pub fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// Parse an ISO-8601 or NFO-style date into a `chrono` UTC datetime.
///
/// Supports the formats the Java `DateUtils.parseDate` handles for NFO
/// files: `YYYY`, `YYYY-MM-DD`, `YYYY-MM-DD HH:MM[:SS[.f]]`, ISO-8601 with
/// `T`/`Z`/offset, `dd.MM.yyyy`, `dd/MM/yyyy`, `MM/DD/yyyy`, and a few
/// others.
pub fn parse_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::NaiveDateTime;

    let s = s.trim();
    if s.is_empty() {
        return None;
    }

    // Bare year.
    if s.chars().all(|c| c.is_ascii_digit()) && s.len() == 4 {
        if let Ok(year) = s.parse::<i32>() {
            if let Some(d) = chrono::NaiveDate::from_ymd_opt(year, 1, 1) {
                return d.and_hms_opt(0, 0, 0).map(|dt| dt.and_utc());
            }
        }
    }

    let formats = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d",
        "%d.%m.%Y %H:%M:%S",
        "%d.%m.%Y %H:%M",
        "%d.%m.%Y",
        "%d/%m/%Y %H:%M:%S",
        "%d/%m/%Y %H:%M",
        "%d/%m/%Y",
        "%m/%d/%Y %H:%M:%S",
        "%m/%d/%Y %H:%M",
        "%m/%d/%Y",
        "%Y/%m/%d %H:%M:%S",
        "%Y/%m/%d %H:%M",
        "%Y/%m/%d",
        "%d %b %Y %H:%M:%S",
        "%d %b %Y %H:%M",
        "%d %b %Y",
        "%d %B %Y %H:%M:%S",
        "%d %B %Y %H:%M",
        "%d %B %Y",
        "%Y%m%d%H%M%S",
        "%Y%m%d %H%M%S",
        "%Y%m%d %H%M",
        "%Y%m%d",
    ];

    for fmt in formats {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt.and_utc());
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(s, fmt) {
            if let Some(dt) = d.and_hms_opt(0, 0, 0) {
                return Some(dt.and_utc());
            }
        }
    }

    // ISO-8601 with timezone (`2020-05-01T12:00:00Z`, `...+02:00`).
    if let Ok(dt) = s.parse::<chrono::DateTime<chrono::Utc>>() {
        return Some(dt);
    }

    None
}

/// Rewrite a trailer URL for TV-show/episode NFOs. Mirrors the Java
/// `parseTrailer()`: plugin links are rewritten to watch URLs; the raw NFO
/// text is used as-is when it is a plain (non-plugin) URL.
pub fn normalize_trailer_show(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Plugin links get rewritten; anything else (plain http(s), local, or
    // unknown) is stored verbatim when non-blank (Java: `trailer = ownText()`).
    rewrite_plugin_trailer(s).or_else(|| Some(s.to_string()))
}

/// Rewrite a trailer URL for *movie* NFOs. The Java movie parser stores the
/// raw NFO text when it is non-blank (it does not apply the plugin rewrite).
pub fn normalize_trailer_movie(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    Some(s.to_string())
}

/// Rewrite a Kodi/hdtrailers plugin URL into a plain watch URL.
fn rewrite_plugin_trailer(s: &str) -> Option<String> {
    // New YouTube plugin: plugin://plugin.video.youtube/play/?video_id=XXX
    if let Some(rest) = s.strip_prefix("plugin://plugin.video.youtube/play/?video_id=") {
        if !rest.is_empty() {
            return Some(format!("https://www.youtube.com/watch?v={rest}"));
        }
    }
    // Old YouTube plugin: ...?action=play_video&videoid=XXX
    const OLD_YT: &str = "plugin://plugin.video.youtube/?action=play_video&videoid=";
    if let Some(rest) = s.strip_prefix(OLD_YT) {
        if !rest.is_empty() {
            return Some(format!("https://www.youtube.com/watch?v={rest}"));
        }
    }
    // hdtrailers plugin: .../video/...?/URL-ENCODED
    if let Some(idx) = s.find("plugin://plugin.video.hdtrailers_net/video/") {
        let after = &s[idx..];
        if let Some(slash_q) = after.rfind("/?/") {
            let encoded = &after[slash_q + 3..];
            let decoded = url_decode(encoded);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }

    // Plain http(s) link.
    if is_url(s) {
        return Some(s.to_string());
    }

    None
}

/// Minimal percent-decoding (for the hdtrailers plugin URL).
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ── shared element parsers (used by movie/show/episode) ────────────────

/// Parse the `<ratings>` nested block (new Kodi style) plus the legacy
/// `<rating>`/`<votes>`, `<userrating>` and `<criticrating>` fields.
///
/// Returns a map keyed by rating id (source name).
pub fn parse_ratings(root: &Element) -> BTreeMap<String, NfoRating> {
    let mut ratings: BTreeMap<String, NfoRating> = BTreeMap::new();

    // Old style: <rating>6.5</rating> + <votes>846</votes>
    if let Some(el) = root.single_child("rating") {
        let mut r = NfoRating::new("NFO");
        if let Some(v) = el.own_text().parse::<f32>().ok() {
            r.rating = v;
        }
        if let Some(votes) = root.single_child("votes") {
            r.votes = parse_int(&votes.own_text()).unwrap_or(0);
        }
        if r.rating > 0.0 {
            ratings.insert(r.id.clone(), r);
        }
    }

    // <userrating>8</userrating>
    if let Some(el) = root.single_child("userrating") {
        if let Ok(v) = el.own_text().parse::<f32>() {
            if v > 0.0 {
                ratings.insert("user".to_string(), NfoRating { id: "user".into(), rating: v, votes: 0, max_value: 10 });
            }
        }
    }

    // New style: <ratings><rating name="..." max="...">...</rating></ratings>
    if let Some(ratings_el) = root.single_child("ratings") {
        for rating_el in ratings_el.child_elements("rating") {
            let mut id = rating_el.attr("name");
            // Kodi writes tmdb votes as "themoviedb"
            if id == "themoviedb" {
                id = "tmdb".to_string();
            } else if id == "rottenTomatoes" {
                id = "tomatometerallcritics".to_string();
            } else if id == "metascore" {
                id = "metacritic".to_string();
            }
            if id.is_empty() {
                continue;
            }

            let max_value = parse_int(&rating_el.attr("max")).unwrap_or(10) as i32;
            let mut r = NfoRating::new(id);
            r.max_value = max_value;
            if let Some(v) = rating_el.single_child("value") {
                r.rating = v.own_text().parse::<f32>().unwrap_or(0.0);
            }
            if let Some(v) = rating_el.single_child("votes") {
                r.votes = parse_int(&v.own_text()).unwrap_or(0);
            }
            if r.rating > 0.0 {
                ratings.insert(r.id.clone(), r);
            }
        }
    }

    // <criticrating>87</criticrating> (Emby)
    if let Some(el) = root.single_child("criticrating") {
        let v = parse_int(&el.own_text()).unwrap_or(0) as f32;
        if v > 0.0 {
            ratings.insert(
                "tomatometerallcritics".to_string(),
                NfoRating { id: "tomatometerallcritics".into(), rating: v, votes: 0, max_value: 100 },
            );
        }
    }

    ratings
}

/// Parse `<uniqueid type="...">` entries into a map.
pub fn parse_uniqueids(root: &Element, key: &str) -> BTreeMap<String, String> {
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for el in root.child_elements("uniqueid") {
        let k = el.attr("type");
        let v = el.own_text();
        if !k.is_empty() && !v.is_empty() {
            ids.insert(k, v);
        }
    }
    // `<id>` tag (tvdb id or imdb)
    if let Some(el) = root.single_child("id") {
        let v = el.own_text();
        if !v.is_empty() {
            ids.entry(key.to_string()).or_insert(v);
        }
    }
    // `<imdb>` / `<imdbid>`
    for tag in ["imdb", "imdbid"] {
        if let Some(el) = root.single_child(tag) {
            let v = el.own_text();
            if is_valid_imdb_id(&v) {
                ids.insert("imdb".to_string(), v);
            }
        }
    }
    // `<tmdbId>`
    if let Some(el) = root.single_child("tmdbId") {
        let v = el.own_text();
        if let Some(n) = parse_int(&v) {
            ids.insert("tmdb".to_string(), n.to_string());
        }
    }
    ids
}

/// Parse a `<crew>` block into an `NfoPerson`.
pub fn parse_crew_member(el: &Element) -> Option<NfoPerson> {
    let mut p = NfoPerson::default();
    for child in el.children() {
        match child.name.as_str() {
            "name" => p.name = child.own_text(),
            "role" => {
                p.type_ = child.own_text();
                p.role = child.attr("subrole");
            }
            "thumb" => p.thumb = child.own_text(),
            "profile" => p.profile = child.own_text(),
            "tmdbid" => p.tmdb_id = child.own_text(),
            "tvdbid" => p.tvdb_id = child.own_text(),
            "imdbid" => p.imdb_id = child.own_text(),
            _ => {}
        }
    }
    if !p.name.is_empty() {
        Some(p)
    } else {
        None
    }
}

/// Parse an `<actor>` block into an `NfoPerson`.
pub fn parse_actor(el: &Element) -> Option<NfoPerson> {
    let mut p = NfoPerson::default();
    p.type_ = "Actor".to_string();
    for child in el.children() {
        match child.name.as_str() {
            "name" => p.name = child.own_text(),
            "role" => p.role = child.own_text(),
            "thumb" => p.thumb = child.own_text(),
            "profile" => p.profile = child.own_text(),
            "tmdbid" => p.tmdb_id = child.own_text(),
            "tvdbid" => p.tvdb_id = child.own_text(),
            "imdbid" => p.imdb_id = child.own_text(),
            "type" => {
                if child.own_text() == "GuestStar" {
                    p.guest_star = true;
                }
            }
            _ => {}
        }
    }
    if !p.name.is_empty() {
        Some(p)
    } else {
        None
    }
}

/// Parse `<director>`/`<credits>`/`<producer>` (single or split, with ids).
pub fn parse_person_list(
    root: &Element,
    tag: &str,
) -> Vec<NfoPerson> {
    let elements = root.child_elements(tag);
    if elements.is_empty() {
        return Vec::new();
    }

    // Single element → split on , or /
    if elements.len() == 1 {
        let el = &elements[0];
        let names = split_list(&el.own_text());
        let only_one = names.len() == 1;
        return names
            .into_iter()
            .map(|name| {
                let mut person = NfoPerson::new(name);
                // Parse IDs only if exactly one is in the tag.
                if only_one {
                    person.tmdb_id = el.attr("tmdbid");
                    person.imdb_id = el.attr("imdbid");
                    person.tvdb_id = el.attr("tvdbid");
                }
                person
            })
            .collect();
    }

    // Multiple elements.
    elements
        .iter()
        .filter(|el| !el.own_text().is_empty())
        .map(|el| {
            let mut person = NfoPerson::new(el.own_text());
            person.tmdb_id = el.attr("tmdbid");
            person.imdb_id = el.attr("imdbid");
            person.tvdb_id = el.attr("tvdbid");
            person
        })
        .collect()
}

/// Parse a person list (see [`parse_person_list`]) directly into a target
/// vector, avoiding an intermediate allocation.
pub fn parse_person_list_into(root: &Element, tag: &str, out: &mut Vec<NfoPerson>) {
    out.extend(parse_person_list(root, tag));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::dom::parse as parse_dom;

    #[test]
    fn test_split_list() {
        assert_eq!(split_list("a, b/c; d|e"), vec!["a", "b", "c", "d", "e"]);
        assert_eq!(split_list("  "), Vec::<String>::new());
        assert_eq!(split_list("x,y"), vec!["x", "y"]);
    }

    #[test]
    fn test_parse_int() {
        assert_eq!(parse_int("123"), Some(123));
        assert_eq!(parse_int("1,234"), Some(1234));
        assert_eq!(parse_int("1.234"), Some(1234));
        assert_eq!(parse_int(" 42 "), Some(42));
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("abc"), None);
    }

    #[test]
    fn test_is_valid_imdb_id() {
        assert!(is_valid_imdb_id("tt0133093"));
        assert!(is_valid_imdb_id("tt1234567"));
        assert!(!is_valid_imdb_id("1234567"));
        assert!(!is_valid_imdb_id(""));
        assert!(!is_valid_imdb_id("tt12345")); // too short
    }

    #[test]
    fn test_parse_date() {
        assert!(parse_date("2020").is_some());
        assert!(parse_date("2020-05-01").is_some());
        assert!(parse_date("2020-05-01 12:30:00").is_some());
        assert!(parse_date("2020-05-01T12:30:00Z").is_some());
        assert!(parse_date("01.05.2020").is_some());
        assert!(parse_date("05/01/2020").is_some());
        assert!(parse_date("").is_none());
        assert!(parse_date("garbage").is_none());
    }

    #[test]
    fn test_ratings_parse() {
        let xml = r#"<movie>
            <rating>6.5</rating>
            <votes>846</votes>
            <userrating>8</userrating>
            <ratings>
                <rating name="default" max="10" default="true"><value>5.8</value><votes>2100</votes></rating>
                <rating name="themoviedb"><value>8.9</value><votes>12345</votes></rating>
            </ratings>
        </movie>"#;
        let doc = parse_dom(xml);
        let root = doc.root.unwrap();
        let ratings = parse_ratings(&root);
        assert!(ratings.contains_key("NFO"));
        assert!(ratings.contains_key("user"));
        assert!(ratings.contains_key("tmdb")); // themoviedb → tmdb
        assert!((ratings["tmdb"].rating - 8.9).abs() < 0.01);
        assert_eq!(ratings["tmdb"].votes, 12345);
    }

    #[test]
    fn test_trailer_normalize() {
        // show/episode variant: plugin links are rewritten to watch URLs
        assert_eq!(
            normalize_trailer_show("plugin://plugin.video.youtube/play/?video_id=abc123"),
            Some("https://www.youtube.com/watch?v=abc123".to_string())
        );
        assert_eq!(
            normalize_trailer_show("https://example.com/trailer.mp4"),
            Some("https://example.com/trailer.mp4".to_string())
        );
        assert_eq!(normalize_trailer_show(""), None);

        // movie variant: raw text stored verbatim
        assert_eq!(
            normalize_trailer_movie("https://example.com/t.mp4"),
            Some("https://example.com/t.mp4".to_string())
        );
        assert_eq!(normalize_trailer_movie("plugin://plugin.video.youtube/play/?video_id=x"),
            Some("plugin://plugin.video.youtube/play/?video_id=x".to_string()));
        assert_eq!(normalize_trailer_movie(""), None);
    }
}
