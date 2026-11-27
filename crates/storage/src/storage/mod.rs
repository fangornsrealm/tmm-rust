//! Storage module for TMM:

use std::path::Path;
use anyhow::Result;
use tmm_core::movie::Movie;
use tmm_core::tvshow::TvShow;
use tmm_core::media_file::MediaFile;
use uuid::Uuid;
use std::fs;
use serde_json;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub struct Storage {
    data_dir: std::path::PathBuf,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self> {
        std::fs::create_dir_all(path)?;
        Ok(Self {
            data_dir: path.to_path_buf(),
        })
    }

    pub async fn save_movie(&self, movie: &Movie) -> Result<()> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", movie.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(movie)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub async fn load_movie(&self, id: &Uuid) -> Result<Option<Movie>> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let movie: Movie = serde_json::from_str(&json)?;
        Ok(Some(movie))
    }

    pub async fn list_movies(&self) -> Result<Vec<Movie>> {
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

    pub async fn delete_movie(&self, id: &Uuid) -> Result<()> {
        let file_path = self.data_dir.join("movies").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }

    pub async fn save_tvshow(&self, tvshow: &TvShow) -> Result<()> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", tvshow.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(tvshow)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub async fn load_tvshow(&self, id: &Uuid) -> Result<Option<TvShow>> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let tvshow: TvShow = serde_json::from_str(&json)?;
        Ok(Some(tvshow))
    }

    pub async fn list_tvshows(&self) -> Result<Vec<TvShow>> {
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

    pub async fn delete_tvshow(&self, id: &Uuid) -> Result<()> {
        let file_path = self.data_dir.join("tvshows").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }

    pub async fn save_media_file(&self, media_file: &MediaFile) -> Result<()> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", media_file.id));
        std::fs::create_dir_all(file_path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(media_file)?;
        std::fs::write(file_path, json)?;
        Ok(())
    }

    pub async fn load_media_file(&self, id: &Uuid) -> Result<Option<MediaFile>> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", id));
        if !file_path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(file_path)?;
        let media_file: MediaFile = serde_json::from_str(&json)?;
        Ok(Some(media_file))
    }

    pub async fn list_media_files(&self) -> Result<Vec<MediaFile>> {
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

    pub async fn delete_media_file(&self, id: &Uuid) -> Result<()> {
        let file_path = self.data_dir.join("media_files").join(format!("{}.json", id));
        if file_path.exists() {
            std::fs::remove_file(file_path)?;
        }
        Ok(())
    }

    pub async fn commit(&self) -> Result<()> {
        Ok(())
    }
}
