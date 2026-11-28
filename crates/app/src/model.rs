/// Data model for the rebuilt media library manager.
/// All sample data is invented, neutral placeholders in the shape of a
/// real library (title + sort title + year + crew + files + artwork + seasons).

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Movies,
    TvShows,
    MovieSets,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Movies => "Movies",
            Category::TvShows => "TV shows",
            Category::MovieSets => "Movie sets",
        }
    }

    /// The detail panels shown for this category (right-hand tab-view).
    pub fn panels(self) -> &'static [PanelTab] {
        match self {
            Category::MovieSets => &[PanelTab::Details, PanelTab::Cast, PanelTab::MediaFiles],
            _ => &[
                PanelTab::Details,
                PanelTab::Cast,
                PanelTab::MediaFiles,
                PanelTab::Artwork,
                PanelTab::Trailer,
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelTab {
    Details,
    Cast,
    MediaFiles,
    Artwork,
    Trailer,
}

impl PanelTab {
    pub fn label(self) -> &'static str {
        match self {
            PanelTab::Details => "Details",
            PanelTab::Cast => "Cast",
            PanelTab::MediaFiles => "Media files",
            PanelTab::Artwork => "Artwork",
            PanelTab::Trailer => "Trailer",
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct CrewMember {
    pub name: String,
    pub role: String,
}

#[derive(Clone, PartialEq)]
pub struct MediaFile {
    pub filename: String,
    pub mtype: String, // NFO, Poster, Fanart, Video, Audio, Subtitle
    pub size_kib: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub resolution: String,
    pub runtime: String,
    pub subtitle: String,
    pub created: String,
}

#[derive(Clone, PartialEq)]
pub struct Trailer {
    pub source: String,
    pub quality: String,
    pub name: String,
}

#[derive(Clone, PartialEq)]
pub struct Artwork {
    pub label: String, // Poster / Fanart / Clear logo / Theme
    pub dimensions: String,
    pub language: String, // e.g. "EN" / "DE" ("" = all)
    /// Absolute path of the image on disk (empty = placeholder only).
    pub path: String,
}

#[derive(Clone, PartialEq)]
pub struct Episode {
    pub number: u32,
    pub title: String,
    pub runtime: String,
    pub watched: bool,
}

#[derive(Clone, PartialEq)]
pub struct Season {
    pub number: u32,
    pub year: Option<i32>,
    pub plot: String,
    pub episodes: Vec<Episode>,
}

/// One row of the main table, plus a unique id for selection.
#[derive(Clone)]
pub struct Row {
    pub id: u64,
    pub category: Category,
    pub title: String,
    pub sort_title: String,
    pub year: Option<i32>,
    /// TV shows only.
    pub seasons_total: u32,
    pub episodes_total: u32,
    pub show_status: String,
    pub seasons: Vec<Season>,
    /// Movie sets only: the member titles, in order.
    pub members: Vec<String>,
    pub date_added: String,
    pub crew: Vec<CrewMember>,
    pub media_files: Vec<MediaFile>,
    pub trailers: Vec<Trailer>,
    pub artwork: Vec<Artwork>,
    pub tagline: String,
    pub plot: String,
    pub runtime: String,
    pub certification: String,
    pub external_id: String,
    /// Ratings pulled from the backend (tmm-core::Rating: source, value, votes, user).
    pub ratings: Vec<Rating>,
    /// Genres from the backend.
    pub genres: Vec<String>,
}

impl Row {
    pub fn default_for(category: Category, title: &str, id: u64) -> Row {
        Row {
            id,
            category,
            title: title.to_owned(),
            sort_title: title.to_owned(),
            year: None,
            seasons_total: 0,
            episodes_total: 0,
            show_status: String::new(),
            seasons: Vec::new(),
            members: Vec::new(),
            date_added: "12.03.2025".into(),
            crew: Vec::new(),
            media_files: Vec::new(),
            trailers: Vec::new(),
            artwork: Vec::new(),
            tagline: String::new(),
            plot: String::new(),
            runtime: String::new(),
            certification: String::new(),
            external_id: String::new(),
            ratings: Vec::new(),
            genres: Vec::new(),
        }
    }
}

/// Placeholder size label.
pub fn size_label(kib: f64) -> String {
    if kib >= 1024.0 {
        format!("{:.1} GiB", kib / 1024.0 / 1024.0)
    } else {
        format!("{:.1} MiB", kib)
    }
}

/// A rating entry (mirrors tmm-core::Rating). Shown in the Details panel.
#[derive(Clone, PartialEq)]
pub struct Rating {
    pub source: String,
    pub value: f32,
    pub votes: Option<u32>,
    pub user: bool,
}
