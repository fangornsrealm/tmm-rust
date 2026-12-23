//! Integration tests for the persistent user configuration (Job 20/21).
//!
//! These exercise `tmm_rust_lib::settings` through its public path, i.e.
//! the same API an external tool would use — not the private module path.

use std::path::PathBuf;

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tmm-settings-it-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The bug Job 20 reported: "I set OMDB key. It is not present."
#[test]
fn an_api_key_survives_a_restart() {
    let d = tmpdir("key");
    let mut s = tmm_rust_lib::settings::UserSettings::default();
    s.omdb_api_key = "abc123".into();
    tmm_rust_lib::settings::save(&d, &s).unwrap();

    // A "restart" reads it back from disk.
    let reloaded = tmm_rust_lib::settings::load(&d);
    assert_eq!(reloaded.omdb_api_key, "abc123");
    let _ = std::fs::remove_dir_all(&d);
}

/// Job 21: movie folders are a list, so several must survive.
#[test]
fn several_movie_folders_survive() {
    let d = tmpdir("folders");
    let mut s = tmm_rust_lib::settings::UserSettings::default();
    s.movie_folders = vec!["/movies/a".into(), "/movies/b".into(), "/movies/c".into()];
    s.tv_folders = vec!["/tv".into()];
    tmm_rust_lib::settings::save(&d, &s).unwrap();

    let r = tmm_rust_lib::settings::load(&d);
    assert_eq!(r.movie_folders.len(), 3);
    assert_eq!(r.movie_folders[2], "/movies/c");
    assert_eq!(r.tv_folders, vec!["/tv".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Job 20: the "Allow adult metadata (TMDB)" checkbox must stick.
#[test]
fn the_adult_flag_sticks() {
    let d = tmpdir("adult");
    let mut s = tmm_rust_lib::settings::UserSettings::default();
    assert!(!s.allow_adult, "off by default");
    s.allow_adult = true;
    tmm_rust_lib::settings::save(&d, &s).unwrap();
    assert!(tmm_rust_lib::settings::load(&d).allow_adult);
    let _ = std::fs::remove_dir_all(&d);
}

/// A settings file that a *newer* build wrote with extra keys must still
/// load on this build (forward compatibility of the file format).
#[test]
fn unknown_keys_do_not_break_loading() {
    let d = tmpdir("forward");
    std::fs::write(
        d.join("settings.json"),
        r#"{"language":"DE","some_future_key":42,"movie_folders":["/m"]}"#,
    )
    .unwrap();
    let s = tmm_rust_lib::settings::load(&d);
    assert_eq!(s.language, "DE");
    assert_eq!(s.movie_folders, vec!["/m".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}