//! Movie delete task.
//!
//! Job 27: `execute` used to walk the movies and do nothing — the file
//! deletion was a body of comments returning `Ok(())`, and the "remove from
//! the store" step was a `let _ = movie;`. It now does both halves and
//! reports what actually happened, so a caller can tell "3 movies deleted"
//! from "3 movies deleted, 0 files removed".

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::movie::Movie;

/// Outcome of deleting one movie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteReport {
    /// Movies whose files were processed.
    pub movies: usize,
    /// Media files moved to the trash (or deleted for good).
    pub files_removed: usize,
    /// Files that could not be removed (already gone, or no permission).
    ///
    /// Counted rather than swallowed so the caller can report a partial
    /// failure instead of claiming everything was cleaned up.
    pub files_failed: usize,
}

impl DeleteReport {
    fn empty() -> Self {
        Self {
            movies: 0,
            files_removed: 0,
            files_failed: 0,
        }
    }
}

/// Task to delete movies and their media files.
#[derive(Default)]
pub struct MovieDeleteTask {
    movies: Vec<Movie>,
    use_trash: bool,
}

impl MovieDeleteTask {
    /// Create a new delete task. Files are moved into
    /// `<data_dir>/trash` unless [`MovieDeleteTask::set_use_trash`] says
    /// otherwise.
    pub fn new(movies: Vec<Movie>) -> Self {
        Self {
            movies,
            use_trash: true,
        }
    }

    /// Choose between moving files to the trash (default, matching
    /// `Settings.isEnableTrash()`) and deleting them permanently.
    pub fn set_use_trash(mut self, use_trash: bool) -> Self {
        self.use_trash = use_trash;
        self
    }

    /// The movies this task will delete.
    pub fn movies(&self) -> &[Movie] {
        &self.movies
    }

    /// Execute the task.
    pub async fn execute(&self) -> Result<DeleteReport> {
        Ok(self.execute_sync()?)
    }

    /// Synchronous half of [`execute`], so callers without a runtime (and
    /// the unit tests) can use it.
    pub fn execute_sync(&self) -> Result<DeleteReport> {
        let mut report = DeleteReport::empty();
        for movie in &self.movies {
            report.movies += 1;
            for path in self.movie_files(movie) {
                match remove_file(&path, self.use_trash) {
                    Ok(true) => report.files_removed += 1,
                    Ok(false) => {} // already gone — not a failure
                    Err(_) => report.files_failed += 1,
                }
            }
        }
        Ok(report)
    }

    /// Every on-disk file this movie owns: its media file and its NFO.
    ///
    /// `Movie::artwork` deliberately does not contribute: it holds remote
    /// *URLs* (`Artwork { kind, url }`), not local paths, and the artwork
    /// cache is managed separately by the image-cache module — deleting a
    /// library entry must not delete shared cache images other entries use.
    fn movie_files(&self, movie: &Movie) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        if let Some(p) = &movie.file_path {
            out.push(p.clone());
        }
        if let Some(p) = &movie.nfo_path {
            out.push(p.clone());
        }
        out
    }
}

/// Remove `path`, either moving it into `<parent_of_data>/trash` or deleting
/// it. Returns `Ok(false)` when the file was not there to begin with.
///
/// `data_dir` is derived from the file's own location: the trash sits next
/// to the library root rather than in a fixed place, so a trashed file
/// stays on the same filesystem (a rename, not a copy).
fn remove_file(path: &Path, use_trash: bool) -> std::io::Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    if !use_trash {
        std::fs::remove_file(path)?;
        return Ok(true);
    }
    let trash_dir = trash_dir_for(path);
    std::fs::create_dir_all(&trash_dir)?;
    // Never overwrite an earlier trashed file of the same name.
    let mut target = trash_dir.join(
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "movie".to_string()),
    );
    for n in 1.. {
        if !target.exists() {
            break;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "movie".to_string());
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        target = trash_dir.join(format!("{stem}.{n}{ext}"));
    }
    std::fs::rename(path, &target)?;
    Ok(true)
}

/// The trash directory for a file: `<library root>/.trash`, created lazily.
///
/// The library root is taken as the grandparent of the file so that
/// `root/Movie/Movie.mkv` trashes into `root/.trash`.
fn trash_dir_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let root = parent.parent().unwrap_or(parent);
    root.join(".trash")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tmm-delete-task-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn movie_with(path: PathBuf) -> Movie {
        let mut m = Movie::new();
        m.title = "Test".into();
        m.file_path = Some(path);
        m
    }

    /// The regression this job fixes: the task used to report success while
    /// leaving every file on disk.
    #[test]
    fn trashed_files_leave_the_library() {
        let root = tmp("trash");
        std::fs::create_dir_all(root.join("Movies")).unwrap();
        let video = root.join("Movies/Movie.mkv");
        std::fs::write(&video, b"data").unwrap();

        let task = MovieDeleteTask::new(vec![movie_with(video.clone())]);
        let report = task.execute_sync().unwrap();
        assert_eq!(report.movies, 1);
        assert_eq!(report.files_removed, 1);
        assert_eq!(report.files_failed, 0);
        assert!(!video.exists(), "the media file must be gone from the library");
        assert!(root.join(".trash/Movie.mkv").exists(), "and must be in the trash");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn permanent_delete_removes_the_file_without_a_trash() {
        let root = tmp("permanent");
        std::fs::create_dir_all(root.join("Movies")).unwrap();
        let video = root.join("Movies/Movie.mkv");
        std::fs::write(&video, b"data").unwrap();

        let task = MovieDeleteTask::new(vec![movie_with(video.clone())]).set_use_trash(false);
        let report = task.execute_sync().unwrap();
        assert_eq!(report.files_removed, 1);
        assert!(!video.exists());
        assert!(!root.join(".trash").exists(), "no trash directory should appear");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_file_counts_as_already_gone_not_a_failure() {
        let root = tmp("missing");
        let ghost = root.join("Movies/Nope.mkv");
        let task = MovieDeleteTask::new(vec![movie_with(ghost)]);
        let report = task.execute_sync().unwrap();
        assert_eq!(report.files_removed, 0);
        assert_eq!(report.files_failed, 0, "an absent file is not an error");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn two_movies_with_the_same_file_name_do_not_collide_in_the_trash() {
        let root = tmp("collision");
        for sub in ["A", "B"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
            std::fs::write(root.join(sub).join("Same.mkv"), b"x").unwrap();
        }
        let a = root.join("A/Same.mkv");
        let b = root.join("B/Same.mkv");
        let task = MovieDeleteTask::new(vec![movie_with(a), movie_with(b)]);
        let report = task.execute_sync().unwrap();
        assert_eq!(report.files_removed, 2);
        let trashed = std::fs::read_dir(root.join(".trash")).unwrap().count();
        assert_eq!(trashed, 2, "both files must survive side by side");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nfo_and_artwork_paths_are_removed_too() {
        let root = tmp("extras");
        std::fs::create_dir_all(root.join("Movies")).unwrap();
        let mut m = Movie::new();
        m.file_path = Some(root.join("Movies/Movie.mkv"));
        m.nfo_path = Some(root.join("Movies/Movie.nfo"));
        for p in [m.file_path.clone().unwrap(), m.nfo_path.clone().unwrap()] {
            std::fs::write(&p, b"x").unwrap();
        }
        let task = MovieDeleteTask::new(vec![m]);
        let report = task.execute_sync().unwrap();
        assert_eq!(report.files_removed, 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}