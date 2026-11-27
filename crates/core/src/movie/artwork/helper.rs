//! Helper for movie artwork management

use std::path::PathBuf;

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
