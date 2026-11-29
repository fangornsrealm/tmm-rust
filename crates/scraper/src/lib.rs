//! TMDB and Trakt scraper module

pub mod omdb;
pub mod tmdb;
pub mod trakt;

pub use omdb::{OmdbScraper, OmdbError};
pub use tmdb::{TmdbScraper, TmdbError};
pub use trakt::{TraktScraper, TraktError};
