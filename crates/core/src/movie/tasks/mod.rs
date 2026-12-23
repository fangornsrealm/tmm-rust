//! Movie tasks - scraping, renaming, downloading, and datasource operations.

pub mod ard_detector;
pub mod assign_movieset;
pub mod delete;
pub mod extra_image_fetcher;
pub mod fetch_ratings;
pub mod find_missing;
pub mod remove_datasource;
pub mod rename;
pub mod scrape;
pub mod subtitle_download;
pub mod trailer_download;
pub mod update_datasource;

pub use assign_movieset::MovieAssignMovieSetTask;
pub use delete::MovieDeleteTask;
pub use extra_image_fetcher::MovieExtraImageFetcherTask;
pub use fetch_ratings::MovieFetchRatingsTask;
pub use find_missing::MovieFindMissingTask;
pub use remove_datasource::MovieRemoveDatasourceTask;
pub use rename::{MovieRenamer, MovieRenamerProfile, MovieRenameTask};
pub use scrape::{
    MovieHit, MovieMetadataProvider, MovieScrapeParams, MovieScrapeTask, MovieSearchAndScrapeOptions,
    ScraperMetadataConfig, ScrapeReport,
};
pub use subtitle_download::{MovieSubtitleSearchAndDownloadTask, SubtitleResult};
pub use trailer_download::{download_trailer_file, is_youtube_url, MovieTrailerDownloadTask};
pub use update_datasource::{MovieUpdateDatasourceTask, UpdateMode};
