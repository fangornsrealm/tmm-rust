//! AniDB response entities (title index rows + anime XML document data).
//!
//! AniDB offers two things tinyMediaManager uses:
//! - a gzipped `anime-titles.dat` index (lines `<aid>|<type>|<language>|<title>`)
//!   used for *search* (in-memory, no per-title HTTP calls), and
//! - an XML document `GET http://api.anidb.net:9001/httpapi?request=anime&apikey…&aid=N`
//!   used for *details* (titles, description, ratings, picture, episodes).
//!
//! Both parse into pure, offline-testable structs/functions.

/// One row of the `anime-titles.dat` title index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AniDbTitle {
    /// The AniDB anime id.
    pub ani_db_id: i32,
    /// Title type: `1` primary, `2` synonym, `3` short, `4` official.
    pub kind: i32,
    /// BCP-47 / AniDB language code (`en`, `ja`, `x-jat`, …).
    pub language: String,
    pub title: String,
}

/// Normalized AniDB anime details (from the XML document).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AniDbAnime {
    pub ani_db_id: i32,
    pub title: String,
    pub original_title: String,
    pub english_title: String,
    /// `startdate` as an ISO date string, empty if unknown.
    pub startdate: String,
    /// Release year parsed from `startdate` (0 if unknown).
    pub year: i32,
    pub plot: String,
    pub rating: f32,
    pub votes: u32,
    /// Poster URL (absolute), if any.
    pub poster_url: String,
    /// Episode count (`<episodecount>`).
    pub episode_count: u32,
    /// Tags from the anime (top-weighted).
    pub tags: Vec<String>,
    /// Episodes (`<episode>` entries) in absolute order.
    pub episodes: Vec<AniDbEpisode>,
}

/// A single episode in the AniDB XML (`<episode aid=… epno=…>`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AniDbEpisode {
    pub id: i32,
    /// Episode number within the anime (1-based, absolute).
    pub epno: i32,
    /// Season number (0 if the anime has no seasons).
    pub season: i32,
    /// Episode number within the season (1-based), if any.
    pub episode_in_season: i32,
    pub title: String,
    pub airdate: String,
    /// Runtime in seconds (0 if unknown).
    pub runtime: u32,
    pub summary: String,
    pub rating: f32,
    pub votes: u32,
}
