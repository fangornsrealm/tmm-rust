//! MediaFile entity module

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MediaFile {
    pub id: Uuid,
    pub file_path: PathBuf,
    pub file_name: String,
    pub file_size: u64,
    pub file_type: String,
    /// Absolute path of the file itself (used to display artwork; empty for
    /// records saved before this field existed).
    #[serde(default)]
    pub path: String,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub duration: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bitrate: Option<u32>,
    pub language: Option<String>,
    pub subtitle_languages: Vec<String>,
    pub date_added: DateTime<Utc>,
    pub last_modified: DateTime<Utc>,
}

impl MediaFile {
    pub fn new(file_path: PathBuf) -> Self {
        let file_name = file_path.file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        
        Self {
            id: Uuid::new_v4(),
            file_path,
            file_name,
            file_size: 0,
            file_type: String::new(),
            path: String::new(),
            video_codec: None,
            audio_codec: None,
            duration: None,
            width: None,
            height: None,
            bitrate: None,
            language: None,
            subtitle_languages: Vec::new(),
            date_added: Utc::now(),
            last_modified: Utc::now(),
        }
    }

    pub fn from_path(file_path: &PathBuf) -> Result<Self, MediaFileError> {
        let file_name = file_path.file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        
        let metadata = std::fs::metadata(file_path)
            .map_err(MediaFileError::Io)?;
        
        Ok(Self {
            id: Uuid::new_v4(),
            file_path: file_path.clone(),
            file_name,
            file_size: metadata.len(),
            file_type: String::new(),
            path: file_path.to_string_lossy().into_owned(),
            video_codec: None,
            audio_codec: None,
            duration: None,
            width: None,
            height: None,
            bitrate: None,
            language: None,
            subtitle_languages: Vec::new(),
            date_added: Utc::now(),
            last_modified: Utc::now(),
        })
    }
}

#[derive(Error, Debug)]
pub enum MediaFileError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Parsing error: {0}")]
    Parsing(String),
}

impl Default for MediaFile {
    fn default() -> Self {
        Self::new(PathBuf::new())
    }
}

// ------------------------------------------------------------------ MediaInfo

/// Extract real MediaInfo from a video file by shelling out to the
/// `mediainfo` CLI (as tinyMediaManager does) and parsing its XML output.
///
/// Returns a populated [`MediaFile`] (codec, resolution, bitrate, duration,
/// audio codec/language, subtitle languages). Fails clearly when `mediainfo`
/// is not installed or the file has no video track.
pub fn extract_media_info(file_path: &PathBuf) -> Result<MediaFile, MediaFileError> {
    let mut mf = MediaFile::new(file_path.clone());
    mf.path = file_path.to_string_lossy().into_owned();

    let xml = run_mediainfo_xml(file_path)
        .ok_or_else(|| MediaFileError::Parsing("mediainfo not found on PATH or failed to run".into()))?;

    let Some(video) = track_block(&xml, "Video") else {
        return Err(MediaFileError::Parsing("no video track in mediainfo output".into()));
    };

    mf.video_codec = child(&video, "Codec");
    if let Some(w) = child(&video, "Width").and_then(|s| s.parse().ok()) {
        mf.width = Some(w);
    }
    if let Some(h) = child(&video, "Height").and_then(|s| s.parse().ok()) {
        mf.height = Some(h);
    }
    if let Some(b) = child(&video, "BitRate").and_then(|s| s.parse().ok()) {
        mf.bitrate = Some(b);
    }
    if let Some(d) = child(&video, "Duration").and_then(|s| s.parse::<u64>().ok()) {
        mf.duration = Some((d / 1000) as u32); // mediainfo reports milliseconds
    }
    mf.language = child(&video, "Language");

    if let Some(audio) = track_block(&xml, "Audio") {
        mf.audio_codec = child(&audio, "Codec");
        if mf.language.is_none() {
            mf.language = child(&audio, "Language");
        }
    }
    for text in track_blocks(&xml, "Text") {
        if let Some(lang) = child(&text, "Language") {
            if !mf.subtitle_languages.contains(&lang) {
                mf.subtitle_languages.push(lang);
            }
        }
    }
    Ok(mf)
}

/// Run `mediainfo --Full --Output=XML` on the file, returning stdout if present.
fn run_mediainfo_xml(file_path: &PathBuf) -> Option<String> {
    use std::process::Command;
    let output = Command::new("mediainfo")
        .args(["--Full", "--Output=XML", &file_path.to_string_lossy()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The inner block of the first `<track type="TYPE"> … </track>` in `xml`.
fn track_block(xml: &str, type_name: &str) -> Option<String> {
    track_blocks(xml, type_name).into_iter().next()
}

/// All inner blocks of `<track type="TYPE"> … </track>` in `xml`.
fn track_blocks(xml: &str, type_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    loop {
        let Some(open) = rest.find("<track") else { break };
        let open_block = &rest[open..];
        let Some(gt) = open_block.find('>') else { break };
        let attrs = &open_block[..gt];
        if !attrs.contains(&format!(r#"type="{type_name}""#)) {
            // Skip past this <track ...> opening tag and continue searching.
            rest = &open_block[gt + 1..];
            continue;
        }
        let Some(close) = open_block.find("</track>") else { break };
        out.push(open_block[..close].to_string());
        rest = &open_block[close..];
    }
    out
}

/// The text of the first `<TAG>…</TAG>` inside `block`, if any.
fn child(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)?;
    Some(block[start..start + end].trim().to_string())
}

#[cfg(test)]
mod media_info_tests {
    use super::*;

    const SAMPLE: &str = r#"<MediaInfo>
<file>
  <track type="Video">
    <Codec>AVC</Codec>
    <Width>1920</Width>
    <Height>1080</Height>
    <BitRate>8000000</BitRate>
    <Duration>5400000</Duration>
    <Language>en</Language>
  </track>
  <track type="Audio">
    <Codec>DTS</Codec>
    <Channels>8</Channels>
  </track>
  <track type="Text">
    <Language>en</Language>
  </track>
  <track type="Text">
    <Language>de</Language>
  </track>
</file>
</MediaInfo>"#;

    #[test]
    fn track_block_selects_the_right_type() {
        let video = track_block(SAMPLE, "Video").unwrap();
        assert!(video.contains("<Codec>AVC</Codec>"));
        let audio = track_block(SAMPLE, "Audio").unwrap();
        assert!(audio.contains("<Codec>DTS</Codec>"));
    }

    #[test]
    fn child_reads_tag_text() {
        let video = track_block(SAMPLE, "Video").unwrap();
        assert_eq!(child(&video, "Codec").as_deref(), Some("AVC"));
        assert_eq!(child(&video, "Width").as_deref(), Some("1920"));
    }

    #[test]
    fn subtitle_languages_aggregates_text_tracks() {
        let langs: Vec<String> = track_blocks(SAMPLE, "Text")
            .iter()
            .filter_map(|b| child(b, "Language"))
            .collect();
        assert_eq!(langs, vec!["en".to_string(), "de".to_string()]);
    }

    #[test]
    fn parses_resolution_bitrate_duration() {
        let video = track_block(SAMPLE, "Video").unwrap();
        assert_eq!(child(&video, "Height").as_deref(), Some("1080"));
        assert_eq!(child(&video, "BitRate").as_deref(), Some("8000000"));
        assert_eq!(child(&video, "Duration").as_deref(), Some("5400000"));
    }
}
