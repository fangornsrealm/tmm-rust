//! TheSportsDB API (v1) response entities and normalized result types.
//!
//! TheSportsDB is a sports database. In tinyMediaManager it is used as a TV-show
//! source: a **league** (e.g. "Premier League") maps to a *show*, its **seasons**
//! to seasons, and the **events** (matches) within a season to *episodes*.
//!
//! The v1 API puts the API key in the URL path (`json/{api_key}/...`):
//!
//! - `json/{api_key}/searchfilename.php?d={query}` → `Leagues` (search by name/desc)
//! - `json/{api_key}/lookupleague.php?id={id}` → `Leagues` (one `LeagueDetail`)
//! - `json/{api_key}/search_all_seasons.php?id={id}` → `Seasons`
//! - `json/{api_key}/eventsseason.php?id={id}&s={season}` → `Events`
//!
//! The Java entities use `str`/`id`-prefixed field names (no `@SerializedName`),
//! so the JSON keys are exactly the snake_case field names below.

use serde::Deserialize;

/// A TheSportsDB league (a "show").
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TsdLeague {
    #[serde(default)]
    pub id_league: String,
    #[serde(default)]
    pub str_league: String,
    #[serde(default)]
    pub str_sport: String,
    #[serde(default)]
    pub str_league_alternate: Option<String>,
    #[serde(default, rename = "strLogo")]
    pub str_logo: Option<String>,
    #[serde(default)]
    pub str_badge: Option<String>,
}

/// A fully-detailed league (from `lookupleague.php`).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TsdLeagueDetail {
    #[serde(default)]
    pub id_league: String,
    #[serde(default)]
    pub str_league: String,
    #[serde(default)]
    pub str_sport: String,
    #[serde(default)]
    pub int_formed_year: Option<String>,
    #[serde(default)]
    pub date_first_event: Option<String>,
    #[serde(default)]
    pub str_country: Option<String>,
    #[serde(default, rename = "strDescriptionEN")]
    pub str_description_en: Option<String>,
    #[serde(default)]
    pub str_poster: Option<String>,
    #[serde(default, rename = "strBanner")]
    pub str_banner: Option<String>,
    #[serde(default)]
    pub str_badge: Option<String>,
    #[serde(default, rename = "strLogo")]
    pub str_logo: Option<String>,
}

/// A TheSportsDB season.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TsdSeason {
    #[serde(default)]
    pub str_season: String,
    #[serde(default)]
    pub str_poster: Option<String>,
    #[serde(default)]
    pub str_badge: Option<String>,
}

/// A TheSportsDB event (a match; an "episode").
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TsdEvent {
    #[serde(default)]
    pub id_event: String,
    #[serde(default)]
    pub str_event: String,
    #[serde(default, rename = "strEventAlternate")]
    pub str_event_alternate: Option<String>,
    #[serde(default)]
    pub str_league: Option<String>,
    #[serde(default)]
    pub str_season: Option<String>,
    #[serde(default)]
    pub str_home_team: Option<String>,
    #[serde(default)]
    pub str_away_team: Option<String>,
    #[serde(default)]
    pub str_description_en: Option<String>,
    #[serde(default)]
    pub date_event: Option<String>,
    #[serde(default)]
    pub str_time: Option<String>,
    #[serde(default)]
    pub str_venue: Option<String>,
    #[serde(default)]
    pub str_country: Option<String>,
    #[serde(default)]
    pub str_poster: Option<String>,
    #[serde(default)]
    pub str_video: Option<String>,
    #[serde(default)]
    pub str_status: Option<String>,
}

/// A normalized TheSportsDB "show" (league + seasons + event count).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TsdShowDetails {
    pub league_id: String,
    pub title: String,
    pub sport: String,
    pub country: Option<String>,
    pub year: Option<i32>,
    pub plot: String,
    pub poster: Option<String>,
    pub banner: Option<String>,
    pub seasons: Vec<TsdSeason>,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize)]
pub(crate) struct RawLeagues {
    #[serde(default)]
    pub leagues: Vec<TsdLeagueDetail>,
}

#[derive(Deserialize)]
pub(crate) struct RawSeasons {
    #[serde(default)]
    pub seasons: Vec<TsdSeason>,
}

#[derive(Deserialize)]
pub(crate) struct RawEvents {
    #[serde(default)]
    pub events: Vec<TsdEvent>,
}

/// The first league in a `lookupleague.php` / `searchfilename.php` response, or
/// `None` when the API returned no leagues.
pub fn first_league(raw: &RawLeagues) -> Option<&TsdLeagueDetail> {
    raw.leagues.first()
}

