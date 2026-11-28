//! Movie set store module for TMM

use std::path::Path;
use tmm_core::movie_set::MovieSet;
use crate::storage::StorageError;

pub type Result<T, E = StorageError> = std::result::Result<T, E>;

pub struct MovieSetStore {
    data_dir: std::path::PathBuf,
}

impl MovieSetStore {
    pub fn new(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
        })
    }

    pub fn save_movie_set(&self, set: &MovieSet) -> Result<()> {
        let file_path = self.data_dir.join("movie_sets").join(format!("{}.json", set.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(set)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub fn load_movie_set(&self, id: &uuid::Uuid) -> Result<Option<MovieSet>> {
        let file_path = self.data_dir.join("movie_sets").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let set: MovieSet = serde_json::from_str(&json)?;
        Ok(Some(set))
    }

    pub fn list_movie_sets(&self) -> Result<Vec<MovieSet>> {
        let sets_dir = self.data_dir.join("movie_sets");
        if !sets_dir.exists() {
            return Ok(Vec::new());
        }

        let mut sets = Vec::new();
        for entry in std::fs::read_dir(sets_dir)? {
            let entry = entry?;
            let file_path = entry.path();
            if file_path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let json = std::fs::read_to_string(file_path)?;
            let set: MovieSet = serde_json::from_str(&json)?;
            sets.push(set);
        }
        Ok(sets)
    }

    pub fn delete_movie_set(&self, id: &uuid::Uuid) -> Result<()> {
        let file_path = self.data_dir.join("movie_sets").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }
}
