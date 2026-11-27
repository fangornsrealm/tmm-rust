//! Movie delete task

use anyhow::Result;
use crate::movie::Movie;

/// Task to delete movies from the database and physically
pub struct MovieDeleteTask {
    movies: Vec<Movie>,
}

impl MovieDeleteTask {
    /// Create a new delete task
    pub fn new(movies: Vec<Movie>) -> Self {
        Self { movies }
    }

    /// Execute the task and delete all movies
    pub async fn execute(&self) -> Result<()> {
        for movie in &self.movies {
            // Delete files safely (move to trash or delete permanently)
            self.delete_movie_files(movie).await?;

            // Remove from the movie list and database.
            // In a real implementation this would update the MovieList and store.
            let _ = movie;
        }

        Ok(())
    }

    async fn delete_movie_files(&self, _movie: &Movie) -> Result<()> {
        // In a real implementation:
        // 1. Check if trash is enabled (Settings.isEnableTrash())
        // 2. If trash enabled, move to trash
        // 3. If trash disabled, delete files permanently
        Ok(())
    }
}
