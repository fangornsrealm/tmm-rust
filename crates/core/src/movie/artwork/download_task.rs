//! Task for downloading missing movie / movie-set artwork.
//!
//! The Java `MovieMissingArtworkDownloadTask` and `MovieSetMissingArtworkDownloadTask`
//! download the artwork a scraper resolved (poster, fanart, clearlogo, ...)
//! next to the media, skipping any file that is already present. This task
//! owns that loop + the "which are missing" selection using the shared
//! `download_to` helper.

use std::path::{Path, PathBuf};

use anyhow::Result;
use uuid::Uuid;

use crate::movie::artwork::helper::download_to;

/// A resolved artwork to download: its destination name (e.g. `poster.jpg`)
/// and the source URL.
#[derive(Debug, Clone)]
pub struct ResolvedArtwork {
    pub file_name: String,
    pub url: String,
}

fn download_into(folder: &Path, arts: &[ResolvedArtwork]) -> Vec<PathBuf> {
    let mut written = Vec::new();
    for a in arts {
        if a.url.trim().is_empty() {
            continue;
        }
        let dest = folder.join(&a.file_name);
        if dest.exists() {
            continue;
        }
        if download_to(&a.url, &dest).is_ok() {
            written.push(dest);
        }
    }
    written
}

/// Task for downloading missing artwork for a movie.
pub struct MovieMissingArtworkDownloadTask {
    #[allow(dead_code)] // identity, kept for the caller's bookkeeping
    movie_id: Uuid,
    folder: PathBuf,
    /// Artwork the scraper resolved for this movie.
    resolved: Vec<ResolvedArtwork>,
}

impl MovieMissingArtworkDownloadTask {
    pub fn new(movie_id: Uuid, folder: PathBuf, resolved: Vec<ResolvedArtwork>) -> Self {
        Self { movie_id, folder, resolved }
    }

    /// Execute: download each resolved artwork that is not already on disk.
    /// Returns the paths actually written.
    pub fn execute(&self) -> Result<Vec<PathBuf>> {
        let _ = std::fs::create_dir_all(&self.folder);
        Ok(download_into(self.folder.as_path(), &self.resolved))
    }
}

/// Task for downloading missing artwork for a movie set.
pub struct MovieSetMissingArtworkDownloadTask {
    #[allow(dead_code)]
    movie_set_id: Uuid,
    folder: PathBuf,
    resolved: Vec<ResolvedArtwork>,
}

impl MovieSetMissingArtworkDownloadTask {
    pub fn new(movie_set_id: Uuid, folder: PathBuf, resolved: Vec<ResolvedArtwork>) -> Self {
        Self { movie_set_id, folder, resolved }
    }

    /// Execute: download each resolved artwork that is not already on disk.
    pub fn execute(&self) -> Result<Vec<PathBuf>> {
        let _ = std::fs::create_dir_all(&self.folder);
        Ok(download_into(self.folder.as_path(), &self.resolved))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(name: &str, url: &str) -> ResolvedArtwork {
        ResolvedArtwork { file_name: name.into(), url: url.into() }
    }

    #[test]
    fn skips_empty_urls_and_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        // Pre-create poster.jpg so it should be skipped.
        std::fs::write(dir.path().join("poster.jpg"), b"x").unwrap();

        let task = MovieMissingArtworkDownloadTask::new(
            Uuid::new_v4(),
            dir.path().to_path_buf(),
            vec![
                art("poster.jpg", "http://x/poster.jpg"), // already exists -> skip
                art("fanart.jpg", ""),                    // empty url -> skip
                art("logo.png", "not-a-url"),             // invalid -> no crash, not written
            ],
        );
        let written = task.execute().unwrap();
        // Nothing valid & new to download: poster exists, others skipped.
        assert!(written.is_empty());
        assert!(dir.path().join("poster.jpg").exists());
        assert!(!dir.path().join("fanart.jpg").exists());
        assert!(!dir.path().join("logo.png").exists());
    }

    #[test]
    fn invalid_url_does_not_write_file_or_error_out() {
        let dir = tempfile::tempdir().unwrap();
        let task = MovieMissingArtworkDownloadTask::new(
            Uuid::new_v4(),
            dir.path().to_path_buf(),
            vec![art("poster.jpg", "not-a-url")],
        );
        let written = task.execute().unwrap();
        assert!(written.is_empty());
        assert!(!dir.path().join("poster.jpg").exists());
    }

    #[test]
    fn set_task_shares_behaviour() {
        let dir = tempfile::tempdir().unwrap();
        let task = MovieSetMissingArtworkDownloadTask::new(
            Uuid::new_v4(),
            dir.path().to_path_buf(),
            vec![art("poster.jpg", "")],
        );
        assert!(task.execute().unwrap().is_empty());
    }
}
