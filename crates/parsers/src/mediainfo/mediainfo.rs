//! MediaInfo XML parsing module.
//!
//! Port of `org.tinymediamanager.core.mediainfo.MediaInfoXMLParser`:
//! * `<MediaInfo>` root (required),
//! * one or more `<media>` (new style) or `<file>` (old style) entries,
//! * each file carries all `<track type="...">` elements,
//! * **every child element of a track** is kept as a key/value pair (like the
//!   Java `MiTrack.elements`), grouped per stream kind (`General`, `Video`,
//!   `Audio`, `Text`) in a snapshot — mirroring
//!   `Map<StreamKind, List<Map<String, String>>>`.

use std::collections::BTreeMap;
use std::path::Path;

use crate::common::dom::{self, Node};
use thiserror::Error;

/// MediaInfo XML parser error
#[derive(Error, Debug)]
pub enum MediaInfoError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid/unparseable MediaInfo XML")]
    InvalidXml,
}

/// Result type alias
pub type MediaInfoResult<T> = Result<T, MediaInfoError>;

/// MediaInfo stream kinds (subset of `org.tinymediamanager.thirdparty.MediaInfo.StreamKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub enum StreamKind {
    General,
    Video,
    Audio,
    Text,
    #[default]
    Other,
}

impl StreamKind {
    pub fn from_name(name: &str) -> Self {
        match name {
            "General" => StreamKind::General,
            "Video" => StreamKind::Video,
            "Audio" => StreamKind::Audio,
            "Text" => StreamKind::Text,
            _ => StreamKind::Other,
        }
    }
}

/// A single track: its kind + all key/value pairs of its child elements
/// (mirrors Java `MiTrack.type` + `MiTrack.elements`).
#[derive(Debug, Clone, Default)]
pub struct MediaInfoTrack {
    /// Track kind (`General` / `Video` / `Audio` / `Text` / other).
    pub kind: StreamKind,
    /// Kind name as written in the XML.
    pub kind_name: String,
    /// All child elements of the track (e.g. `Codec`, `Width`, `Height`,
    /// `Language`, `Channels`, `Duration`, `FrameRate`, ...).
    pub elements: BTreeMap<String, String>,
}

impl MediaInfoTrack {
    /// Convenience: the codec of the track (if any).
    pub fn codec(&self) -> String {
        self.elements.get("Codec").cloned().unwrap_or_default()
    }

    /// Convenience: an element value.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.elements.get(key).map(String::as_str)
    }
}

/// A parsed `<file>`/`<media>` entry: filename + per-kind snapshot of tracks
/// (mirrors Java `MediaInfoFile.snapshot`), plus duration/filesize extraction.
#[derive(Debug, Clone, Default)]
pub struct MediaInfoFile {
    /// Filename from the General track (or dummy, per Java).
    pub filename: String,
    /// Per-kind list of tracks (the Java `snapshot` map).
    pub snapshot: BTreeMap<StreamKind, Vec<MediaInfoTrack>>,
    /// Highest duration found per kind (milliseconds, MediaInfo convention).
    pub duration_ms: i64,
    /// Highest FileSize / StreamSize found (bytes).
    pub filesize: i64,
    /// All tracks in document order.
    pub tracks: Vec<MediaInfoTrack>,
}

/// MediaInfo XML parser
pub struct MediaInfoXMLParser {
    file_path: String,
}

impl MediaInfoXMLParser {
    /// Create a new MediaInfoXMLParser for a file on disk.
    pub fn new(file_path: &Path) -> Self {
        Self { file_path: file_path.to_string_lossy().into_owned() }
    }

    /// Parse the MediaInfo XML from a file.
    pub fn parse_xml(&self) -> MediaInfoResult<Vec<MediaInfoFile>> {
        let content = std::fs::read_to_string(&self.file_path)?;
        self.parse_xml_string(&content)
    }

    /// Parse MediaInfo XML content. Returns one [`MediaInfoFile`] per
    /// `<file>`/`<media>` entry with a full per-kind track snapshot.
    pub fn parse_xml_string(&self, content: &str) -> MediaInfoResult<Vec<MediaInfoFile>> {
        let doc = dom::parse(content);
        let Some(root) = doc.root else {
            return Err(MediaInfoError::InvalidXml);
        };

        // first check if there is a valid root object (old and new format)
        let root = if root.name == "MediaInfo" {
            root
        } else {
            // tolerate documents without the MediaInfo wrapper
            root
        };

        // new style <media>, fallback old style <file>
        let file_elements: Vec<&crate::common::dom::Element> = {
            let media = root.child_elements("media");
            if !media.is_empty() {
                media
            } else {
                root.child_elements("file")
            }
        };

        if file_elements.is_empty() {
            return Err(MediaInfoError::InvalidXml);
        }

        let mut files = Vec::new();
        for file_el in &file_elements {
            files.push(parse_file_element(file_el));
        }

        Ok(files)
    }
}

