//! TV show store module for TMM

use std::path::Path;
use tmm_core::tvshow::TvShow;
use crate::storage::StorageError;

pub type Result<T, E = StorageError> = std::result::Result<T, E>;

pub struct TvShowStore {
    data_dir: std::path::PathBuf,
}

impl TvShowStore {
    pub fn new(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
        })
    }

    pub fn save_tvshow(&self, tvshow: &TvShow) -> Result<()> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", tvshow.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(tvshow)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub fn load_tvshow(&self, id: &uuid::Uuid) -> Result<Option<TvShow>> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let tvshow: TvShow = serde_json::from_str(&json)?;
        Ok(Some(tvshow))
    }

    pub fn list_tvshows(&self) -> Result<Vec<TvShow>> {
        let tvshows_dir = self.data_dir.join("tvshows");
        if !tvshows_dir.exists() {
            return Ok(Vec::new());
        }

        let mut tvshows = Vec::new();
        for entry in std::fs::read_dir(tvshows_dir)? {
            let entry = entry?;
            let file_path = entry.path();
            if file_path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let json = std::fs::read_to_string(file_path)?;
            let tvshow: TvShow = serde_json::from_str(&json)?;
            tvshows.push(tvshow);
        }
        Ok(tvshows)
    }

    pub fn delete_tvshow(&self, id: &uuid::Uuid) -> Result<()> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }
}
