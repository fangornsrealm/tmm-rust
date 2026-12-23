//! TV show theme download task (Java `TvShowThemeDownloadTask`).
//!
//! The Java task fetches `http://tvthemes.plexapp.com/<tvdbId>.mp3` for each
//! show that has a TVDB id and stores it as `theme.mp3` in the show folder.
//! This mirrors that: `theme_url` builds the URL, `download_theme` fetches
//! and writes the file, `theme_file_exists` implements the skip-if-present
//! (overwrite flag) rule. The network seam is injectable for tests.

use std::path::{Path, PathBuf};

/// Base URL of the Plex theme service (Java hard-codes the same host).
pub const THEME_BASE_URL: &str = "http://tvthemes.plexapp.com";

/// The theme URL for a TVDB id, or `None` when there is no id.
pub fn theme_url(tvdb_id: Option<i64>) -> Option<String> {
    tvdb_id.filter(|id| *id > 0).map(|id| format!("{THEME_BASE_URL}/{id}.mp3"))
}

/// Where the theme file lives: `<show folder>/theme.mp3` (Java names it
/// unconditionally `theme.mp3`).
pub fn theme_path(show_folder: &Path) -> PathBuf {
    show_folder.join("theme.mp3")
}

/// True when a theme already exists and should be kept (the Java task skips
/// shows that already have a THEME media file unless overwrite is set).
pub fn theme_file_exists(show_folder: &Path) -> bool {
    theme_path(show_folder).is_file()
}

/// Fetch the show's theme and write `<show folder>/theme.mp3`.
///
/// `fetch` is the network seam: it receives the theme URL and returns the raw
/// bytes (or an error). Returns the path written on success.
///
/// Errors: no TVDB id, no show folder, or the fetch/write failed. When
/// `overwrite` is false and a theme file already exists, `Ok(None)` is
/// returned without touching the network.
pub fn download_theme(
    tvdb_id: Option<i64>,
    show_folder: Option<&Path>,
    overwrite: bool,
    fetch: impl Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Option<PathBuf>, String> {
    let Some(url) = theme_url(tvdb_id) else {
        return Err("show has no TVDB id — cannot resolve a theme URL".into());
    };
    let Some(folder) = show_folder else {
        return Err("show has no folder — cannot place theme.mp3".into());
    };
    if !overwrite && theme_file_exists(folder) {
        return Ok(None);
    }
    let bytes = fetch(&url)?;
    if bytes.is_empty() {
        return Err(format!("empty theme download from {url}"));
    }
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("create {}: {e}", folder.display()))?;
    let target = theme_path(folder);
    std::fs::write(&target, &bytes)
        .map_err(|e| format!("write {}: {e}", target.display()))?;
    Ok(Some(target))
}

/// Run the download against the real network (blocking).
pub fn download_theme_live(
    tvdb_id: Option<i64>,
    show_folder: Option<&Path>,
    overwrite: bool,
) -> Result<Option<PathBuf>, String> {
    download_theme(tvdb_id, show_folder, overwrite, |url| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("tinyMediaManager-Rust (theme download)")
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(url)
            .send()
            .map_err(|e| format!("GET {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GET {url}: HTTP {}", resp.status()));
        }
        resp.bytes()
            .map(|b| b.to_vec())
            .map_err(|e| format!("read {url}: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_url_needs_a_positive_tvdb_id() {
        assert_eq!(
            theme_url(Some(12345)).as_deref(),
            Some("http://tvthemes.plexapp.com/12345.mp3")
        );
        assert!(theme_url(None).is_none());
        assert!(theme_url(Some(0)).is_none());
        assert!(theme_url(Some(-1)).is_none());
    }

    #[test]
    fn writes_theme_into_the_show_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Breaking Bad");
        let written = download_theme(Some(81189), Some(&folder), false, |_url| {
            Ok(b"mp3-bytes".to_vec())
        })
        .unwrap()
        .expect("written");
        assert_eq!(written, folder.join("theme.mp3"));
        assert_eq!(std::fs::read(&written).unwrap(), b"mp3-bytes");
    }

    #[test]
    fn skips_existing_theme_unless_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_path_buf();
        std::fs::write(folder.join("theme.mp3"), b"old").unwrap();
        let fetched = std::cell::RefCell::new(0);
        // No overwrite: untouched, no network call.
        let res = download_theme(Some(1), Some(&folder), false, |_url| {
            *fetched.borrow_mut() += 1;
            Ok(b"new".to_vec())
        })
        .unwrap();
        assert!(res.is_none());
        assert_eq!(*fetched.borrow(), 0);
        // Overwrite: refetched.
        let res = download_theme(Some(1), Some(&folder), true, |_url| {
            *fetched.borrow_mut() += 1;
            Ok(b"new".to_vec())
        })
        .unwrap()
        .expect("written");
        assert_eq!(*fetched.borrow(), 1);
        assert_eq!(std::fs::read(res).unwrap(), b"new");
    }

    #[test]
    fn missing_id_or_folder_is_an_error() {
        assert!(download_theme(None, Some(Path::new("/x")), false, |_| Ok(Vec::new())).is_err());
        assert!(download_theme(Some(1), None, false, |_| Ok(Vec::new())).is_err());
    }

    #[test]
    fn empty_download_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let res = download_theme(Some(1), Some(dir.path()), false, |_| Ok(Vec::new()));
        assert!(res.is_err());
    }
}