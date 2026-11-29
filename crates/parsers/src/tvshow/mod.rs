//! TV show NFO parsing module.

pub mod episode;
pub mod season;
pub mod show;

pub use episode::{EpisodeNfo, EpisodeNfoItem, parse_nfo_content as parse_episode_nfo_content, parse_nfo_file as parse_episode_nfo_file};
pub use season::{SeasonNfo, parse_nfo_content as parse_season_nfo_content, parse_nfo_file as parse_season_nfo_file};
pub use show::{TvShowNfo, parse_nfo_content as parse_tvshow_nfo_content, parse_nfo_file as parse_tvshow_nfo_file};
