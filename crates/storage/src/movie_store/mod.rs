//! Movie store module for TMM

use std::path::Path;
use tmm_core::movie::Movie;
use crate::storage::StorageError;

pub type Result<T, E = StorageError> = std::result::Result<T, E>;

pub struct MovieStore {
    data_dir: std::path::PathBuf,
}

impl MovieStore {
    pub fn new(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
        })
    }

    pub fn save_movie(&self, movie: &Movie) -> Result<()> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", movie.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(movie)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub fn load_movie(&self, id: &uuid::Uuid) -> Result<Option<Movie>> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let movie: Movie = serde_json::from_str(&json)?;
        Ok(Some(movie))
    }

    pub fn list_movies(&self) -> Result<Vec<Movie>> {
        let movies_dir = self.data_dir.join("movies");
        if !movies_dir.exists() {
            return Ok(Vec::new());
        }

        let mut movies = Vec::new();
        for entry in std::fs::read_dir(movies_dir)? {
            let entry = entry?;
            let file_path = entry.path();
            if file_path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let json = std::fs::read_to_string(file_path)?;
            let movie: Movie = serde_json::from_str(&json)?;
            movies.push(movie);
        }
        Ok(movies)
    }

    pub fn delete_movie(&self, id: &uuid::Uuid) -> Result<()> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }
}
