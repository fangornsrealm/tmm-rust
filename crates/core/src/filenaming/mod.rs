//! File naming options for movie artwork and NFO files

use crate::entities::MediaFileType;

/// Movie poster naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoviePosterNaming {
    Filename,
    FilenamePoster,
    Movie,
    Poster,
    Folder,
    Cover,
}

impl Default for MoviePosterNaming {
    fn default() -> Self {
        MoviePosterNaming::Filename
    }
}

/// Movie fanart naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieFanartNaming {
    Filename,
    FilenameFanart,
    Movie,
    Fanart,
    Background,
}

impl Default for MovieFanartNaming {
    fn default() -> Self {
        MovieFanartNaming::Filename
    }
}

/// Movie clearart naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieClearartNaming {
    Filename,
    FilenameClearart,
    Movie,
    Clearart,
}

impl Default for MovieClearartNaming {
    fn default() -> Self {
        MovieClearartNaming::Filename
    }
}

/// Movie trailer naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieTrailerNaming {
    Filename,
    FilenameTrailer,
    Movie,
    Trailer,
}

impl Default for MovieTrailerNaming {
    fn default() -> Self {
        MovieTrailerNaming::Filename
    }
}

/// Movie NFO naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieNfoNaming {
    Filename,
    FilenameNfo,
    Movie,
    Nfo,
    Folder,
    Video,
}

impl Default for MovieNfoNaming {
    fn default() -> Self {
        MovieNfoNaming::Filename
    }
}

/// Movie extra fanart naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieExtraFanartNaming {
    Filename,
    FilenameExtraFanart,
    Folder,
}

impl Default for MovieExtraFanartNaming {
    fn default() -> Self {
        MovieExtraFanartNaming::Filename
    }
}

/// Movie banner naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieBannerNaming {
    Filename,
    FilenameBanner,
    Banner,
}

impl Default for MovieBannerNaming {
    fn default() -> Self {
        MovieBannerNaming::Filename
    }
}

/// Movie thumb naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieThumbNaming {
    Filename,
    FilenameThumb,
    Movie,
    Thumb,
    Folder,
}

impl Default for MovieThumbNaming {
    fn default() -> Self {
        MovieThumbNaming::Filename
    }
}

/// Movie clearlogo naming options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieClearlogoNaming {
    Filename,
    FilenameClearlogo,
    Movie,
    Clearlogo,
}

impl Default for MovieClearlogoNaming {
    fn default() -> Self {
        MovieClearlogoNaming::Filename
    }
}

/// Get default naming based on file type
pub fn get_default_poster_naming(_file_type: MediaFileType) -> MoviePosterNaming {
    MoviePosterNaming::Filename
}

/// Get default fanart naming based on file type
pub fn get_default_fanart_naming(_file_type: MediaFileType) -> MovieFanartNaming {
    MovieFanartNaming::Filename
}

/// Get default clearart naming based on file type
pub fn get_default_clearart_naming(_file_type: MediaFileType) -> MovieClearartNaming {
    MovieClearartNaming::Filename
}

/// Get default trailer naming based on file type
pub fn get_default_trailer_naming(_file_type: MediaFileType) -> MovieTrailerNaming {
    MovieTrailerNaming::Filename
}
