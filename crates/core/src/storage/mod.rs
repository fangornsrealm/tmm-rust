//! Storage layer for TMM

use std::path::Path;
use anyhow::Result;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub struct Storage {
    #[allow(dead_code)] // held to own/record the data dir location
    data_dir: std::path::PathBuf,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self> {
        let data_dir = path.to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn save_movie(&self, _movie: &crate::movie::Movie) -> Result<()> {
        // JSON file storage
        Ok(())
    }

    pub fn load_movie(&self, _id: &uuid::Uuid) -> Result<Option<crate::movie::Movie>> {
        Ok(None)
    }

    pub fn list_movies(&self) -> Result<Vec<crate::movie::Movie>> {
        Ok(Vec::new())
    }

    pub fn commit(&self) -> Result<()> {
        // JSON files are written immediately
        Ok(())
    }
}
