//! Movie module manager - manages the movies module

use std::collections::VecDeque;
use std::sync::LazyLock;
use crate::movie::list::MovieList;

/// Settings for the movie module
pub struct MovieSettings {
    pub movie_data_source: Vec<String>,
    // Add other settings as needed
}

impl Default for MovieSettings {
    fn default() -> Self {
        Self {
            movie_data_source: Vec::new(),
        }
    }
}

/// Movie module manager - manages the movies module
pub struct MovieModuleManager {
    settings: MovieSettings,
    movie_list: MovieList,
    startup_messages: VecDeque<String>,
    enabled: bool,
}

impl MovieModuleManager {
    /// Get the singleton instance of the movie module manager
    pub fn instance() -> &'static MovieModuleManager {
        static INSTANCE: LazyLock<MovieModuleManager> = LazyLock::new(|| MovieModuleManager {
            settings: MovieSettings::default(),
            movie_list: MovieList::new(),
            startup_messages: VecDeque::new(),
            enabled: true,
        });
        &*INSTANCE
    }

    /// Get the settings for the movie module
    pub fn get_settings(&self) -> &MovieSettings {
        &self.settings
    }

    /// Get the movie list
    pub fn get_movie_list(&self) -> &MovieList {
        &self.movie_list
    }

    /// Get the module title
    pub fn get_module_title(&self) -> &'static str {
        "Movie management"
    }

    /// Check if the module is enabled
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Add a startup message
    pub fn add_startup_message(&mut self, message: &str) {
        self.startup_messages.push_back(message.to_string());
    }

    /// Get all startup messages
    pub fn get_startup_messages(&self) -> Vec<String> {
        self.startup_messages.iter().cloned().collect()
    }
}
