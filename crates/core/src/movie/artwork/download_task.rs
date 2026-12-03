//! Task for downloading missing movie artwork

use std::path::PathBuf;
use uuid::Uuid;

use anyhow::Result;

/// Task for downloading missing artwork for a movie
pub struct MovieMissingArtworkDownloadTask {
    #[allow(dead_code)] // held for the (stub) implementation
    movie_id: Uuid,
}

impl MovieMissingArtworkDownloadTask {
    pub fn new(movie_id: Uuid) -> Self {
        Self { movie_id }
    }

    /// Execute the task and return downloaded artwork paths
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        // Implementation would download missing artwork
        Ok(Vec::new())
    }
}

/// Task for downloading missing artwork for a movie set
pub struct MovieSetMissingArtworkDownloadTask {
    #[allow(dead_code)] // held for the (stub) implementation
    movie_set_id: Uuid,
}

impl MovieSetMissingArtworkDownloadTask {
    pub fn new(movie_set_id: Uuid) -> Self {
        Self { movie_set_id }
    }

    /// Execute the task and return downloaded artwork paths
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        // Implementation would download missing artwork
        Ok(Vec::new())
    }
}
