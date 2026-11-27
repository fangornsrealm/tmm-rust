//! Movie trailer download task

use anyhow::Result;
use crate::movie::{Movie, Trailer};

/// Task to download the best trailer for a movie
pub struct MovieTrailerDownloadTask {
    movie: Movie,
}

impl MovieTrailerDownloadTask {
    pub fn new(movie: Movie) -> Self {
        Self { movie }
    }

    /// Execute the task and download the trailer
    pub async fn execute(&self) -> Result<Vec<Trailer>> {
        // Placeholder - would download from YouTube or other sources
        Ok(Vec::new())
    }
}
