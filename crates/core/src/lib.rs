pub mod movie;
pub mod tvshow;
pub mod media_file;
pub mod message;
pub mod task;
pub mod storage;
pub mod filenaming;
pub mod image_cache;
pub mod nfo;
pub mod entities;
pub mod movie_set;
pub mod scan;
pub mod export;

// Re-export common types
pub use movie::{Movie, Person, Rating, Trailer};
pub use movie::list::MovieList;
pub use tvshow::{TvShow, Season, Episode};

// Re-export artwork modules from movie/artwork
pub use movie::artwork::{MovieArtworkHelper, MovieSetArtworkHelper, MovieMissingArtworkDownloadTask, MovieSetMissingArtworkDownloadTask};

// Re-export entities
pub use entities::{MediaFileType, MediaFile, MediaGenres};

// Re-export movie settings
pub use movie::settings::MovieSettings;

// Re-export movie set
pub use movie_set::MovieSet;
