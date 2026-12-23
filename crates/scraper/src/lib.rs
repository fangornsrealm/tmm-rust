//! Media scraper module — TMDB, Trakt, OMDb, TVMaze, OFDB, Fernsehserien,
//! MPDb.tv, IMDb, AniDB, anime-offline-db, fanart.tv, and more. Each provider
//! lives in its own sub-module with pure `parse_*` functions over canned
//! JSON/HTML so they can be unit-tested offline.

pub mod anidb;
pub mod animeofflinedb;
pub mod fanarttv;
pub mod fernsehserien;
pub mod hdtrailersnet;
pub mod imdb;
pub mod kodi;
pub mod mdblist;
pub mod moviemeter;
pub mod mpdbtv;
pub mod ofdb;
pub mod omdb;
pub mod opensubtitles;
pub mod opensubtitles_com;
pub mod shared;
pub mod subdl;
pub mod thesportsdb;
pub mod thetvdb;
pub mod tmdb;
pub mod trakt;
pub mod tvmaze;
pub mod universal;
pub mod yifysubtitles;

pub use anidb::{AniDbError, AniDbScraper};
pub use animeofflinedb::{AnimeOfflineDb, AnimeOfflineDbError};
pub use fanarttv::{FanartTvError, FanartTvScraper};
pub use fernsehserien::{FernsehserienError, FernsehserienScraper};
pub use hdtrailersnet::{HdTrailersNetError, HdTrailersNetScraper};
pub use imdb::{ImdbError, ImdbScraper};
pub use kodi::{KodiScraperError, KodiScraperClient};
pub use mdblist::{MdbListError, MdbListScraper};
pub use moviemeter::{MoviemeterError, MoviemeterScraper};
pub use mpdbtv::{MpdbError, MpdbScraper};
pub use ofdb::{OfdbError, OfdbScraper};
pub use omdb::{OmdbError, OmdbScraper};
pub use opensubtitles::{OpenSubtitlesError, OpenSubtitlesScraper};
pub use opensubtitles_com::{OpenSubtitlesComError, OpenSubtitlesComScraper};
pub use subdl::{SubdlError, SubdlScraper};
pub use thesportsdb::{TheSportsDbError, TheSportsDbScraper};
pub use thetvdb::{TheTvDbError, TheTvDbScraper};
pub use tmdb::{TmdbError, TmdbScraper};
pub use trakt::{TraktError, TraktScraper};
pub use tvmaze::{TvMazeError, TvMazeScraper};
pub use universal::{UniversalMovieScraper, UniversalTvShowScraper};
pub use yifysubtitles::{YifySubtitlesError, YifySubtitlesScraper};
