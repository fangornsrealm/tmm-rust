//! Trakt scraper module

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TraktError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type Result<T, E = TraktError> = std::result::Result<T, E>;

/// Trakt Scraper
pub struct TraktScraper {
    client_id: String,
    client_secret: String,
}

impl TraktScraper {
    /// Create a new TraktScraper
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self {
            client_id,
            client_secret,
        }
    }
}
