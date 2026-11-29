//! TVMaze API response entities and the normalized result types.
//!
//! Mirrors what the Java `TvMazeTvShowMetadataProvider` consumes from the
//! `api.tvmaze.com` JSON API (no API key required).

use serde::Deserialize;

/// A search result from TVMaze `/search/shows`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TvMazeSearchResult {
    /// TVMaze relevance score block (e.g. `{"_base": "exact", "result": 1.0}`).
    #[serde(default)]
    pub score: Option<TvMazeScore>,
    pub show: TvMazeShow,
}

/// TVMaze search score block.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeScore {
    #[serde(default)]
    pub result: Option<f64>,
}

/// A TVMaze show (used both in search results and `/lookup/shows`).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeShow {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub r#type: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub average_runtime: Option<u32>,
    #[serde(default)]
    pub premiered: String,
    #[serde(default)]
    pub ended: String,
    #[serde(default)]
    pub network: Option<TvMazeNamed>,
    #[serde(default, rename = "webChannel")]
    pub web_channel: Option<TvMazeNamed>,
    #[serde(default)]
    pub rating: Option<TvMazeRating>,
    #[serde(default)]
    pub externals: Option<TvMazeExternalIds>,
    #[serde(default)]
    pub image: Option<TvMazeImage>,
    /// Summary with HTML tags (`<br />` etc.) — strip before display.
    #[serde(default)]
    pub summary: String,
}

impl TvMazeShow {
    /// The year extracted from the premiered date.
    pub fn year(&self) -> Option<i32> {
        self.premiered.get(..4).and_then(|y| y.parse().ok())
    }

    /// Summary with HTML tags removed (TVMaze embeds `<br />` and `<i>`).
    pub fn plot_text(&self) -> String {
        strip_html(&self.summary)
    }

    /// IMDb id, if known.
    pub fn imdb_id(&self) -> Option<&str> {
        self.externals.as_ref().and_then(|e| e.imdb_id.as_deref())
    }
}

/// A named TVMaze entity (network, web channel, person, character).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeNamed {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

/// TVMaze rating block.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeRating {
    #[serde(default)]
    pub average: Option<f32>,
}

/// TVMaze external ids (`thetvdb`/`tvrage` may be a number or a string).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeExternalIds {
    #[serde(default, rename = "tvrage", deserialize_with = "de_flex_str")]
    pub thetvdb_id: Option<String>,
    #[serde(default, rename = "thetvdb", deserialize_with = "de_flex_str")]
    pub tvdb_alias: Option<String>,
    #[serde(default, rename = "imdb", deserialize_with = "de_flex_str")]
    pub imdb_id: Option<String>,
}

/// Deserialize a field that may be a JSON string or a number into `Option<String>`.
fn de_flex_str<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.map(|v| match v {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    }))
}

/// TVMaze image block.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeImage {
    #[serde(default)]
    pub medium: String,
    #[serde(default)]
    pub original: String,
}

/// A cast member.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeCast {
    #[serde(default)]
    pub person: TvMazeNamed,
    #[serde(default)]
    pub role: Option<TvMazeNamed>,
}

/// A season (from `/lookup/shows` embed).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeSeason {
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub episode_order: Option<String>,
}

/// An episode (from `/shows/{id}/episodes` or `/seasons/{id}/episodes`).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeEpisode {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub season: u32,
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub airdate: String,
    #[serde(default)]
    pub airtimes: Option<serde_json::Value>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default, rename = "_embedded")]
    pub embedded: Option<TvMazeEmbed>,
}

/// Embedded guest cast/crew on an episode.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TvMazeEmbed {
    #[serde(default)]
    pub guestcast: Vec<TvMazeCast>,
}

/// A normalized episode for the TMM core model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TvMazeEpisodeData {
    pub episode_number: u32,
    pub season_number: u32,
    pub title: String,
    pub plot: String,
    pub airdate: String,
    pub runtime: Option<u32>,
}

