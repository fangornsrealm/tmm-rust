//! Batch loader module for media file discovery and metadata parsing.
//!
//! Scans directories recursively for NFO files and media files, then parses
//! their metadata with the full-fidelity parsers and stores the parsed
//! results in the core entities.

use std::path::{Path, PathBuf};

use crate::movie::MovieNfo;
use crate::tvshow::episode::EpisodeNfo;
use crate::tvshow::season::SeasonNfo;
use crate::tvshow::show::TvShowNfo;

/// Configuration for the batch loader
#[derive(Debug, Clone, Default)]
pub struct BatchLoaderConfig {
    pub media_directories: Vec<PathBuf>,
    pub scan_subdirectories: bool,
    pub parse_nfo_files: bool,
    pub parse_mediatool_xml: bool,
    pub output_directory: Option<PathBuf>,
}

/// A parsed NFO result carrying the full parsed structure.
#[derive(Debug, Clone)]
pub enum ParsedItem {
    Movie(MovieNfo),
    TvShow(TvShowNfo),
    Season(SeasonNfo),
    Episode(EpisodeNfo),
    MediaInfo(PathBuf),
}

/// Discovered file information
#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    pub path: PathBuf,
    pub file_type: FileType,
    pub size: u64,
}

/// File type enumeration
#[derive(Debug, Clone, PartialEq)]
pub enum FileType {
    MovieNfo,
    TvShowNfo,
    SeasonNfo,
    EpisodeNfo,
    MediaFile,
    MediaInfoXml,
}

/// Batch load result
#[derive(Debug, Clone, Default)]
pub struct BatchLoadResult {
    pub discovered_files: Vec<DiscoveredFile>,
    pub parse_results: Vec<ParsedItem>,
}

/// Batch loader for media files and metadata
#[derive(Debug)]
pub struct BatchLoader {
    config: BatchLoaderConfig,
    results: Vec<ParsedItem>,
}

impl BatchLoader {
    /// Create a new batch loader with the given configuration
    pub fn new(config: BatchLoaderConfig) -> Self {
        Self { config, results: Vec::new() }
    }

    /// Scan media directories for files
    pub fn scan_media_files(&mut self) -> Vec<PathBuf> {
        let mut media_files = Vec::new();
        let extensions = ["mkv", "mp4", "avi", "mov", "wmv", "flv", "m4v", "webm"];

        for dir in &self.config.media_directories {
            if !dir.exists() {
                eprintln!("Warning: Directory does not exist: {}", dir.display());
                continue;
            }

            self.scan_directory(dir, &mut media_files, &extensions);
        }

        media_files
    }

    /// Recursively scan a directory for media files
    fn scan_directory(&self, dir: &Path, media_files: &mut Vec<PathBuf>, extensions: &[&str]) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_dir() && self.config.scan_subdirectories {
                self.scan_directory(&path, media_files, extensions);
            } else if path.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if extensions.contains(&ext.to_lowercase().as_str()) {
                        media_files.push(path.clone());
                    }
                }
            }
        }
    }

    /// Parse NFO files for a list of media files
    pub fn parse_nfo_files(&mut self, media_files: &[PathBuf]) {
        for file in media_files {
            let nfo_path = file.with_extension("nfo");

            if nfo_path.exists() {
                if let Ok(content) = std::fs::read_to_string(&nfo_path) {
                    if let Some(result) = self.parse_nfo_content(&content) {
                        self.results.push(result);
                    }
                }
            }
        }
    }

    /// Parse MediaInfo XML files for a list of media files
    pub fn parse_mediatool_xml_files(&mut self, media_files: &[PathBuf]) {
        for file in media_files {
            let xml_path = file.with_extension("mediainfo.xml");
            if xml_path.exists() {
                self.results.push(ParsedItem::MediaInfo(xml_path));
            }
        }
    }

    /// Parse NFO content and determine its type (movie / tvshow / season /
    /// episode) by the document root element, then parse it fully.
    pub fn parse_nfo_content(&self, content: &str) -> Option<ParsedItem> {
        let root = crate::common::dom::parse(content).root?;
        match root.name.as_str() {
            "movie" => Some(ParsedItem::Movie(crate::movie::parse_nfo_content(content))),
            "tvshow" => Some(ParsedItem::TvShow(crate::tvshow::show::parse_nfo_content(content))),
            "season" => Some(ParsedItem::Season(crate::tvshow::season::parse_nfo_content(content))),
            "episodedetails" | "recording" => {
                Some(ParsedItem::Episode(crate::tvshow::episode::parse_nfo_content(content)))
            }
            _ => None,
        }
    }

    /// Get all parsing results
    pub fn get_results(&self) -> &[ParsedItem] {
        &self.results
    }

    /// Clear all results
    pub fn clear_results(&mut self) {
        self.results.clear();
    }
}

impl Default for BatchLoader {
    fn default() -> Self {
        Self::new(BatchLoaderConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_batch_loader_creation() {
        let config = BatchLoaderConfig::default();
        let loader = BatchLoader::new(config);
        assert!(loader.results.is_empty());
    }

    #[test]
    fn test_parse_movie_nfo() {
        let content = r#"
        <movie>
            <title>Test Movie</title>
            <year>2024</year>
        </movie>
        "#;

        let loader = BatchLoader::default();
        let result = loader.parse_nfo_content(content).unwrap();

        match result {
            ParsedItem::Movie(nfo) => assert_eq!(nfo.title, "Test Movie"),
            _ => panic!("Expected Movie result"),
        }
    }
}
