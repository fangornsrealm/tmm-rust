//! Media file entity

use std::path::PathBuf;
use std::cmp::Ordering;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::entities::{MediaFileType, MediaFileAudioStream, MediaFileSubtitle};

/// Media file entity representing a video, audio, or subtitle file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFile {
    pub r#type: MediaFileType,
    pub path: String,
    pub filename: String,
    pub filesize: i64,
    pub filedate: i64,
    pub video_codec: String,
    pub codec_id: String,
    pub container_format: String,
    pub exact_video_format: String,
    pub video_3d_format: String,
    pub video_width: i32,
    pub video_height: i32,
    pub aspect_ratio: Option<f32>,
    pub aspect_ratio2: Option<f32>,
    pub pixel_aspect_ratio: Option<f32>,
    pub video_bitrate: i32,
    pub overall_bitrate: i32,
    pub bit_depth: i32,
    pub frame_rate: f64,
    pub duration_in_secs: i32,
    pub stacking: i32,
    pub stacking_marker: String,
    pub title: String,
    pub date_created: Option<DateTime<Utc>>,
    pub date_last_modified: Option<DateTime<Utc>>,
    pub is_iso: bool,
    pub is_animated_graphic: bool,
    pub hdr_format: String,
    pub checksums: Option<std::collections::HashMap<String, String>>,
    pub audio_streams: Vec<MediaFileAudioStream>,
    pub subtitles: Vec<MediaFileSubtitle>,
}

impl Default for MediaFile {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaFile {
    pub fn new() -> Self {
        MediaFile {
            r#type: MediaFileType::UNKNOWN,
            path: String::new(),
            filename: String::new(),
            filesize: 0,
            filedate: 0,
            video_codec: String::new(),
            codec_id: String::new(),
            container_format: String::new(),
            exact_video_format: String::new(),
            video_3d_format: String::new(),
            video_width: 0,
            video_height: 0,
            aspect_ratio: None,
            aspect_ratio2: None,
            pixel_aspect_ratio: None,
            video_bitrate: 0,
            overall_bitrate: 0,
            bit_depth: 0,
            frame_rate: 0.0,
            duration_in_secs: 0,
            stacking: 0,
            stacking_marker: String::new(),
            title: String::new(),
            date_created: Some(Utc::now()),
            date_last_modified: Some(Utc::now()),
            is_iso: false,
            is_animated_graphic: false,
            hdr_format: String::new(),
            checksums: None,
            audio_streams: Vec::new(),
            subtitles: Vec::new(),
        }
    }

    /// Check if the file is a video file
    pub fn is_video(&self) -> bool {
        matches!(self.r#type, MediaFileType::VIDEO | MediaFileType::SAMPLE)
    }

    /// Check if the file is a graphic/artwork file
    pub fn is_graphic(&self) -> bool {
        matches!(
            self.r#type,
            MediaFileType::POSTER
                | MediaFileType::FANART
                | MediaFileType::BANNER
                | MediaFileType::CLEARART
                | MediaFileType::DISC
                | MediaFileType::CLEARLOGO
                | MediaFileType::THUMB
                | MediaFileType::CHARACTERART
                | MediaFileType::KEYART
                | MediaFileType::SQUAREART
        )
    }

    /// Get the file extension
    pub fn get_extension(&self) -> String {
        std::path::Path::new(&self.filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string()
    }

    /// Get the filename without stacking marker
    pub fn get_filename_without_stacking(&self) -> String {
        if self.stacking > 0 && !self.stacking_marker.is_empty() {
            if let Some(pos) = self.filename.rfind(&self.stacking_marker) {
                return self.filename[..pos].to_string();
            }
        }
        self.filename.clone()
    }

    /// Get the file path as PathBuf
    pub fn get_file(&self) -> Option<PathBuf> {
        if self.path.is_empty() || self.filename.is_empty() {
            return None;
        }
        let path = PathBuf::from(&self.path).join(&self.filename);
        Some(path)
    }

    /// Get the basename (filename without extension)
    pub fn get_basename(&self) -> String {
        std::path::Path::new(&self.filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    }

    /// Get media info XML filename
    pub fn get_media_info_xml_filename(&self) -> String {
        format!("{}.xml", self.get_basename())
    }
}

impl PartialEq for MediaFile {
    fn eq(&self, other: &Self) -> bool {
        self.get_file() == other.get_file()
    }
}

impl Eq for MediaFile {}

impl PartialOrd for MediaFile {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MediaFile {
    fn cmp(&self, other: &Self) -> Ordering {
        self.filename.cmp(&other.filename)
    }
}
