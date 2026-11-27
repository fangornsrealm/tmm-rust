//! MediaInfo XML parsing module

use std::path::Path;
use thiserror::Error;
use quick_xml::Reader;
use quick_xml::events::Event;

/// MediaInfo XML parser error
#[derive(Error, Debug)]
pub enum MediaInfoError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),
}

/// Result type alias
pub type MediaInfoResult<T> = Result<T, MediaInfoError>;

/// MediaInfo XML parser
pub struct MediaInfoXMLParser {
    file_path: String,
}

impl MediaInfoXMLParser {
    /// Create a new MediaInfoXMLParser
    pub fn new(file_path: &Path) -> Self {
        Self {
            file_path: file_path.to_string_lossy().to_string(),
        }
    }

    /// Parse the MediaInfo XML and return a list of media files
    pub fn parse_xml(&self) -> MediaInfoResult<Vec<MediaInfoFile>> {
        let content = std::fs::read_to_string(&self.file_path)?;
        self.parse_xml_string(&content)
    }

    /// Parse MediaInfo XML from string
    pub fn parse_xml_string(&self, content: &str) -> MediaInfoResult<Vec<MediaInfoFile>> {
        let mut reader = Reader::from_str(content);
        let mut buf = Vec::new();
        let mut files = Vec::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    if e.name().0 == b"file" {
                        let mut file = MediaInfoFile::default();
                        loop {
                            match reader.read_event_into(&mut buf) {
                                Ok(Event::Start(e)) => {
                                    if e.name().0 == b"track" {
                                        let mut track = MediaInfoTrack::default();
                                        loop {
                                            match reader.read_event_into(&mut buf) {
                                                Ok(Event::Start(e)) => {
                                                    let name = e.name().0;
                                                    if name == b"type" {
                                                        if let Ok(Event::Text(t)) = reader.read_event_into(&mut buf) {
                                                            track.track_type = t.unescape()?.to_string();
                                                        }
                                                    } else if name == b"codec" {
                                                        if let Ok(Event::Text(t)) = reader.read_event_into(&mut buf) {
                                                            track.codec = t.unescape()?.to_string();
                                                        }
                                                    }
                                                }
                                                Ok(Event::End(e)) => {
                                                    if e.name().0 == b"track" {
                                                        file.tracks.push(track);
                                                        break;
                                                    }
                                                }
                                                Ok(Event::Eof) => break,
                                                Err(e) => return Err(MediaInfoError::Xml(e)),
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                Ok(Event::End(e)) => {
                                    if e.name().0 == b"file" {
                                        files.push(file);
                                        break;
                                    }
                                }
                                Ok(Event::Eof) => break,
                                Err(e) => return Err(MediaInfoError::Xml(e)),
                                _ => {}
                            }
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(MediaInfoError::Xml(e)),
                _ => {}
            }
        }

        Ok(files)
    }
}

/// MediaInfo file representation
#[derive(Debug, Clone, Default)]
pub struct MediaInfoFile {
    pub filename: String,
    pub tracks: Vec<MediaInfoTrack>,
}

/// MediaInfo track representation
#[derive(Debug, Clone, Default)]
pub struct MediaInfoTrack {
    pub track_type: String,
    pub codec: String,
}
