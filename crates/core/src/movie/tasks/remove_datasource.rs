//! Movie remove datasource task.
//!
//! The Java `MovieRemoveDatasourceTask` removes a data source (a library
//! folder) — the movies that live under it are detached from that source.
//! This is the pure half: given a set of movies and the folder being
//! removed, return which movies are *left* (i.e. not rooted under the
//! removed folder) versus which are *orphaned* by the removal.

use std::path::{Path, PathBuf};

use anyhow::Result;
use crate::movie::Movie;

/// Task to remove a data source and identify the movies it owns.
pub struct MovieRemoveDatasourceTask {
    datasource: PathBuf,
    movies: Vec<Movie>,
}

impl MovieRemoveDatasourceTask {
    pub fn new(datasource: &str, movies: Vec<Movie>) -> Self {
        Self { datasource: PathBuf::from(datasource), movies }
    }

    pub fn with_path(datasource: PathBuf, movies: Vec<Movie>) -> Self {
        Self { datasource, movies }
    }

    /// True if `movie`'s video file lives at or under `datasource`.
    pub fn owns(&self, movie: &Movie) -> bool {
        movie.file_path.as_deref().map(|p| self.contains(p)).unwrap_or(false)
    }

    fn contains(&self, p: &Path) -> bool {
        let ds = self.datasource.as_path();
        p == ds || p.starts_with(ds)
    }

    /// Split the movies into (kept, orphaned) relative to the removed source.
    pub fn execute(&self) -> Result<(Vec<Movie>, Vec<Movie>)> {
        let mut kept = Vec::new();
        let mut orphaned = Vec::new();
        for m in &self.movies {
            if self.owns(m) {
                orphaned.push(m.clone());
            } else {
                kept.push(m.clone());
            }
        }
        Ok((kept, orphaned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie_with_path(p: &str) -> Movie {
        let mut m = Movie::new();
        m.file_path = Some(PathBuf::from(p));
        m
    }

    #[test]
    fn splits_movies_by_datasource() {
        let task = MovieRemoveDatasourceTask::new("/data/movies", vec![
            movie_with_path("/data/movies/a.mkv"),
            movie_with_path("/data/other/b.mkv"),
        ]);
        let (kept, orphaned) = task.execute().unwrap();
        assert_eq!(orphaned.len(), 1);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].file_path.as_deref().unwrap(), Path::new("/data/other/b.mkv"));
    }

    #[test]
    fn owns_is_path_scoped_not_prefix_string() {
        let task = MovieRemoveDatasourceTask::new("/data/movies", Vec::new());
        assert!(task.owns(&movie_with_path("/data/movies/x.mkv")));
        // "/data/movies2" must NOT be treated as under "/data/movies".
        assert!(!task.owns(&movie_with_path("/data/movies2/x.mkv")));
    }

    #[test]
    fn movie_without_path_is_kept() {
        let task = MovieRemoveDatasourceTask::new("/data/movies", vec![Movie::new()]);
        let (kept, orphaned) = task.execute().unwrap();
        assert_eq!(kept.len(), 1);
        assert!(orphaned.is_empty());
    }
}
