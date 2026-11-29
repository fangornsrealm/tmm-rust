//! TMDB, Trakt, OMDb and TVMaze scraper module

pub mod fernsehserien;
pub mod omdb;
pub mod ofdb;
pub mod tmdb;
pub mod trakt;
pub mod tvmaze;

pub use fernsehserien::{FernsehserienScraper, FernsehserienError};
pub use omdb::{OmdbScraper, OmdbError};
pub use ofdb::{OfdbScraper, OfdbError};
pub use tmdb::{TmdbScraper, TmdbError};
pub use trakt::{TraktScraper, TraktError};
pub use tvmaze::{TvMazeScraper, TvMazeError};