/// Strip minimal HTML (`<br>`, `<i>`, `<b>`, ...) from a TVMaze summary.
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if c == '<' {
            let rest = &s[i..];
            let end = rest.find('>').map(|p| i + p + 1).unwrap_or(s.len());
            let tag = &s[i..end];
            if tag.to_ascii_lowercase().starts_with("<br") {
                out.push('\n');
            }
            i = end;
            continue;
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"[
      {
        "score": {"_base": "exact", "result": 1.0},
        "show": {
          "id": 81,
          "name": "Breaking Bad",
          "type": "Scripted",
          "language": "English",
          "genres": ["Drama", "Crime"],
          "status": "Ended",
          "runtime": 47,
          "premiered": "2008-01-20",
          "ended": "2013-09-29",
          "network": {"id": 7, "name": "AMC"},
          "rating": {"average": 9.3},
          "externals": {"tvrage": 81189, "thetvdb": 81189, "imdb": "tt0903747"},
          "image": {"medium": "https://media.tvmaze.com/images/media/screenshots/show/81/breakingbad-679.jpg", "original": "https://media.tvmaze.com/images/media/screenshots/show/81/breakingbad-679_original.jpg"},
          "summary": "Walter White is a high school chemistry teacher diagnosed with cancer.<br /><i>He turns to a life of crime.</i>"
        }
      },
      {
        "score": {"_base": "name", "result": 0.8},
        "show": {
          "id": 100,
          "name": "Breaking Bad: A New Generation",
          "type": "Scripted",
          "premiered": "2020-01-01",
          "status": "Running",
          "network": {"id": 99, "name": "FX"}
        }
      }
    ]"#;

    pub const LOOKUP_JSON: &str = r#"{
      "id": 81,
      "name": "Breaking Bad",
      "type": "Scripted",
      "language": "English",
      "genres": ["Drama", "Crime"],
      "status": "Ended",
      "runtime": 47,
      "averageRuntime": 47,
      "premiered": "2008-01-20",
      "ended": "2013-09-29",
      "network": {"id": 7, "name": "AMC"},
      "rating": {"average": 9.3},
      "externals": {"tvrage": 81189, "thetvdb": 81189, "imdb": "tt0903747"},
      "image": {"medium": "https://media.tvmaze.com/images/media/screenshots/show/81/breakingbad-679.jpg"},
      "summary": "Walter White is a high school chemistry teacher.<br /><b>He turns to crime.</b>"
    }"#;

    const EPISODES_JSON: &str = r#"[
      {
        "id": 42903,
        "season": 1,
        "number": 1,
        "airdate": "2008-01-20",
        "runtime": 59,
        "name": "Pilot",
        "summary": "A chemistry teacher is diagnosed with cancer.",
        "_embedded": {"guestcast": [{"person": {"name": "Bryan Cranston"}, "role": {"name": "Walter White"}}]}
      },
      {
        "id": 42904,
        "season": 1,
        "number": 2,
        "airdate": "2008-01-25",
        "runtime": 50,
        "name": "Cat's in the Bag...",
        "summary": ""
      }
    ]"#;

    #[test]
    fn parse_search_results() {
        let r = crate::tvmaze::parse_search(SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].show.name, "Breaking Bad");
        assert_eq!(r[0].show.year(), Some(2008));
        assert_eq!(r[0].show.status, "Ended");
        assert_eq!(r[0].show.network.as_ref().map(|n| n.name.as_str()), Some("AMC"));
        assert_eq!(r[0].show.rating.as_ref().and_then(|r| r.average), Some(9.3));
        assert_eq!(r[0].show.externals.as_ref().and_then(|e| e.thetvdb_id.as_deref()), Some("81189"));
        // HTML stripped in the plot; <br> becomes a newline.
        assert_eq!(r[0].show.plot_text(), "Walter White is a high school chemistry teacher diagnosed with cancer.\nHe turns to a life of crime.");
        assert!(!r[1].show.name.contains("Breaking Bad: A New Generation") || r[1].show.id == 100);
    }

    #[test]
    fn parse_lookup_show() {
        let d = crate::tvmaze::parse_lookup(LOOKUP_JSON).unwrap();
        assert_eq!(d.name, "Breaking Bad");
        assert_eq!(d.year(), Some(2008));
        assert_eq!(d.runtime, Some(47));
        assert_eq!(d.genres, vec!["Drama".to_string(), "Crime".to_string()]);
        assert_eq!(d.status, "Ended");
        assert_eq!(d.image.as_ref().map(|i| i.medium.len()), Some(lookup_medium_len()));
    }

    fn lookup_medium_len() -> usize {
        "https://media.tvmaze.com/images/media/screenshots/show/81/breakingbad-679.jpg".len()
    }

    #[test]
    fn parse_episodes() {
        let eps = crate::tvmaze::parse_episodes(EPISODES_JSON).unwrap();
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].season, 1);
        assert_eq!(eps[0].number, 1);
        assert_eq!(eps[0].name, "Pilot");
        assert_eq!(eps[0].runtime, Some(59));
    if let Some(embed) = &eps[0].embedded {
        assert_eq!(embed.guestcast.len(), 1);
    }
        assert_eq!(eps[1].number, 2);
    }

    #[test]
    fn strip_html_removes_tags() {
        assert_eq!(strip_html("a<br />b"), "a\nb");
        assert_eq!(strip_html("a<br>b"), "a\nb");
        assert_eq!(strip_html("a<i>b</i>"), "ab");
        assert_eq!(strip_html("plain"), "plain");
    }
}
