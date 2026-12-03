//! Movie set remove dummy movies task.
//!
//! In the Java original a *dummy* movie is a set member that was added
//! when the collection was scraped from TMDB but is not actually present
//! in the local library (no folder / no video file). `MovieSet.removeAllDummyMovies()`
//! removes those. This is the pure half: given the set and the set of
//! movie ids that *do* exist locally, drop every member id that does not.

use anyhow::Result;
use std::collections::HashSet;
use uuid::Uuid;

use crate::movie_set::MovieSet;

/// Task to remove dummy movies from movie sets.
pub struct MovieSetRemoveDummyMoviesTask {
    movie_sets: Vec<MovieSet>,
    /// The movie ids that are actually present in the local library.
    local_movie_ids: HashSet<Uuid>,
}

impl MovieSetRemoveDummyMoviesTask {
    pub fn new(movie_sets: Vec<MovieSet>, local_movie_ids: HashSet<Uuid>) -> Self {
        Self { movie_sets, local_movie_ids }
    }

    /// Remove all dummy movies from each set and return the cleaned sets.
    pub fn execute(&self) -> Result<Vec<MovieSet>> {
        let mut result = Vec::new();
        for set in &self.movie_sets {
            let mut cleaned = set.clone();
            let removed: Vec<Uuid> = cleaned
                .movie_ids
                .iter()
                .filter(|id| !self.local_movie_ids.contains(id))
                .cloned()
                .collect();
            for id in &removed {
                cleaned.movie_ids.remove(id);
            }
            result.push(cleaned);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_dummy_movies() {
        let real = Uuid::new_v4();
        let dummy = Uuid::new_v4();
        let mut set = MovieSet::with_name("Franchise");
        set.add_movie(real);
        set.add_movie(dummy);

        let task = MovieSetRemoveDummyMoviesTask::new(
            vec![set],
            HashSet::from([real]),
        );
        let result = task.execute().unwrap();
        assert_eq!(result[0].movie_ids.len(), 1);
        assert!(result[0].movie_ids.contains(&real));
        assert!(!result[0].movie_ids.contains(&dummy));
    }

    #[test]
    fn empty_set_stays_empty() {
        let task = MovieSetRemoveDummyMoviesTask::new(
            vec![MovieSet::with_name("Empty")],
            HashSet::new(),
        );
        let result = task.execute().unwrap();
        assert!(result[0].is_empty());
    }

    #[test]
    fn all_local_movies_are_kept() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut set = MovieSet::with_name("All Real");
        set.add_movie(a);
        set.add_movie(b);

        let task = MovieSetRemoveDummyMoviesTask::new(
            vec![set],
            HashSet::from([a, b]),
        );
        let result = task.execute().unwrap();
        assert_eq!(result[0].movie_ids.len(), 2);
    }
}
