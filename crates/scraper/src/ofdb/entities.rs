//! OFDB (ofdb.de) API response entities and normalized result types.
//!
//! OFDB is a German movie database scraped from HTML (no API key). This mirrors
//! the `OfdbMovieMetadataProvider` of tinyMediaManager, whose search results
//! live in a `<tbody id="TabelleBody">` table and whose detail page carries
//! `itemprop` microdata for title, image, genre, country, rating and plot.

use regex::Regex;

/// A search result from the OFDB `suchergebnis` results table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfdbSearchResult {
    /// The OFDB movie id (digits after `film/` in the detail URL).
    pub ofdb_id: String,
    pub title: String,
    /// The year, if known.
    pub year: Option<i32>,
    /// Poster URL (absolute), if available.
    pub poster_url: Option<String>,
    /// Match score from OFDB, 0.0-1.0 (the table shows e.g. "87%").
    pub score: f64,
    /// The detail page URL.
    pub detail_url: String,
}

/// A cast/crew member from the OFDB `/details` page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfdbPerson {
    pub name: String,
    /// The OFDB person id (digits after `person/`), if any.
    pub ofdb_person_id: Option<String>,
    pub role: String,
    /// Person type bucket ("actor", "director", "writer", "producer", "composer", "editor", "other").
    pub kind: String,
}

/// Normalized OFDB movie details.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfdbMovieDetails {
    pub ofdb_id: String,
    pub imdb_id: Option<String>,
    pub title: String,
    pub year: Option<i32>,
    pub original_title: Option<String>,
    pub plot: String,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub rating: Option<f32>,
    pub votes: Option<u32>,
    pub people: Vec<OfdbPerson>,
}

/// Extract the first capture group of `pattern` from `haystack`, or `None`.
/// Mirrors the Java `StrgUtils.substr`.
pub fn substr(haystack: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    Some(re.captures(haystack)?.get(1)?.as_str().to_string())
}

/// Return the full (group 0) match of `pattern` in `haystack`, or `None`.
pub fn find(haystack: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    Some(re.find(haystack)?.as_str().to_string())
}

/// Parse a "Title YEAR" or "Title (YEAR)" heading into (title, year), mirroring
/// the Java `parseTitle`.
pub fn parse_title(title: &str) -> (String, Option<i32>) {
    let re = Regex::new(r"(.*?)\s+\(?(\d{4})\)?$").unwrap();
    if let Some(c) = re.captures(title) {
        (c[1].trim().to_string(), c[2].parse().ok())
    } else {
        (title.trim().to_string(), None)
    }
}

/// Extract an integer from a string that may contain surrounding text
/// (mirrors the Java `MetadataUtil.parseInt`).
pub fn parse_int(s: &str) -> Option<i32> {
    s.chars().find(|c| c.is_ascii_digit()).map(|_| {
        s.chars()
            .filter(|c| c.is_ascii_digit())
            .take(4)
            .collect::<String>()
            .parse::<i32>()
            .unwrap_or(0)
    })
}

/// Strip the "Die/Der/Das/The/A/An " article prefix from a sortable title,
/// mirroring the Java `removeCommonSortableName`.
pub fn remove_sortable_name(title: &str) -> String {
    let t = title.trim();
    for prefix in ["Die ", "Der ", "Das ", "The ", "A ", "An "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
    t.to_string()
}

/// Map an OFDB (German) genre to its English TMM genre, mirroring the Java
/// `getTmmGenre`.
pub fn map_genre(genre: &str) -> Option<String> {
    let g = genre.trim();
    if g.is_empty() {
        return None;
    }
    let en = match g {
        "Abenteuer" => "Adventure",
        "Action" => "Action",
        "Amateur" => "Indie",
        "Animation" | "Animationsfilm" => "Animation",
        "Anime" => "Anime",
        "Biographie" => "Biography",
        "Dokumentation" | "Dokumentarfilm" => "Documentary",
        "Drama" => "Drama",
        "Eastern" => "Eastern",
        "Erotik" | "Hardcore" | "Sex" => "Erotic",
        "Essayfilm" | "Experimentalfilm" => "Indie",
        "Fantasy" => "Fantasy",
        "Grusel" | "Horror" | "Splatter" => "Horror",
        "Heimatfilm" | "TV-Film" | "TV-Pilotfilm" => "TV Movie",
        "Historienfilm" => "History",
        "Kampfsport" | "Sportfilm" => "Sport",
        "Katastrophen" => "Disaster",
        "Kinder-/Familienfilm" => "Family",
        "Komödie" => "Comedy",
        "Krieg" => "War",
        "Krimi" => "Crime",
        "Kurzfilm" => "Short",
        "Liebe/Romantik" => "Romance",
        "Mondo" => "Documentary",
        "Musikfilm" => "Music",
        "Mystery" => "Mystery",
        "Science-Fiction" => "Science Fiction",
        "Serial" | "TV-Mini-Serie" | "TV-Serie" | "Webminiserie" | "Webserie" => "Series",
        "Stummfilm" => "Silent Movie",
        "Thriller" => "Thriller",
        "Tierfilm" => "Animal",
        "Western" => "Western",
        other => return Some(other.to_string()),
    };
    Some(en.to_string())
}

/// Remove inline HTML tags and decode common entities (a light `Jsoup.text()`).
pub fn strip_tags(s: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    let no_tags = re.replace_all(s, "").to_string();
    no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_title_variants() {
        assert_eq!(parse_title("Avatar - Aufbruch nach Pandora (2009)"), ("Avatar - Aufbruch nach Pandora".to_string(), Some(2009)));
        assert_eq!(parse_title("Matrix 1999"), ("Matrix".to_string(), Some(1999)));
        assert_eq!(parse_title("Just A Title"), ("Just A Title".to_string(), None));
    }

    #[test]
    fn substr_extracts_group() {
        assert_eq!(substr("https://www.ofdb.de/film/188514,Avatar/", r"film/(\d+),"), Some("188514".to_string()));
        assert_eq!(substr("no match here", r"film/(\d+),"), None);
    }

    #[test]
    fn parse_int_from_text() {
        assert_eq!(parse_int("2009"), Some(2009));
        assert_eq!(parse_int("1999-2003"), Some(1999));
        assert_eq!(parse_int("keine"), None);
    }

    #[test]
    fn remove_sortable_name_drops_articles() {
        assert_eq!(remove_sortable_name("Die Hard"), "Hard");
        assert_eq!(remove_sortable_name("The Matrix"), "Matrix");
        assert_eq!(remove_sortable_name("Inception"), "Inception");
    }

    #[test]
    fn map_genre_maps_german() {
        assert_eq!(map_genre("Abenteuer").as_deref(), Some("Adventure"));
        assert_eq!(map_genre("Komödie").as_deref(), Some("Comedy"));
        assert_eq!(map_genre("Grusel").as_deref(), Some("Horror"));
        // Unknown genres pass through.
        assert_eq!(map_genre("Something New").as_deref(), Some("Something New"));
        assert!(map_genre("").is_none());
    }

    #[test]
    fn strip_tags_removes_markup() {
        assert_eq!(strip_tags("<i>Avatar</i> &amp; the rest"), "Avatar & the rest");
        assert_eq!(strip_tags("plain"), "plain");
    }
}
