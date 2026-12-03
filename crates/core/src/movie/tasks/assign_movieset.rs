//! Movie assign movie set task.
//!
//! The Java `MovieAssignMovieSetTask` takes a movie that carries a TMDB
//! `collectionId`, finds-or-creates the matching `MovieSet`, and links the
//! movie to it. The network half (fetching the collection name) is the
//! scraper's job; this task owns the pure linking + find-or-create logic.

use anyhow::Result;
use crate::movie::Movie;
use crate::movie_set::MovieSet;

/// A resolved TMDB collection (as returned by the scraper's `get_collection`
/// or `TmdbMovieDetails.collection`).
#[derive(Debug, Clone)]
pub struct Collection {
    pub collection_id: i64,
    pub name: String,
}

/// Task to assign movies to movie sets based on their collection id.
pub struct MovieAssignMovieSetTask {
    movies_to_scrape: Vec<Movie>,
    /// For each movie (same order), the resolved collection, if any.
    collections: Vec<Option<Collection>>,
    /// Existing sets to find-or-create against.
    existing_sets: Vec<MovieSet>,
}

impl MovieAssignMovieSetTask {
    pub fn new(movies: Vec<Movie>, collections: Vec<Option<Collection>>, existing_sets: Vec<MovieSet>) -> Self {
        Self { movies_to_scrape: movies, collections, existing_sets }
    }

    /// Execute: link each movie to its collection's set (finding or creating
    /// it). Returns (movies, sets) — sets is the input list plus any newly
    /// created ones, each with its member list updated.
    pub fn execute(&self) -> Result<(Vec<Movie>, Vec<MovieSet>)> {
        let mut sets = self.existing_sets.clone();
        let mut movies = Vec::new();
        for (i, movie) in self.movies_to_scrape.iter().enumerate() {
            let mut m = movie.clone();
            if let Some(col) = self.collections.get(i).cloned().flatten() {
                let col_id = col.collection_id;
                let set_name = Self::link_to_set(&mut m, &mut sets, col);
                m.set = Some(set_name);
                m.set_tmdb_id = Some(col_id);
            }
            movies.push(m);
        }
        Ok((movies, sets))
    }

    /// Find-or-create the set for `col` and add `movie` to it. Returns the
    /// set's name and tmdb id (for stamping onto the movie).
    fn link_to_set(movie: &mut Movie, sets: &mut Vec<MovieSet>, col: Collection) -> String {
        let name = if col.name.trim().is_empty() {
            format!("Collection {}", col.collection_id)
        } else {
            col.name.trim().to_string()
        };
        let key = name.to_lowercase();
        let idx = sets
            .iter()
            .position(|s| s.name.to_lowercase() == key && (s.tmdb_id == Some(col.collection_id) || s.tmdb_id.is_none()))
            .or_else(|| sets.iter().position(|s| s.tmdb_id == Some(col.collection_id)));
        let idx = match idx {
            Some(i) => i,
            None => {
                let mut set = MovieSet::with_name(name.clone());
                set.tmdb_id = Some(col.collection_id);
                sets.push(set);
                sets.len() - 1
            }
        };
        sets[idx].add_movie(movie.id);
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(title: &str) -> Movie {
        let mut m = Movie::new();
        m.title = title.into();
        m
    }

    #[test]
    fn assigns_existing_set_and_creates_new_one() {
        let mut existing = MovieSet::with_name("Star Wars");
        existing.tmdb_id = Some(123);

        let task = MovieAssignMovieSetTask::new(
            vec![movie("A New Hope"), movie("Solo")],
            vec![Some(Collection { collection_id: 123, name: "Star Wars".into() }),
                 Some(Collection { collection_id: 456, name: "Guardians".into() })],
            vec![existing.clone()],
        );
        let (movies, sets) = task.execute().unwrap();
        // First movie reuses the existing "Star Wars" set.
        assert_eq!(movies[0].set.as_deref(), Some("Star Wars"));
        assert_eq!(movies[0].set_tmdb_id, Some(123));
        // Second movie created a new set.
        assert_eq!(movies[1].set.as_deref(), Some("Guardians"));
        // Two sets now (existing + new); Star Wars has its member.
        assert_eq!(sets.len(), 2);
        let sw = sets.iter().find(|s| s.name == "Star Wars").unwrap();
        assert!(sw.movie_ids.contains(&movies[0].id));
    }

    #[test]
    fn movie_without_collection_is_untouched() {
        let task = MovieAssignMovieSetTask::new(
            vec![movie("Indie")],
            vec![None],
            Vec::new(),
        );
        let (movies, sets) = task.execute().unwrap();
        assert!(movies[0].set.is_none());
        assert!(movies[0].set_tmdb_id.is_none());
        assert!(sets.is_empty());
    }

    #[test]
    fn same_collection_reuses_one_set() {
        let task = MovieAssignMovieSetTask::new(
            vec![movie("1"), movie("2")],
            vec![
                Some(Collection { collection_id: 9, name: "Franchise".into() }),
                Some(Collection { collection_id: 9, name: "Franchise".into() }),
            ],
            Vec::new(),
        );
        let (_movies, sets) = task.execute().unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].movie_ids.len(), 2);
    }
}
