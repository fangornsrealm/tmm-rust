//! Helper for movie artwork management.

use std::path::PathBuf;

use anyhow::Result;

/// Shared network download used by the artwork / trailer / subtitle tasks.
///
/// This is the one place in `core` that touches the network. It is a thin
/// wrapper so every download task behaves identically: a bounded redirect
/// count, a browser-ish user agent, and the bytes written only after a full,
/// successful fetch (no half-written files on a mid-stream failure).
pub fn download_to(url: &str, dest: &std::path::Path) -> Result<()> {
    use std::io::Write;
    if url.is_empty() || !url.starts_with("http") {
        return Err(anyhow::anyhow!("not a download URL: {url:?}"));
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Download to a unique temp file in the same directory, then rename into
    // place, so a failed download never leaves a half-written file at `dest`.
    let tmp = dest.with_file_name(format!(
        "{}.tmm-dl-{}",
        dest.file_name().and_then(|f| f.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    let res = (|| -> Result<()> {
        let bytes = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 (tinyMediaManager)")
            .timeout(std::time::Duration::from_secs(60))
            .build()?
            .get(url)
            .send()?
            .error_for_status()?
            .bytes()?;
        std::fs::write(&tmp, bytes).map_err(|e| anyhow::anyhow!("write failed: {e}"))?;
        std::fs::rename(&tmp, dest).map_err(|e| anyhow::anyhow!("move into place failed: {e}"))
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Helper for movie artwork operations
pub struct MovieArtworkHelper;

impl MovieArtworkHelper {
    /// Get the expected poster path for a movie
    pub fn get_poster_path(movie_path: &PathBuf) -> PathBuf {
        let mut path = movie_path.clone();
        path.push("poster.jpg");
        path
    }

    /// Get the expected fanart path for a movie
    pub fn get_fanart_path(movie_path: &PathBuf) -> PathBuf {
        let mut path = movie_path.clone();
        path.push("fanart.jpg");
        path
    }

    /// Get the expected clearlogo path for a movie
    pub fn get_clearlogo_path(movie_path: &PathBuf) -> PathBuf {
        let mut path = movie_path.clone();
        path.push("logo.png");
        path
    }
}

/// Helper for movie set artwork operations
pub struct MovieSetArtworkHelper;

impl MovieSetArtworkHelper {
    /// Get the expected poster path for a movie set
    pub fn get_poster_path(movie_set_path: &PathBuf) -> PathBuf {
        let mut path = movie_set_path.clone();
        path.push("poster.jpg");
        path
    }

    /// Get the expected fanart path for a movie set
    pub fn get_fanart_path(movie_set_path: &PathBuf) -> PathBuf {
        let mut path = movie_set_path.clone();
        path.push("fanart.jpg");
        path
    }

    /// Get the expected clearlogo path for a movie set
    pub fn get_clearlogo_path(movie_set_path: &PathBuf) -> PathBuf {
        let mut path = movie_set_path.clone();
        path.push("logo.png");
        path
    }
}
