//! Movie assign movie set task

use anyhow::Result;
use crate::movie::Movie;

/// Task to assign movies to movie sets based on collection IDs
pub struct MovieAssignMovieSetTask {
    movies_to_scrape: Vec<Movie>,
}

impl MovieAssignMovieSetTask {
    pub fn new(movies: Vec<Movie>) -> Self {
        Self { movies_to_scrape: movies }
    }

    /// Execute the task and assign movies to movie sets
    pub async fn execute(&self) -> Result<Vec<Movie>> {
        let mut movies = Vec::new();

        for movie in &self.movies_to_scrape {
            let assigned_movie = self.assign_movie_to_set(movie).await?;
            movies.push(assigned_movie);
        }

        Ok(movies)
    }

    async fn assign_movie_to_set(&self, movie: &Movie) -> Result<Movie> {
        // Placeholder - would assign to movie set based on collection ID
        Ok(movie.clone())
    }
}
