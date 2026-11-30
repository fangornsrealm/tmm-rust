//! Media scraper module — TMDB, Trakt, OMDb, TVMaze, OFDB, Fernsehserien,
//! MPDb.tv and more. Each provider lives in its own sub-module with pure
//! `parse_*` functions over canned JSON/HTML so they can be unit-tested
//! offline.

pub mod fernsehserien;
pub mod moviemeter;
pub mod mpdbtv;
pub mod ofdb;
pub mod omdb;
pub mod thesportsdb;
pub mod thetvdb;
pub mod tmdb;
pub mod trakt;
pub mod tvmaze;

pub use fernsehserien::{FernsehserienError, FernsehserienScraper};
pub use moviemeter::{MoviemeterError, MoviemeterScraper};
pub use mpdbtv::{MpdbError, MpdbScraper};
pub use ofdb::{OfdbError, OfdbScraper};
pub use omdb::{OmdbError, OmdbScraper};
pub use thetvdb::{TheTvDbError, TheTvDbScraper};
pub use tmdb::{TmdbError, TmdbScraper};
pub use trakt::{TraktError, TraktScraper};
pub use tvmaze::{TvMazeError, TvMazeScraper};