/// The leading year of a season label ("2021 - 2021-2022" → 2021), or `None`.
pub fn season_year(season: &str) -> Option<i32> {
    season
        .split(|c: char| !c.is_ascii_digit())
        .find(|p| p.len() == 4)
        .and_then(|y| y.parse().ok())
}

#[cfg(test)]
pub(crate) mod testdata {
    pub const LEAGUES_JSON: &str = r#"{
      "leagues": [
        {"idLeague": "4339", "strLeague": "Premier League", "strSport": "Soccer", "intFormedYear": "1992", "dateFirstEvent": "1992-08-15", "strCountry": "England", "strDescriptionEN": "The Premier League is the top level of the English football league system.", "strPoster": "https://www.thesportsdb.com/images/media/league/poster/xxx.jpg", "strBanner": "https://www.thesportsdb.com/images/media/league/banner/xxx.jpg", "strBadge": "https://www.thesportsdb.com/images/media/league/badge/xxx.png"},
        {"idLeague": "4350", "strLeague": "Championship", "strSport": "Soccer", "intFormedYear": "1992", "dateFirstEvent": "1992-08-15", "strCountry": "England", "strDescriptionEN": "The Football League Championship is the second tier.", "strPoster": "", "strBanner": "", "strBadge": ""}
      ]
    }"#;

    pub const SEASONS_JSON: &str = r#"{
      "seasons": [
        {"strSeason": "2021 - 2022", "strPoster": "https://www.thesportsdb.com/images/media/season/poster/a.jpg", "strBadge": ""},
        {"strSeason": "2022 - 2023", "strPoster": "", "strBadge": ""}
      ]
    }"#;

    pub const EVENTS_JSON: &str = r#"{
      "events": [
        {"idEvent": "111111", "strEvent": "Arsenal vs. Chelsea", "strLeague": "Premier League", "strSeason": "2021 - 2022", "strHomeTeam": "Arsenal", "strAwayTeam": "Chelsea", "strDescriptionEN": "Arsenal host Chelsea in a North London rivalry match.", "dateEvent": "2021-08-21", "strTime": "16:00:00", "strVenue": "Emirates Stadium", "strCountry": "England", "strPoster": "", "strVideo": "https://www.thesportsdb.com/api/v1/video/111111.mp4", "strStatus": "Match Finished"},
        {"idEvent": "222222", "strEvent": "Liverpool vs. Man United", "strLeague": "Premier League", "strSeason": "2021 - 2022", "strHomeTeam": "Liverpool", "strAwayTeam": "Man United", "strDescriptionEN": "", "dateEvent": "2021-09-25", "strTime": "15:00:00", "strVenue": "Anfield", "strCountry": "England", "strPoster": "", "strVideo": "", "strStatus": "Match Finished"}
      ]
    }"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_leagues() {
        let raw: RawLeagues = serde_json::from_str(testdata::LEAGUES_JSON).unwrap();
        assert_eq!(raw.leagues.len(), 2);
        assert_eq!(first_league(&raw).unwrap().id_league, "4339");
        assert_eq!(first_league(&raw).unwrap().str_league, "Premier League");
        assert_eq!(first_league(&raw).unwrap().str_sport, "Soccer");
        assert_eq!(first_league(&raw).unwrap().str_country.as_deref(), Some("England"));
        assert!(!first_league(&raw).unwrap().str_description_en.as_deref().unwrap().is_empty());
        assert!(first_league(&raw).unwrap().str_poster.as_deref().unwrap().contains("poster"));
    }

    #[test]
    fn parse_seasons_and_year() {
        let raw: RawSeasons = serde_json::from_str(testdata::SEASONS_JSON).unwrap();
        assert_eq!(raw.seasons.len(), 2);
        assert_eq!(season_year(&raw.seasons[0].str_season), Some(2021));
        assert_eq!(season_year(&raw.seasons[1].str_season), Some(2022));
        assert!(season_year("").is_none());
    }

    #[test]
    fn parse_events() {
        let raw: RawEvents = serde_json::from_str(testdata::EVENTS_JSON).unwrap();
        assert_eq!(raw.events.len(), 2);
        assert_eq!(raw.events[0].id_event, "111111");
        assert_eq!(raw.events[0].str_event, "Arsenal vs. Chelsea");
        assert_eq!(raw.events[0].str_home_team.as_deref(), Some("Arsenal"));
        assert_eq!(raw.events[0].str_away_team.as_deref(), Some("Chelsea"));
        assert_eq!(raw.events[0].date_event.as_deref(), Some("2021-08-21"));
        assert!(raw.events[0].str_video.as_deref().unwrap().ends_with(".mp4"));
        assert_eq!(raw.events[1].str_event, "Liverpool vs. Man United");
    }
}
