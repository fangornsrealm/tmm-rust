//! Movie subtitle search and download task

use std::path::PathBuf;
use anyhow::Result;
use crate::movie::Movie;

/// Task to search and download subtitles for movies
pub struct MovieSubtitleSearchAndDownloadTask {
    movies: Vec<Movie>,
    language: String,
    force_best_match: bool,
}

impl MovieSubtitleSearchAndDownloadTask {
    /// Create a new subtitle search and download task
    pub fn new(movies: Vec<Movie>, language: &str) -> Self {
        Self {
            movies,
            language: language.to_string(),
            force_best_match: false,
        }
    }

    /// Set whether to force best match
    pub fn set_force_best_match(&mut self, force: bool) {
        self.force_best_match = force;
    }

    /// Execute the task and download subtitles for all movies
    pub async fn execute(&self) -> Result<Vec<SubtitleResult>> {
        let mut results = Vec::new();

        for movie in &self.movies {
            let result = self.download_subtitles_for_movie(movie).await?;
            results.push(result);
        }

        Ok(results)
    }

    async fn download_subtitles_for_movie(&self, movie: &Movie) -> Result<SubtitleResult> {
        // Search for subtitles using hash
        let subtitles = self.search_subtitles(movie).await?;

        // Get the best matching subtitle
        let best = self.get_best_result(&subtitles, movie)?;

        // Download the subtitle
        let subtitle_path = self.download_subtitle(movie, &best).await?;

        Ok(SubtitleResult {
            movie_id: movie.id,
            subtitle_path,
            language: self.language.clone(),
            success: true,
        })
    }

    async fn search_subtitles(&self, _movie: &Movie) -> Result<Vec<SubtitleResult>> {
        // Placeholder - would search subtitle providers
        Ok(Vec::new())
    }

    fn get_best_result(&self, results: &[SubtitleResult], _movie: &Movie) -> Result<SubtitleResult> {
        if results.is_empty() {
            return Err(anyhow::anyhow!("No subtitles found"));
        }

        // For now, just return the first result
        Ok(results[0].clone())
    }

    async fn download_subtitle(&self, movie: &Movie, _subtitle: &SubtitleResult) -> Result<PathBuf> {
        // Placeholder - would download subtitle file
        let basename = movie.get_basename().unwrap_or_default();
        let filename = format!("{}.srt", basename);
        let path = movie.file_path.as_ref().map(|p| p.join(&filename)).unwrap_or_default();
        Ok(path)
    }
}

/// Result of subtitle search/download operation
#[derive(Debug, Clone)]
pub struct SubtitleResult {
    pub movie_id: uuid::Uuid,
    pub subtitle_path: PathBuf,
    pub language: String,
    pub success: bool,
}
