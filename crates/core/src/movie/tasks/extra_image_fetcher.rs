//! Movie extra image fetcher task.
//!
//! The Java `MovieExtraImageFetcherTask` downloads *extrafanart* and
//! *extrathumb* images (Kodi folders `extrafanart/` and `extrathumbs/`) for
//! a movie, skipping files that already exist. This task owns the pure
//! selection + download loop on top of the shared `download_to` helper.

use std::path::PathBuf;

use anyhow::Result;
use crate::entities::MediaFileType;
use crate::movie::Movie;
use crate::movie::artwork::helper::download_to;

/// A resolved extra image to download.
#[derive(Debug, Clone)]
pub struct ExtraImage {
    /// Destination file name inside the extra-* folder (e.g. `disc 1.jpg`).
    pub file_name: String,
    pub url: String,
}

/// Task to fetch extra images (extrafanart, extrathumb) for a movie.
pub struct MovieExtraImageFetcherTask {
    movie: Movie,
    image_type: MediaFileType,
    /// Resolved images the scraper found for this movie + image type.
    images: Vec<ExtraImage>,
}

impl MovieExtraImageFetcherTask {
    pub fn new(movie: Movie, image_type: MediaFileType, images: Vec<ExtraImage>) -> Self {
        Self { movie, image_type, images }
    }

    /// The Kodi folder this image type is written to (relative to the movie dir).
    pub fn subfolder(&self) -> Result<&'static str> {
        match self.image_type {
            MediaFileType::EXTRAFANART => Ok("extrafanart"),
            MediaFileType::EXTRATHUMB => Ok("extrathumbs"),
            _ => Err(anyhow::anyhow!("Unsupported image type for extra fetcher")),
        }
    }

    /// The destination directory for this task's images.
    pub fn target_dir(&self) -> Result<PathBuf> {
        let Some(folder) = self.movie.get_folder() else {
            return Err(anyhow::anyhow!("movie has no video file / folder"));
        };
        Ok(folder.join(self.subfolder()?))
    }

    /// Execute: download each resolved image that is not already on disk.
    /// Returns the paths actually written.
    pub fn execute(&self) -> Result<Vec<PathBuf>> {
        let dir = self.target_dir()?;
        let _ = std::fs::create_dir_all(&dir);
        let mut written = Vec::new();
        for img in &self.images {
            if img.url.trim().is_empty() {
                continue;
            }
            let dest = dir.join(&img.file_name);
            if dest.exists() {
                continue;
            }
            if download_to(&img.url, &dest).is_ok() {
                written.push(dest);
            }
        }
        Ok(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subfolder_matches_image_type() {
        let task = MovieExtraImageFetcherTask::new(Movie::new(), MediaFileType::EXTRATHUMB, vec![]);
        assert_eq!(task.subfolder().unwrap(), "extrathumbs");
        let task = MovieExtraImageFetcherTask::new(Movie::new(), MediaFileType::EXTRAFANART, vec![]);
        assert_eq!(task.subfolder().unwrap(), "extrafanart");
        let task = MovieExtraImageFetcherTask::new(Movie::new(), MediaFileType::POSTER, vec![]);
        assert!(task.subfolder().is_err());
    }

    #[test]
    fn target_dir_under_movie_folder() {
        let mut movie = Movie::new();
        movie.file_path = Some(PathBuf::from("/movies/Inception/Inception.mkv"));
        let task = MovieExtraImageFetcherTask::new(movie, MediaFileType::EXTRAFANART, vec![]);
        assert_eq!(task.target_dir().unwrap(), PathBuf::from("/movies/Inception/extrafanart"));
    }

    #[test]
    fn skips_existing_and_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let movie_dir = dir.path().join("Inception");
        std::fs::create_dir_all(&movie_dir).unwrap();
        let video = movie_dir.join("Inception.mkv");
        std::fs::write(&video, b"x").unwrap();
        let extra = movie_dir.join("extrafanart");
        std::fs::create_dir_all(&extra).unwrap();
        std::fs::write(extra.join("disc 1.jpg"), b"x").unwrap(); // already exists

        let mut movie = Movie::new();
        movie.file_path = Some(video.clone());
        let task = MovieExtraImageFetcherTask::new(
            movie,
            MediaFileType::EXTRAFANART,
            vec![
                ExtraImage { file_name: "disc 1.jpg".into(), url: "http://x/d1.jpg".into() },
                ExtraImage { file_name: "disc 2.jpg".into(), url: "".into() },
            ],
        );
        let written = task.execute().unwrap();
        assert!(written.is_empty());
        assert!(movie_dir.join("extrafanart").join("disc 1.jpg").exists());
        assert!(!movie_dir.join("extrafanart").join("disc 2.jpg").exists());
    }
}
