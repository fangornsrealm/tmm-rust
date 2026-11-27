//! TMDB and Trakt scraper module

pub mod tmdb;
pub mod trakt;

pub use tmdb::{TmdbScraper, TmdbError};
pub use trakt::{TraktScraper, TraktError};
