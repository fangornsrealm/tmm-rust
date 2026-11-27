//! Movie set remove dummy movies task

use anyhow::Result;
use crate::movie_set::MovieSet;

/// Task to remove dummy movies from movie sets
pub struct MovieSetRemoveDummyMoviesTask {
    movie_sets: Vec<MovieSet>,
}

impl MovieSetRemoveDummyMoviesTask {
    pub fn new(movie_sets: Vec<MovieSet>) -> Self {
        Self { movie_sets }
    }

    /// Execute the task and remove dummy movies from all movie sets
    pub async fn execute(&self) -> Result<Vec<MovieSet>> {
        let mut result = Vec::new();

        for movie_set in &self.movie_sets {
            // Placeholder - would remove dummy movies
            result.push(movie_set.clone());
        }

        Ok(result)
    }
}
