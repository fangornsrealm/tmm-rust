//! Movie update datasource task.
//!
//! The Java `MovieUpdateDatasourceTask` re-reads the *datasource* (NFO +
//! media files) of a set of movie folders and refreshes each movie entity
//! from what is actually on disk. This is the core, local (no-network) half
//! of that: for a list of paths, discover the video files, parse each
//! movie's NFO with the crate's own parser, and return the updated movies.
//! (Persisting to storage is the caller's job.)

use std::path::{Path, PathBuf};

use anyhow::Result;
use crate::movie::Movie;

/// Update mode for datasource updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    /// Update every field from the datasource.
    Complete,
    /// Re-discover the folders / media files.
    Folders,
    /// Re-parse the NFOs.
    Movies,
    /// Only refresh the file paths.
    Paths,
}

const VIDEO_EXTS: &[&str] =
    &["mkv", "mp4", "avi", "mov", "wmv", "flv", "m4v", "webm", "ts", "m2ts"];

/// Task to update movie datasource — scans folders and parses NFO files.
pub struct MovieUpdateDatasourceTask {
    data_sources: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    paths: Vec<PathBuf>,
    #[allow(dead_code)] // reported back to the caller for its own UX
    update_mode: UpdateMode,
}

impl MovieUpdateDatasourceTask {
    /// Create a task to update all data sources.
    pub fn for_all_data_sources() -> Self {
        Self { data_sources: Vec::new(), folders: Vec::new(), paths: Vec::new(), update_mode: UpdateMode::Complete }
    }

    /// Create a task to update specific data sources.
    pub fn for_data_sources(datasources: Vec<PathBuf>) -> Self {
        Self { data_sources: datasources, folders: Vec::new(), paths: Vec::new(), update_mode: UpdateMode::Complete }
    }

    /// Create a task to update specific folders.
    pub fn for_folders(folders: Vec<PathBuf>) -> Self {
        Self { data_sources: Vec::new(), folders, paths: Vec::new(), update_mode: UpdateMode::Folders }
    }

    /// Create a task to update specific paths (single video files or dirs).
    pub fn for_paths(paths: Vec<PathBuf>) -> Self {
        Self { data_sources: Vec::new(), folders: Vec::new(), paths, update_mode: UpdateMode::Paths }
    }

    /// Execute the task and return the movies as re-read from the datasource.
    ///
    /// Every input path is treated as either a video file or a directory to
    /// walk; each discovered video yields one `Movie`, whose fields come from
    /// its `<base>.nfo` when present, else from the folder/file name.
    pub async fn execute(&self) -> Result<Vec<Movie>> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        dirs.extend(self.data_sources.clone());
        dirs.extend(self.folders.clone());
        for p in &self.paths {
            if p.is_dir() {
                dirs.push(p.clone());
            } else {
                if let Some(parent) = p.parent() {
                    if !dirs.iter().any(|d| d == parent) {
                        dirs.push(parent.to_path_buf());
                    }
                }
            }
        }

        let mut movies: Vec<Movie> = Vec::new();
        let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        for dir in &dirs {
            if !dir.exists() {
                continue;
            }
            for video in Self::find_videos(dir)? {
                if !seen.insert(video.clone()) {
                    continue;
                }
                movies.push(Self::build_movie(&video));
            }
        }
        movies.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(movies)
    }

    /// Recursively find video files under `root` (skipping `.trash`).
    pub fn find_videos(root: &Path) -> Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if name != ".trash" && name != "trash" {
                        stack.push(p);
                    }
                } else if Self::is_video(&p) {
                    out.push(p);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// True if `p` is a video file by extension.
    pub fn is_video(p: &Path) -> bool {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| VIDEO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
    }

    /// Build a `Movie` for one video file, parsing its NFO when present and
    /// falling back to the folder/file stem for the title.
    pub fn build_movie(video: &Path) -> Movie {
        let nfo_path = video.with_extension("nfo");
        let mut movie = crate::nfo::movie::parse_nfo_file(&nfo_path).unwrap_or_else(|_| Movie::new());
        if movie.title.is_empty() {
            movie.title = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        if movie.title.is_empty() {
            if let Some(folder) = video.parent().and_then(|p| p.file_name()) {
                movie.title = folder.to_string_lossy().into_owned();
            }
        }
        if movie.sort_title.is_empty() {
            movie.sort_title = movie.title.clone();
        }
        movie.file_path = Some(video.to_path_buf());
        movie.nfo_path = nfo_path.exists().then(|| nfo_path);
        movie
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_video_detects_extensions() {
        assert!(MovieUpdateDatasourceTask::is_video(Path::new("a/b/m.mkv")));
        assert!(MovieUpdateDatasourceTask::is_video(Path::new("a/b/M.MP4")));
        assert!(!MovieUpdateDatasourceTask::is_video(Path::new("a/b/nfo")));
        assert!(!MovieUpdateDatasourceTask::is_video(Path::new("a/b/poster.jpg")));
    }

    #[test]
    fn build_movie_uses_nfo_then_falls_back_to_stem() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("The Movie (2020).mkv");
        std::fs::write(&video, b"xx").unwrap();

        // No NFO -> title from the file stem.
        let m = MovieUpdateDatasourceTask::build_movie(&video);
        assert_eq!(m.title, "The Movie (2020)");
        assert_eq!(m.file_path.as_deref(), Some(video.as_path()));
        assert!(m.nfo_path.is_none());

        // With an NFO -> parsed title wins.
        let nfo = dir.path().join("The Movie (2020).nfo");
        std::fs::write(&nfo, "<movie><title>From NFO</title><year>2020</year></movie>").unwrap();
        let m = MovieUpdateDatasourceTask::build_movie(&video);
        assert_eq!(m.title, "From NFO");
        assert!(m.nfo_path.is_some());
    }

    #[test]
    fn find_videos_recurses_and_skips_trash() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("Show");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("ep.mkv"), b"x").unwrap();
        let trash = dir.path().join("trash");
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::write(trash.join("old.mkv"), b"x").unwrap();

        let vids = MovieUpdateDatasourceTask::find_videos(dir.path()).unwrap();
        assert_eq!(vids, vec![keep.join("ep.mkv")]);
    }

    #[tokio::test]
    async fn execute_returns_movies_for_a_dir() {
        let dir = tempfile::tempdir().unwrap();
        let movie_dir = dir.path().join("My Movie");
        std::fs::create_dir_all(&movie_dir).unwrap();
        std::fs::write(movie_dir.join("movie.mkv"), b"x").unwrap();
        std::fs::write(movie_dir.join("movie.nfo"), "<movie><title>My Movie</title></movie>").unwrap();

        let task = MovieUpdateDatasourceTask::for_data_sources(vec![dir.path().to_path_buf()]);
        let movies = task.execute().await.unwrap();
        assert_eq!(movies.len(), 1);
        assert_eq!(movies[0].title, "My Movie");
    }
}
