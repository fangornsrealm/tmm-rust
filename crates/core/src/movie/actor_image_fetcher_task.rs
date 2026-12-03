//! Movie actor image fetcher task

use std::path::PathBuf;
use uuid::Uuid;
use std::collections::HashSet;

use anyhow::Result;
use crate::movie::{Movie, Person};

/// Task for fetching actor images for a movie
pub struct MovieActorImageFetcherTask {
    #[allow(dead_code)] // held for the (stub) implementation
    movie_id: Uuid,
    #[allow(dead_code)] // held for the (stub) implementation
    persons: HashSet<Person>,
    cleanup: bool,
}

impl MovieActorImageFetcherTask {
    pub fn new(movie: Movie) -> Self {
        let mut persons = HashSet::new();
        for person in movie.actors {
            persons.insert(person);
        }
        
        Self {
            movie_id: movie.id,
            persons,
            cleanup: true,
        }
    }

    /// Set whether to cleanup existing images
    pub fn set_cleanup(&mut self, cleanup: bool) {
        self.cleanup = cleanup;
    }

    /// Execute the task and return fetched actor image paths
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        // Placeholder - would fetch from TMDB/Fanart.tv
        Ok(Vec::new())
    }
}
