//! Persistent user settings (Job 20 / Job 21).
//!
//! Everything the Options window edits used to live only in memory on the
//! `App` struct and was re-initialised to hard-coded defaults on every
//! start — so the Movies/TV folder fields always showed the placeholder
//! `D:\Movies\...` strings, and an API key the user typed (e.g. the OMDb
//! key) was gone after a restart.
//!
//! This module gives the Options window a real backing store: a single
//! JSON file (`settings.json`) in the same data directory as the SQLite
//! database. Every field of [`UserSettings`] is serde-derived, so adding a
//! new option only requires adding the field — it round-trips automatically
//! and defaults to `false`/`""`/empty until the user sets it.
//!
//! Migration: the pre-settings era wrote a hand-rolled `config.json` with
//! `movie_dir`/`tv_dir`/`tmdb_api_key`/`nfo_mode` keys (see
//! `data/config.json`). `load` folds those legacy keys into the new struct
//! the first time they are seen, so an existing install keeps its folders
//! and API key instead of starting blank.

use std::path::{Path, PathBuf};

/// All user-configurable settings shown in the Options window.
///
/// Field names are the JSON keys; renaming one breaks compatibility with
/// previously written settings files, so treat them as public API.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct UserSettings {
    // ── General ──────────────────────────────────────────────────────
    /// Default metadata source (`tmdb`, `tvdb`, `imdb`).
    pub source: String,
    /// Scraping language (`EN`, `DE`, …).
    pub language: String,
    /// Provider enable checkboxes.
    pub use_tmdb: bool,
    pub use_tvdb: bool,
    pub use_imdb: bool,
    /// "Allow adult metadata (TMDB)" — forwarded as TMDB's `include_adult`.
    pub allow_adult: bool,
    /// Download checkboxes.
    pub dl_artwork: bool,
    pub dl_subtitles: bool,
    pub dl_trailers: bool,

    // ── Library folders (Job 21: movies is a list too) ──────────────
    /// Movie library folders. Multiple entries are supported (Job 21).
    pub movie_folders: Vec<String>,
    /// TV show library folders.
    pub tv_folders: Vec<String>,

    // ── NFO ──────────────────────────────────────────────────────────
    /// NFO dialect (`kodi`, `emby`, …).
    pub nfo_mode: String,

    // ── Per-provider API keys ────────────────────────────────────────
    pub tmdb_api_key: String,
    pub omdb_api_key: String,
    pub moviemeter_api_key: String,
    pub trakt_api_key: String,
    pub tvdb_api_key: String,
    pub thesportsdb_api_key: String,
    pub anidb_api_key: String,
    pub fanarttv_api_key: String,
    pub subdl_api_key: String,
    pub opensubtitles_api_key: String,
    pub opensubtitles_com_api_key: String,
    pub mdblist_api_key: String,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            source: "tmdb".into(),
            language: "EN".into(),
            use_tmdb: true,
            use_tvdb: false,
            use_imdb: false,
            allow_adult: false,
            dl_artwork: true,
            dl_subtitles: true,
            dl_trailers: false,
            movie_folders: Vec::new(),
            tv_folders: Vec::new(),
            nfo_mode: "kodi".into(),
            tmdb_api_key: String::new(),
            omdb_api_key: String::new(),
            moviemeter_api_key: String::new(),
            trakt_api_key: String::new(),
            tvdb_api_key: String::new(),
            thesportsdb_api_key: String::new(),
            anidb_api_key: String::new(),
            fanarttv_api_key: String::new(),
            subdl_api_key: String::new(),
            opensubtitles_api_key: String::new(),
            opensubtitles_com_api_key: String::new(),
            mdblist_api_key: String::new(),
        }
    }
}

/// Where the settings file lives: `<data_dir>/settings.json`.
///
/// `data_dir` is resolved by the caller (the binary's `default_data_dir`,
/// which honours `XDG_DATA_HOME` and `--storage-dir`), so this function
/// stays pure and testable.
pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

/// Read the settings from `data_dir/settings.json`.
///
/// Never fails: a missing, unreadable or corrupt file yields
/// [`UserSettings::default`], because a broken settings file must not stop
/// the app from starting. When the new file is absent we fall back to the
/// legacy `config.json` and adopt it (see the module docs).
pub fn load(data_dir: &Path) -> UserSettings {
    let path = settings_path(data_dir);
    if let Ok(text) = std::fs::read_to_string(&path) {
        match serde_json::from_str::<UserSettings>(&text) {
            Ok(s) => return s,
            Err(e) => eprintln!("settings: ignoring unreadable {}: {e}", path.display()),
        }
    }
    // Legacy fallback: the old hand-rolled config.json.
    if let Some(legacy) = load_legacy(data_dir) {
        return legacy;
    }
    UserSettings::default()
}

