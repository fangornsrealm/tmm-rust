//! Movie fetch ratings task

use anyhow::Result;
use crate::movie::{Movie, Rating};

/// Task to fetch ratings for movies from rating providers
pub struct MovieFetchRatingsTask {
    movies: Vec<Movie>,
    #[allow(dead_code)] // held for the (stub) implementation
    sources: Vec<String>,
}

impl MovieFetchRatingsTask {
    pub fn new(movies: Vec<Movie>, sources: Vec<String>) -> Self {
        Self { movies, sources }
    }

    /// Execute the task and fetch ratings for all movies
    pub async fn execute(&self) -> Result<Vec<Movie>> {
        let mut movies_with_ratings = Vec::new();

        for movie in &self.movies {
            // Get ratings from providers
            let ratings = self.fetch_ratings_from_providers(movie).await?;
            
            // Update movie with ratings
            let mut updated_movie = movie.clone();
            if !ratings.is_empty() {
                updated_movie.ratings.push(ratings[0].clone());
            }
            
            movies_with_ratings.push(updated_movie);
        }

        Ok(movies_with_ratings)
    }

    async fn fetch_ratings_from_providers(&self, _movie: &Movie) -> Result<Vec<Rating>> {
        // Placeholder - would fetch from TMDB, IMDb, etc.
        Ok(Vec::new())
    }
}
