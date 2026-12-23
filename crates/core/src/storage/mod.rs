//! Storage layer for TMM.
//!
//! Job 18/27: this used to be a set of methods whose bodies were comments
//! (`save_movie` → `Ok(())`, `load_movie` → `Ok(None)`, `list_movies` →
//! `Ok(vec![])`). Every caller therefore "succeeded" while nothing was
//! written, which is worse than not having the API at all.
//!
//! The JSON-file implementation lives here (in `tmm-core`) rather than in
//! `tmm-storage`, because `tmm-storage` depends on `tmm-core` — depending
//! the other way would be a cycle. The on-disk layout is identical to
//! `tmm_storage::movie_store::MovieStore`, so the two can read each other's
//! data.
//!
//! Note `tmm-storage` remains the richer store: it adds the SQLite database
//! and the TV-show / movie-set / media-file collections. This type is the
//! core-level movie store used by the task pipeline.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::movie::Movie;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Directory-per-entity-kind JSON store rooted at a data directory.
#[derive(Debug, Clone)]
pub struct Storage {
    data_dir: PathBuf,
}

impl Storage {
    /// Open (creating if needed) the store rooted at `data_dir`.
    pub fn open(path: &Path) -> Result<Self> {
        std::fs::create_dir_all(path)?;
        Ok(Self {
            data_dir: path.to_path_buf(),
        })
    }

    /// The directory this store was opened with.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn movie_path(&self, id: &uuid::Uuid) -> PathBuf {
        self.data_dir.join("movies").join(format!("{id}.json"))
    }

    /// Persist one movie. The parent directory is created on demand.
    pub fn save_movie(&self, movie: &Movie) -> Result<()> {
        let path = self.movie_path(&movie.id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(movie)
            .map_err(|e| StorageError::Serialization(e.to_string()))?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// Load one movie by id, or `Ok(None)` when it is not stored.
    pub fn load_movie(&self, id: &uuid::Uuid) -> Result<Option<Movie>> {
        let path = self.movie_path(id);
        if !path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(&path)?;
        let movie: Movie = serde_json::from_str(&json)
            .map_err(|e| StorageError::Serialization(e.to_string()))?;
        Ok(Some(movie))
    }

    /// All stored movies, sorted by title.
    ///
    /// A single unreadable file is skipped rather than failing the whole
    /// listing — one corrupt record must not hide the rest of the library.
    pub fn list_movies(&self) -> Result<Vec<Movie>> {
        let dir = self.data_dir.join("movies");
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut movies = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            match std::fs::read_to_string(&path)
                .ok()
                .and_then(|j| serde_json::from_str::<Movie>(&j).ok())
            {
                Some(m) => movies.push(m),
                None => tracing::warn!("storage: skipping unreadable movie {}", path.display()),
            }
        }
        movies.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(movies)
    }

    /// Remove one movie from the store. Deleting something that is not
    /// there is not an error (the operation is idempotent).
    pub fn delete_movie(&self, id: &uuid::Uuid) -> Result<()> {
        let path = self.movie_path(id);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Nothing is buffered, so this is a no-op kept for API compatibility.
    pub fn commit(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tmm-core-storage-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sample(title: &str) -> Movie {
        let mut m = Movie::new();
        m.title = title.to_string();
        m.year = Some(2010);
        m
    }

    #[test]
    fn save_then_load_returns_the_movie() {
        let d = tmp("roundtrip");
        let s = Storage::open(&d).unwrap();
        let m = sample("Inception");
        s.save_movie(&m).unwrap();
        let back = s.load_movie(&m.id).unwrap();
        assert_eq!(back.map(|m| m.title).as_deref(), Some("Inception"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn list_movies_returns_what_was_saved() {
        let d = tmp("list");
        let s = Storage::open(&d).unwrap();
        assert!(s.list_movies().unwrap().is_empty(), "a fresh store is empty");
        for t in ["Heat", "Alien", "Blade Runner"] {
            s.save_movie(&sample(t)).unwrap();
        }
        let all = s.list_movies().unwrap();
        assert_eq!(all.len(), 3);
        let titles: Vec<&str> = all.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles, vec!["Alien", "Blade Runner", "Heat"], "sorted by title");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn delete_removes_and_is_idempotent() {
        let d = tmp("delete");
        let s = Storage::open(&d).unwrap();
        let m = sample("Gone");
        s.save_movie(&m).unwrap();
        assert_eq!(s.list_movies().unwrap().len(), 1);
        s.delete_movie(&m.id).unwrap();
        assert!(s.load_movie(&m.id).unwrap().is_none());
        s.delete_movie(&m.id).unwrap(); // must not fail
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn load_missing_id_is_none_not_an_error() {
        let d = tmp("missing");
        let s = Storage::open(&d).unwrap();
        assert!(s.load_movie(&uuid::Uuid::new_v4()).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_corrupt_file_does_not_hide_the_rest() {
        let d = tmp("corrupt");
        let s = Storage::open(&d).unwrap();
        s.save_movie(&sample("Good")).unwrap();
        std::fs::write(d.join("movies").join("broken.json"), "{ not json").unwrap();
        let all = s.list_movies().unwrap();
        assert_eq!(all.len(), 1, "the readable record must survive");
        let _ = std::fs::remove_dir_all(&d);
    }
}