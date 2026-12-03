//! Movie update datasource task

use std::path::PathBuf;
use anyhow::Result;
use crate::movie::Movie;

/// Update mode for datasource updates
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    Complete,
    Folders,
    Movies,
    Paths,
}

/// Task to update movie datasource - scans folders and parses NFO files
pub struct MovieUpdateDatasourceTask {
    #[allow(dead_code)] // held for the (stub) implementation
    data_sources: Vec<PathBuf>,
    #[allow(dead_code)] // held for the (stub) implementation
    folders: Vec<PathBuf>,
    paths: Vec<PathBuf>,
    #[allow(dead_code)] // held for the (stub) implementation
    update_mode: UpdateMode,
}

impl MovieUpdateDatasourceTask {
    /// Create a task to update all data sources
    pub fn for_all_data_sources() -> Self {
        Self {
            data_sources: Vec::new(),
            folders: Vec::new(),
            paths: Vec::new(),
            update_mode: UpdateMode::Complete,
        }
    }

    /// Create a task to update specific data sources
    pub fn for_data_sources(datasources: Vec<PathBuf>) -> Self {
        Self {
            data_sources: datasources,
            folders: Vec::new(),
            paths: Vec::new(),
            update_mode: UpdateMode::Complete,
        }
    }

    /// Create a task to update specific folders
    pub fn for_folders(folders: Vec<PathBuf>) -> Self {
        Self {
            data_sources: Vec::new(),
            folders,
            paths: Vec::new(),
            update_mode: UpdateMode::Folders,
        }
    }

    /// Create a task to update specific paths
    pub fn for_paths(paths: Vec<PathBuf>) -> Self {
        Self {
            data_sources: Vec::new(),
            folders: Vec::new(),
            paths,
            update_mode: UpdateMode::Paths,
        }
    }

    /// Execute the task and update the datasource
    pub async fn execute(&self) -> Result<Vec<Movie>> {
        let mut movies = Vec::new();

        // Scan all paths for movie folders
        for path in &self.paths {
            if path.exists() {
                let folder_movies = self.scan_folder(path).await?;
                movies.extend(folder_movies);
            }
        }

        // Parse NFO files for each movie
        for movie in &mut movies {
            let nfo_path = self.find_nfo_for_movie(movie).await?;
            if let Some(nfo) = nfo_path {
                // Parse NFO and update movie
                let _nfo_data = self.parse_nfo(&nfo).await?;
                // Apply NFO data to movie
            }
        }

        Ok(movies)
    }

    async fn scan_folder(&self, folder: &PathBuf) -> Result<Vec<Movie>> {
        let mut movies = Vec::new();

        if folder.is_dir() {
            for entry in std::fs::read_dir(folder)? {
                let entry = entry?;
                let path = entry.path();

                if path.is_dir() {
                    // Check if this is a movie folder
                    let folder_movies = self.scan_movie_folder(&path).await?;
                    movies.extend(folder_movies);
                } else if path.is_file() {
                    // Process individual files
                    let _ = path;
                }
            }
        }

        Ok(movies)
    }

    async fn scan_movie_folder(&self, folder: &PathBuf) -> Result<Vec<Movie>> {
        let mut movies = Vec::new();

        // Check for common movie files
        let extensions = ["mkv", "mp4", "avi", "mov", "wmv", "flv", "m4v", "webm"];

        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if let Some(ext_str) = ext.to_str() {
                        if extensions.contains(&ext_str.to_lowercase().as_str()) {
                            let movie = Movie::from_folder(folder);
                            movies.push(movie);
                        }
                    }
                }
            }
        }

        Ok(movies)
    }

    async fn find_nfo_for_movie(&self, movie: &Movie) -> Result<Option<PathBuf>> {
        // Look for NFO file in the same directory as the movie's video file
        let Some(file_path) = &movie.file_path else {
            return Ok(None);
        };
        let folder = std::path::Path::new(file_path);
        let nfo_name = format!("{}.nfo", movie.title);

        let nfo_path = folder.join(&nfo_name);
        if nfo_path.exists() {
            return Ok(Some(nfo_path));
        }

        // Try alternate NFO names
        for alt_name in ["movie", "folder", "video"] {
            let alt_path = folder.join(format!("{}.nfo", alt_name));
            if alt_path.exists() {
                return Ok(Some(alt_path));
            }
        }

        Ok(None)
    }

    async fn parse_nfo(&self, _path: &PathBuf) -> Result<NfoData> {
        // Placeholder - would parse NFO file
        Ok(NfoData::default())
    }
}

/// NFO data extracted from parsing
#[derive(Debug, Clone, Default)]
pub struct NfoData {
    pub title: String,
    pub original_title: String,
    pub year: Option<i32>,
    pub plot: String,
    pub tagline: String,
    pub runtime: u32,
    pub genres: Vec<String>,
    pub actors: Vec<String>,
    pub directors: Vec<String>,
    pub studios: Vec<String>,
    pub ratings: Vec<Rating>,
    pub watched: bool,
    pub playcount: u32,
}

/// Rating entity
#[derive(Debug, Clone)]
pub struct Rating {
    pub source: String,
    pub value: f32,
    pub max_value: u32,
}

impl Rating {
    pub fn new(source: &str, value: f32, max_value: u32) -> Self {
        Self {
            source: source.to_string(),
            value,
            max_value,
        }
    }
}