/// Write the settings to `data_dir/settings.json`, creating the directory
/// if needed. Returns `Err` with a human-readable reason on failure; the
/// caller surfaces it in the status bar rather than aborting.
pub fn save(data_dir: &Path, settings: &UserSettings) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("cannot create {}: {e}", data_dir.display()))?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    let path = settings_path(data_dir);
    std::fs::write(&path, format!("{text}\n")).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(())
}

/// Read the legacy `config.json` (`movie_dir` / `tv_dir` / `tmdb_api_key` /
/// `nfo_mode`) and fold it into the new shape.
///
/// The legacy keys were inconsistent about cardinality: `movie_dirs` and
/// `tv_dirs` were arrays while `movie_dir` and `tv_dir` were single strings.
/// Both spellings are accepted, array winning when both are present.
fn load_legacy(data_dir: &Path) -> Option<UserSettings> {
    let path = data_dir.join("config.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;

    let mut s = UserSettings::default();
    let many = |key: &str| -> Vec<String> {
        v.get(key)
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let one = |key: &str| -> Option<String> { v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string()) };
    let str_field = |key: &str| -> Option<String> { v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string()) };

    let mut movie_dirs = many("movie_dirs");
    if movie_dirs.is_empty() {
        if let Some(d) = one("movie_dir") {
            movie_dirs = vec![d];
        }
    }
    let mut tv_dirs = many("tv_dirs");
    if tv_dirs.is_empty() {
        if let Some(d) = one("tv_dir") {
            tv_dirs = vec![d];
        }
    }
    s.movie_folders = movie_dirs;
    s.tv_folders = tv_dirs;
    if let Some(k) = str_field("tmdb_api_key") {
        s.tmdb_api_key = k;
    }
    if let Some(m) = str_field("nfo_mode") {
        s.nfo_mode = m;
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tmm-settings-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = tmpdir("missing");
        let s = load(&d);
        assert_eq!(s.source, "tmdb");
        assert!(s.movie_folders.is_empty());
        assert!(!s.allow_adult);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn save_then_load_roundtrips_every_field() {
        let d = tmpdir("roundtrip");
        let mut s = UserSettings::default();
        s.movie_folders = vec!["/movies/a".into(), "/movies/b".into()];
        s.tv_folders = vec!["/tv/one".into()];
        s.omdb_api_key = "secret-omdb".into();
        s.allow_adult = true;
        s.language = "DE".into();
        s.dl_trailers = true;
        s.opensubtitles_com_api_key = "oscs".into();
        save(&d, &s).unwrap();
        assert_eq!(load(&d), s, "every field must survive the round trip");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn partial_file_fills_the_rest_with_defaults() {
        // A settings file written by an older build must not panic or blank
        // out fields it does not know about.
        let d = tmpdir("partial");
        std::fs::write(
            settings_path(&d),
            r#"{"movie_folders":["/movies"],"tmdb_api_key":"k"}"#,
        )
        .unwrap();
        let s = load(&d);
        assert_eq!(s.movie_folders, vec!["/movies".to_string()]);
        assert_eq!(s.tmdb_api_key, "k");
        assert_eq!(s.language, "EN", "unknown/absent keys fall back to the default");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_file_does_not_break_startup() {
        let d = tmpdir("corrupt");
        std::fs::write(settings_path(&d), "{ not json").unwrap();
        let s = load(&d);
        assert_eq!(s.source, "tmdb");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn legacy_config_json_is_adopted() {
        let d = tmpdir("legacy");
        std::fs::write(
            d.join("config.json"),
            r#"{"movie_dir":"/movies","tv_dir":"/tv","tmdb_api_key":"abc","nfo_mode":"emby"}"#,
        )
        .unwrap();
        let s = load(&d);
        assert_eq!(s.movie_folders, vec!["/movies".to_string()]);
        assert_eq!(s.tv_folders, vec!["/tv".to_string()]);
        assert_eq!(s.tmdb_api_key, "abc");
        assert_eq!(s.nfo_mode, "emby");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn legacy_array_keys_win_over_singular() {
        let d = tmpdir("legacy-array");
        std::fs::write(
            d.join("config.json"),
            r#"{"movie_dir":"/one","movie_dirs":["/two","/three"],"tv_dirs":["/tv"]}"#,
        )
        .unwrap();
        let s = load(&d);
        assert_eq!(s.movie_folders, vec!["/two".to_string(), "/three".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }
}