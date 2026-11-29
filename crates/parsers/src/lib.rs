//! NFO / MediaInfo parsing for tinyMediaManager (Rust port).
//!
//! Faithful ports of the Java connectors in
//! `reference_src/tinyMediaManager/.../connector/`:
//! * [`movie`] — `MovieNfoParser` (Kodi `<movie>` / NextPVR `<recording>`)
//! * [`tvshow::show`] — `TvShowNfoParser` (Kodi `<tvshow>`)
//! * [`tvshow::season`] — `TvShowSeasonNfoParser` (Kodi `<season>`)
//! * [`tvshow::episode`] — `TvShowEpisodeNfoParser` (Kodi `<episodedetails>` /
//!   NextPVR `<recording>`)
//! * [`mediainfo`] — `MediaInfoXMLParser`
//!
//! Every parsed field is stored in the core entities
//! (`tmm_core::movie::Movie`, `tmm_core::tvshow::{TvShow, Season, Episode}`).

pub mod batch_loader;
pub mod common;
pub mod mediainfo;
pub mod movie;
pub mod tvshow;

pub use common::{ParseError, ParseResult};
pub use movie::{MovieNfo, parse_nfo_content as parse_movie_nfo_content, parse_nfo_file as parse_movie_nfo_file};
pub use tvshow::episode::{EpisodeNfo, EpisodeNfoItem};
pub use tvshow::season::SeasonNfo;
pub use tvshow::show::TvShowNfo;
