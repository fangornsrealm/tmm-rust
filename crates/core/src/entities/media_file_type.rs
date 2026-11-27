//! Media file types for movies and artwork

use std::fmt;
use serde::{Deserialize, Serialize};

/// Media file types enum
// SCREAMING_CASE variants intentionally mirror the tinyMediaManager MediaFileType constants.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaFileType {
    VIDEO,
    TRAILER,
    SAMPLE,
    VIDEO_EXTRA,
    AUDIO,
    SUBTITLE,
    NFO,
    POSTER,
    FANART,
    BANNER,
    CLEARART,
    DISC,
    LOGO,
    CLEARLOGO,
    THUMB,
    CHARACTERART,
    KEYART,
    SQUAREART,
    SEASON_POSTER,
    SEASON_FANART,
    SEASON_BANNER,
    SEASON_THUMB,
    EXTRAFANART,
    EXTRATHUMB,
    EXTRA,
    BIF,
    GRAPHIC,
    MEDIAINFO,
    VSMETA,
    THEME,
    SKIPTRO,
    SCENEPASS,
    TEXT,
    DOUBLE_EXT,
    UNKNOWN,
}

impl Default for MediaFileType {
    fn default() -> Self {
        MediaFileType::UNKNOWN
    }
}

impl fmt::Display for MediaFileType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaFileType::VIDEO => write!(f, "video"),
            MediaFileType::TRAILER => write!(f, "trailer"),
            MediaFileType::SAMPLE => write!(f, "sample"),
            MediaFileType::VIDEO_EXTRA => write!(f, "video_extra"),
            MediaFileType::AUDIO => write!(f, "audio"),
            MediaFileType::SUBTITLE => write!(f, "subtitle"),
            MediaFileType::NFO => write!(f, "nfo"),
            MediaFileType::POSTER => write!(f, "poster"),
            MediaFileType::FANART => write!(f, "fanart"),
            MediaFileType::BANNER => write!(f, "banner"),
            MediaFileType::CLEARART => write!(f, "clearart"),
            MediaFileType::DISC => write!(f, "disc"),
            MediaFileType::LOGO => write!(f, "logo"),
            MediaFileType::CLEARLOGO => write!(f, "clearlogo"),
            MediaFileType::THUMB => write!(f, "thumb"),
            MediaFileType::CHARACTERART => write!(f, "characterart"),
            MediaFileType::KEYART => write!(f, "keyart"),
            MediaFileType::SQUAREART => write!(f, "squareart"),
            MediaFileType::SEASON_POSTER => write!(f, "season_poster"),
            MediaFileType::SEASON_FANART => write!(f, "season_fanart"),
            MediaFileType::SEASON_BANNER => write!(f, "season_banner"),
            MediaFileType::SEASON_THUMB => write!(f, "season_thumb"),
            MediaFileType::EXTRAFANART => write!(f, "extra_fanart"),
            MediaFileType::EXTRATHUMB => write!(f, "extra_thumb"),
            MediaFileType::EXTRA => write!(f, "extra"),
            MediaFileType::BIF => write!(f, "bif"),
            MediaFileType::GRAPHIC => write!(f, "graphic"),
            MediaFileType::MEDIAINFO => write!(f, "mediainfo"),
            MediaFileType::VSMETA => write!(f, "vs meta"),
            MediaFileType::THEME => write!(f, "theme"),
            MediaFileType::SKIPTRO => write!(f, "skiptro"),
            MediaFileType::SCENEPASS => write!(f, "scenepass"),
            MediaFileType::TEXT => write!(f, "text"),
            MediaFileType::DOUBLE_EXT => write!(f, "double_ext"),
            MediaFileType::UNKNOWN => write!(f, "unknown"),
        }
    }
}

/// Media file audio stream information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFileAudioStream {
    pub index: u32,
    pub language: String,
    pub codec: String,
    pub channels: u32,
    pub bitrate: Option<u32>,
    pub title: Option<String>,
}

impl Default for MediaFileAudioStream {
    fn default() -> Self {
        Self {
            index: 0,
            language: String::new(),
            codec: String::new(),
            channels: 0,
            bitrate: None,
            title: None,
        }
    }
}

/// Media file subtitle information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFileSubtitle {
    pub index: u32,
    pub language: String,
    pub codec: String,
    pub title: Option<String>,
    pub default: bool,
    pub forced: bool,
}

impl Default for MediaFileSubtitle {
    fn default() -> Self {
        Self {
            index: 0,
            language: String::new(),
            codec: String::new(),
            title: None,
            default: false,
            forced: false,
        }
    }
}
