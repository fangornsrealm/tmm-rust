//! Media scraper module — TMDB, Trakt, OMDb, TVMaze, OFDB, Fernsehserien,
//! MPDb.tv and more. Each provider lives in its own sub-module with pure
//! `parse_*` functions over canned JSON/HTML so they can be unit-tested
//! offline.

pub mod fernsehserien;
pub mod moviemeter;
pub mod mpdbtv;
pub mod omdb;
pub mod ofdb;
pub mod thetvdb;
pub mod tmdb;
pub mod trakt;
pub mod tvmaze;

pub use fernsehserien::{FernsehserienScraper, FernsehserienError};
pub use moviemeter::{MoviemeterScraper, MoviemeterError};
pub use mpdbtv::{MpdbScraper, MpdbError};
pub use omdb::{OmdbScraper, OmdbError};
pub use ofdb::{OfdbScraper, OfdbError};
pub use thetvdb::{TheTvDbScraper, TheTvDbError};
pub use tmdb::{TmdbScraper, TmdbError};
pub use trakt::{TraktScraper, TraktError};
pub use tvmaze::{TvMazeScraper, TvMazeError};
