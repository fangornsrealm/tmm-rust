//! Movie extra image fetcher task

use std::path::PathBuf;
use anyhow::Result;
use crate::movie::Movie;
use crate::entities::MediaFileType;

/// Task to fetch extra images (extrafanart, extrathumb) for a movie
pub struct MovieExtraImageFetcherTask {
    movie: Movie,
    image_type: MediaFileType,
}

impl MovieExtraImageFetcherTask {
    /// Create a new extra image fetcher task
    pub fn new(movie: Movie, image_type: MediaFileType) -> Self {
        Self { movie, image_type }
    }

    /// Execute the task and fetch extra images
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        let mut fetched_paths = Vec::new();

        match self.image_type {
            MediaFileType::EXTRAFANART => {
                let paths = self.download_extra_fanart().await?;
                fetched_paths.extend(paths);
            }
            MediaFileType::EXTRATHUMB => {
                let paths = self.download_extra_thumbs().await?;
                fetched_paths.extend(paths);
            }
            _ => {
                return Err(anyhow::anyhow!("Unsupported image type for extra fetcher"));
            }
        }

        Ok(fetched_paths)
    }

    async fn download_extra_fanart(&self) -> Result<Vec<PathBuf>> {
        // Placeholder: a real implementation would download extrafanart next to the movie.
        let _folder = self.movie.file_path.as_ref().map(|p| p.join("extrafanart"));
        Ok(Vec::new())
    }

    async fn download_extra_thumbs(&self) -> Result<Vec<PathBuf>> {
        // Placeholder: a real implementation would download extrathumbs next to the movie.
        let _folder = self.movie.file_path.as_ref().map(|p| p.join("extrathumbs"));
        Ok(Vec::new())
    }
}