fn parse_file_element(file_el: &crate::common::dom::Element) -> MediaInfoFile {
    let mut tracks: Vec<MediaInfoTrack> = Vec::new();

    for track in file_el.child_elements("track") {
        let kind_name = track.attr("type");
        let mut elements = BTreeMap::new();
        for node in &track.children {
            match node {
                Node::Element(child) => {
                    elements.insert(child.name.clone(), child.whole_text());
                }
                Node::Text(_) => {}
            }
        }
        tracks.push(MediaInfoTrack {
            kind: StreamKind::from_name(&kind_name),
            kind_name,
            elements,
        });
    }

    // filename from the General track's Title (Java uses the General stream
    // for the title/file metadata)
    let mut filename = String::new();
    // duration per kind — Java: "use highest duration per kind as duration"
    let mut duration_by_kind: BTreeMap<StreamKind, i64> = BTreeMap::new();
    let mut filesize = 0i64;

    let mut snapshot: BTreeMap<StreamKind, Vec<MediaInfoTrack>> = BTreeMap::new();
    for t in &tracks {
        snapshot.entry(t.kind).or_default().push(t.clone());

        if let Some(d) = t.elements.get("Duration") {
            if let Ok(v) = d.parse::<i64>() {
                let entry = duration_by_kind.entry(t.kind).or_insert(0);
                if v > *entry {
                    *entry = v;
                }
            }
        }
        for key in ["FileSize", "StreamSize"] {
            if let Some(v) = t.elements.get(key) {
                if let Ok(n) = v.parse::<i64>() {
                    if n > filesize {
                        filesize = n;
                    }
                }
            }
        }

        if t.kind == StreamKind::General && filename.is_empty() {
            filename = t.elements.get("Title").cloned().unwrap_or_default();
        }
    }

    // overall duration = highest per-kind duration (Java behaviour)
    let duration_ms = duration_by_kind.values().max().copied().unwrap_or(0);

    MediaInfoFile {
        filename,
        snapshot,
        duration_ms,
        filesize,
        tracks,
    }
}

/// Convenience accessor for the (legacy, single-field) track list used by
/// older callers: one entry per track with kind + codec.
impl MediaInfoFile {
    /// Legacy `track_type` / `codec` projection (previously the only fields).
    pub fn legacy_tracks(&self) -> Vec<(String, String)> {
        self.tracks
            .iter()
            .map(|t| (t.kind_name.clone(), t.codec()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MediaInfo>
  <file>
    <track type="General"><Title>Revenge (2011) S01E01</Title><FileSize>7549747200</FileSize><Duration>2721000</Duration></track>
    <track type="Video"><Codec>H.264</Codec><Width>1920</Width><Height>1080</Height><FrameRate>23.976</FrameRate></track>
    <track type="Audio"><Codec>E-AC-3</Codec><Language>en</Language><Channels>6</Channels></track>
    <track type="Text"><Codec>srt</Codec><Language>de</Language></track>
  </file>
</MediaInfo>"#;

    #[test]
    fn parse_full_snapshot() {
        let parser = MediaInfoXMLParser::new(Path::new("memory://inline.xml"));
        let files = parser.parse_xml_string(SAMPLE).unwrap();
        assert_eq!(files.len(), 1);
        let f = &files[0];

        assert_eq!(f.filename, "Revenge (2011) S01E01");
        assert_eq!(f.duration_ms, 2721000);
        assert_eq!(f.filesize, 7549747200);
        assert_eq!(f.tracks.len(), 4);

        let video = &f.snapshot[&StreamKind::Video][0];
        assert_eq!(video.codec(), "H.264");
        assert_eq!(video.get("Width"), Some("1920"));
        assert_eq!(video.get("Height"), Some("1080"));
        assert_eq!(video.get("FrameRate"), Some("23.976"));

        let audio = &f.snapshot[&StreamKind::Audio][0];
        assert_eq!(audio.get("Language"), Some("en"));
        assert_eq!(audio.get("Channels"), Some("6"));

        let text = &f.snapshot[&StreamKind::Text][0];
        assert_eq!(text.get("Language"), Some("de"));
    }

    #[test]
    fn legacy_projection() {
        let parser = MediaInfoXMLParser::new(Path::new("x.xml"));
        let files = parser.parse_xml_string(SAMPLE).unwrap();
        let legacy = files[0].legacy_tracks();
        assert_eq!(legacy[1], ("Video".to_string(), "H.264".to_string()));
    }

    #[test]
    fn invalid_xml() {
        let parser = MediaInfoXMLParser::new(Path::new("x.xml"));
        assert!(parser.parse_xml_string("<html><body>nope</body></html>").is_err());
    }
}
