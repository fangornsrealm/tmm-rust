//! Media file store module for TMM

use std::path::Path;
use tmm_core::media_file::MediaFile;
use crate::storage::StorageError;

pub type Result<T, E = StorageError> = std::result::Result<T, E>;

pub struct MediaFileStore {
    data_dir: std::path::PathBuf,
}

impl MediaFileStore {
    pub fn new(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
        })
    }

    pub fn save_media_file(&self, media_file: &MediaFile) -> Result<()> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", media_file.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(media_file)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub fn load_media_file(&self, id: &uuid::Uuid) -> Result<Option<MediaFile>> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let media_file: MediaFile = serde_json::from_str(&json)?;
        Ok(Some(media_file))
    }

    pub fn list_media_files(&self) -> Result<Vec<MediaFile>> {
        let media_files_dir = self.data_dir.join("media_files");
        if !media_files_dir.exists() {
            return Ok(Vec::new());
        }

        let mut media_files = Vec::new();
        for entry in std::fs::read_dir(media_files_dir)? {
            let entry = entry?;
            let file_path = entry.path();
            if file_path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let json = std::fs::read_to_string(file_path)?;
            let media_file: MediaFile = serde_json::from_str(&json)?;
            media_files.push(media_file);
        }
        Ok(media_files)
    }

    pub fn delete_media_file(&self, id: &uuid::Uuid) -> Result<()> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }
}
