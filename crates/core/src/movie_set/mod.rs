//! Movie set module - groups of movies (e.g. franchises)

pub mod tasks;

use std::collections::BTreeSet;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// A movie set (collection) grouping related movies, e.g. a film series.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MovieSet {
    pub id: Uuid,
    pub name: String,
    /// Normalized name used for matching (lower case, no special chars)
    pub sort_name: String,
    pub tmdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    pub year: Option<i32>,
    pub plot: Option<String>,
    pub tagline: Option<String>,
    /// Poster artwork (0 = filename, 1 = folder, 2 = poster.jpg, 3 = poster.png, ...)
    pub poster_naming: i32,
    /// Fanart naming index
    pub fanart_naming: i32,
    /// Clearlogo naming index
    pub clearlogo_naming: i32,
    pub movie_ids: BTreeSet<Uuid>,
    pub watched: bool,
    pub date_added: DateTime<Utc>,
    pub last_modified: DateTime<Utc>,
}

impl Default for MovieSet {
    fn default() -> Self {
        Self::new()
    }
}

impl MovieSet {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            sort_name: String::new(),
            tmdb_id: None,
            imdb_id: None,
            year: None,
            plot: None,
            tagline: None,
            poster_naming: 1,
            fanart_naming: 1,
            clearlogo_naming: 1,
            movie_ids: BTreeSet::new(),
            watched: false,
            date_added: Utc::now(),
            last_modified: Utc::now(),
        }
    }

    /// Build a set from a name, filling the sort name.
    pub fn with_name(name: impl Into<String>) -> Self {
        let mut set = Self::new();
        set.name = name.into();
        set.sort_name = set.name.to_lowercase();
        set
    }

    /// Add a movie to this set.
    pub fn add_movie(&mut self, movie_id: Uuid) {
        self.movie_ids.insert(movie_id);
        self.last_modified = Utc::now();
    }

    /// Remove a movie from this set.
    pub fn remove_movie(&mut self, movie_id: &Uuid) {
        self.movie_ids.remove(movie_id);
        self.last_modified = Utc::now();
    }

    /// Number of movies in the set.
    pub fn movie_count(&self) -> usize {
        self.movie_ids.len()
    }

    /// True if the set contains no movies (a "dummy" set entry).
    pub fn is_empty(&self) -> bool {
        self.movie_ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_remove_movie() {
        let mut set = MovieSet::with_name("Star Wars");
        let id = Uuid::new_v4();
        set.add_movie(id);
        assert_eq!(set.movie_count(), 1);
        set.remove_movie(&id);
        assert!(set.is_empty());
    }
}
