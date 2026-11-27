//! Batch loader module for media file discovery and metadata parsing
//!
//! This module provides functionality to scan directories recursively for
//! NFO files, media files, and MediaInfo XML files, then parse their metadata.

use std::path::{Path, PathBuf};

use crate::movie::parser::MovieNfoParser;
use crate::tvshow::{TvShowNfoParser, TvShowSeasonNfoParser, TvShowEpisodeNfoParser};
use crate::mediainfo::MediaInfoXMLParser;

/// Configuration for the batch loader
#[derive(Debug, Clone, Default)]
pub struct BatchLoaderConfig {
    pub media_directories: Vec<PathBuf>,
    pub scan_subdirectories: bool,
    pub parse_nfo_files: bool,
    pub parse_mediatool_xml: bool,
    pub output_directory: Option<PathBuf>,
}

/// Result of parsing a media file
#[derive(Debug, Clone)]
pub enum ParseResult {
    Movie(String),
    TvShow(String),
    Season(String),
    Episode(String),
    MediaInfo(PathBuf),
    None,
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

/// Result of NFO parsing
#[derive(Debug, Clone)]
pub enum NfoParseResultType {
    Movie(String),
    TvShow(String),
    Season(String),
    Episode(String),
    None,
}

/// Batch load result
#[derive(Debug, Clone)]
pub struct BatchLoadResult {
    pub discovered_files: Vec<DiscoveredFile>,
    pub parse_results: Vec<ParseResult>,
}

/// Batch loader for media files and metadata
#[derive(Debug)]
pub struct BatchLoader {
    config: BatchLoaderConfig,
    results: Vec<ParseResult>,
}

impl BatchLoader {
    /// Create a new batch loader with the given configuration
    pub fn new(config: BatchLoaderConfig) -> Self {
        Self {
            config,
            results: Vec::new(),
        }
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
        for entry in std::fs::read_dir(dir).expect("Failed to read directory") {
            let entry = entry.expect("Failed to read directory entry");
            let path = entry.path();

            if path.is_dir() && self.config.scan_subdirectories {
                self.scan_directory(&path, media_files, extensions);
            } else if path.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if extensions.contains(&ext) {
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
                let content = std::fs::read_to_string(&nfo_path).unwrap_or_default();
                let result = self.parse_nfo_content(&content);
                self.results.push(result);
            }
        }
    }

    /// Parse MediaInfo XML files for a list of media files
    pub fn parse_mediatool_xml_files(&mut self, media_files: &[PathBuf]) {
        for file in media_files {
            let xml_path = file.with_extension("mediainfo.xml");

            if xml_path.exists() {
                let parser = MediaInfoXMLParser::new(&xml_path);
                match parser.parse_xml() {
                    Ok(results) => {
                        for _result in results {
                            self.results.push(ParseResult::MediaInfo(file.clone()));
                        }
                    }
                    Err(e) => {
                        eprintln!("Error parsing MediaInfo XML for {:?}: {}", file, e);
                    }
                }
            }
        }
    }

    /// Parse NFO content and return the result
    fn parse_nfo_content(&self, content: &str) -> ParseResult {
        // Try to determine the type of NFO by checking for root element
        if content.contains("<movie>") {
            if let Ok(movie) = MovieNfoParser::new(content.to_string()).parse() {
                return ParseResult::Movie(movie.title);
            }
        } else if content.contains("<tvshow>") {
            if let Ok(show) = TvShowNfoParser::new(content.to_string()).parse() {
                return ParseResult::TvShow(show.title);
            }
        } else if content.contains("<season>") {
            if let Ok(season) = TvShowSeasonNfoParser::new(content.to_string()).parse() {
                return ParseResult::Season(format!("Season {}", season.season_number.unwrap_or(-1)));
            }
        } else if content.contains("<episodedetails>") {
            if let Ok(episode) = TvShowEpisodeNfoParser::new(content.to_string()).parse() {
                return ParseResult::Episode(episode.title);
            }
        }

        ParseResult::None
    }

    /// Get all parsing results
    pub fn get_results(&self) -> &[ParseResult] {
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
        let result = loader.parse_nfo_content(content);
        
        match result {
            ParseResult::Movie(title) => assert_eq!(title, "Test Movie"),
            _ => panic!("Expected Movie result"),
        }
    }
}
