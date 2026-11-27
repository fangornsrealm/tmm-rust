//! Movie settings

use std::collections::VecDeque;
use crate::filenaming::{MovieNfoNaming, MovieTrailerNaming, MoviePosterNaming, MovieFanartNaming, MovieExtraFanartNaming, MovieBannerNaming, MovieClearartNaming, MovieThumbNaming, MovieClearlogoNaming};

/// Movie settings configuration
pub struct MovieSettings {
    movie_data_source: Vec<String>,
    nfo_filenames: VecDeque<MovieNfoNaming>,
    trailer_filenames: VecDeque<MovieTrailerNaming>,
    poster_filenames: VecDeque<MoviePosterNaming>,
    fanart_filenames: VecDeque<MovieFanartNaming>,
    extra_fanart_filenames: VecDeque<MovieExtraFanartNaming>,
    banner_filenames: VecDeque<MovieBannerNaming>,
    clearart_filenames: VecDeque<MovieClearartNaming>,
    thumb_filenames: VecDeque<MovieThumbNaming>,
    clearlogo_filenames: VecDeque<MovieClearlogoNaming>,
    renamer_folder_pattern: String,
    renamer_file_pattern: String,
}

impl MovieSettings {
    pub const DEFAULT_RENAMER_FOLDER_PATTERN: &'static str = "${title}${ - ,edition,} (${year})";
    pub const DEFAULT_RENAMER_FILE_PATTERN: &'static str = "${title}${ - ,edition,} (${year}) ${videoFormat} ${audioCodec}";

    /// Get singleton instance (simplified for now)
    pub fn instance() -> &'static MovieSettings {
        static INSTANCE: std::sync::OnceLock<MovieSettings> = std::sync::OnceLock::new();
        INSTANCE.get_or_init(|| MovieSettings::new())
    }

    pub fn new() -> Self {
        Self {
            movie_data_source: Vec::new(),
            nfo_filenames: VecDeque::from(vec![
                MovieNfoNaming::Filename,
                MovieNfoNaming::FilenameNfo,
                MovieNfoNaming::Movie,
                MovieNfoNaming::Nfo,
                MovieNfoNaming::Folder,
                MovieNfoNaming::Video,
            ]),
            trailer_filenames: VecDeque::from(vec![
                MovieTrailerNaming::Filename,
                MovieTrailerNaming::FilenameTrailer,
                MovieTrailerNaming::Movie,
                MovieTrailerNaming::Trailer,
            ]),
            poster_filenames: VecDeque::from(vec![
                MoviePosterNaming::Filename,
                MoviePosterNaming::FilenamePoster,
                MoviePosterNaming::Movie,
                MoviePosterNaming::Poster,
                MoviePosterNaming::Folder,
                MoviePosterNaming::Cover,
            ]),
            fanart_filenames: VecDeque::from(vec![
                MovieFanartNaming::Filename,
                MovieFanartNaming::FilenameFanart,
                MovieFanartNaming::Movie,
                MovieFanartNaming::Fanart,
                MovieFanartNaming::Background,
            ]),
            extra_fanart_filenames: VecDeque::from(vec![
                MovieExtraFanartNaming::Filename,
                MovieExtraFanartNaming::FilenameExtraFanart,
                MovieExtraFanartNaming::Folder,
            ]),
            banner_filenames: VecDeque::from(vec![]),
            clearart_filenames: VecDeque::from(vec![
                MovieClearartNaming::Filename,
                MovieClearartNaming::FilenameClearart,
                MovieClearartNaming::Movie,
                MovieClearartNaming::Clearart,
            ]),
            thumb_filenames: VecDeque::from(vec![
                MovieThumbNaming::Filename,
                MovieThumbNaming::FilenameThumb,
                MovieThumbNaming::Movie,
                MovieThumbNaming::Thumb,
                MovieThumbNaming::Folder,
            ]),
            clearlogo_filenames: VecDeque::from(vec![
                MovieClearlogoNaming::Filename,
                MovieClearlogoNaming::FilenameClearlogo,
                MovieClearlogoNaming::Movie,
                MovieClearlogoNaming::Clearlogo,
            ]),
            renamer_folder_pattern: Self::DEFAULT_RENAMER_FOLDER_PATTERN.to_string(),
            renamer_file_pattern: Self::DEFAULT_RENAMER_FILE_PATTERN.to_string(),
        }
    }

    /// Get movie data sources
    pub fn get_movie_data_source(&self) -> &[String] {
        &self.movie_data_source
    }

    /// Get NFO filenames
    pub fn get_nfo_filenames(&self) -> Vec<MovieNfoNaming> {
        self.nfo_filenames.iter().cloned().collect()
    }

    /// Get trailer filenames
    pub fn get_trailer_filenames(&self) -> Vec<MovieTrailerNaming> {
        self.trailer_filenames.iter().cloned().collect()
    }

    /// Get poster filenames
    pub fn get_poster_filenames(&self) -> Vec<MoviePosterNaming> {
        self.poster_filenames.iter().cloned().collect()
    }

    /// Get fanart filenames
    pub fn get_fanart_filenames(&self) -> Vec<MovieFanartNaming> {
        self.fanart_filenames.iter().cloned().collect()
    }

    /// Get extra fanart filenames
    pub fn get_extra_fanart_filenames(&self) -> Vec<MovieExtraFanartNaming> {
        self.extra_fanart_filenames.iter().cloned().collect()
    }

    /// Get banner filenames
    pub fn get_banner_filenames(&self) -> Vec<MovieBannerNaming> {
        self.banner_filenames.iter().cloned().collect()
    }

    /// Get clearart filenames
    pub fn get_clearart_filenames(&self) -> Vec<MovieClearartNaming> {
        self.clearart_filenames.iter().cloned().collect()
    }

    /// Get thumb filenames
    pub fn get_thumb_filenames(&self) -> Vec<MovieThumbNaming> {
        self.thumb_filenames.iter().cloned().collect()
    }

    /// Get clearlogo filenames
    pub fn get_clearlogo_filenames(&self) -> Vec<MovieClearlogoNaming> {
        self.clearlogo_filenames.iter().cloned().collect()
    }

    /// Get renamer folder pattern
    pub fn get_renamer_folder_pattern(&self) -> &str {
        &self.renamer_folder_pattern
    }

    /// Get renamer file pattern
    pub fn get_renamer_file_pattern(&self) -> &str {
        &self.renamer_file_pattern
    }
}

impl Default for MovieSettings {
    fn default() -> Self {
        Self::new()
    }
}
