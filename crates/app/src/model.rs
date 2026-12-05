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

/// Job 10: the sortable columns of the main list.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortField {
    Name,
    /// Release year (movies/sets) / air date (shows & episodes).
    Year,
    /// Metadata availability bits (NFO, artwork, …).
    Metadata,
}

impl SortField {
    pub fn label(self) -> &'static str {
        match self {
            SortField::Name => "Name",
            SortField::Year => "Year",
            SortField::Metadata => "Metadata",
        }
    }

    /// All sortable columns, in display order.
    pub fn all() -> &'static [SortField] {
        &[SortField::Name, SortField::Year, SortField::Metadata]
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
    /// Absolute path of the file on disk (empty for in-memory samples).
    pub path: String,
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

/// One indicator cell: green check (present), red cross (missing), empty
/// field (unknown — no data recorded about it).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FlagState {
    Present,
    Missing,
    Unknown,
}

impl FlagState {
    /// `true` = green check, `false` = red cross, `None` = empty field.
    pub fn as_option(self) -> Option<bool> {
        match self {
            FlagState::Present => Some(true),
            FlagState::Missing => Some(false),
            FlagState::Unknown => None,
        }
    }

    /// Convenience: `Present` or `Missing` from a known boolean.
    pub fn if_present(have: bool) -> Self {
        if have {
            FlagState::Present
        } else {
            FlagState::Missing
        }
    }
}

/// Per-media-file presence flags, shown on the right of each row in the
/// episode list (per the reference UI): a green check when the file is
/// available, a red cross when it is not, an empty field when unknown.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MediaFlags {
    /// NFO file for this video (e.g. `<video>.nfo`).
    pub nfo: FlagState,
    /// Artwork next to the video (poster / fanart / …).
    pub artwork: FlagState,
    /// Separate subtitle stream or external subtitle file.
    pub subtitles: FlagState,
    /// Audio stream inside the container.
    pub audio: FlagState,
}

impl Default for MediaFlags {
    fn default() -> Self {
        Self {
            nfo: FlagState::Unknown,
            artwork: FlagState::Unknown,
            subtitles: FlagState::Unknown,
            audio: FlagState::Unknown,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Episode {
    pub number: u32,
    pub title: String,
    pub runtime: String,
    pub watched: bool,
    /// NFO / artwork / subtitle / audio availability of the episode video.
    pub flags: MediaFlags,
}

/// Full details of one episode, rendered in the right-hand Details pane when
/// the user selects an episode row (mirrors the original UI: abstract, aired
/// date, guest stars, director, fanart, …).
#[derive(Clone, PartialEq, Default)]
pub struct EpisodeDetail {
    pub season: u32,
    pub number: u32,
    pub title: String,
    /// Original (language-specific) title, when different.
    pub original_title: String,
    pub runtime: String,
    pub watched: bool,
    /// NFO / artwork / subtitle / audio availability of the episode video.
    pub flags: MediaFlags,
    pub plot: String,
    /// Aired date (empty = unknown).
    pub aired: String,
    pub director: String,
    /// Guest stars, in order.
    pub guest_stars: Vec<String>,
    /// Other crew (writers, producers, …) as "Name (Role)" strings.
    pub crew: Vec<String>,
    /// Path of the episode's video file.
    pub path: String,
    /// Paths of this episode's own artwork files (poster, fanart, …).
    pub artwork: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub struct Season {
    pub number: u32,
    pub year: Option<i32>,
    pub plot: String,
    pub episodes: Vec<Episode>,
    /// Full details for each entry of `episodes` (same order).
    pub episode_details: Vec<EpisodeDetail>,
}

/// One row of the main table, plus a unique id for selection.
#[derive(Clone)]
pub struct Row {
    pub id: u64,
    /// The core entity's UUID (hex string, empty for in-memory samples).
    /// Used to persist a confirmed search match back to storage.
    pub uuid: String,
    /// Absolute path of the primary media file / show folder (shown at the
    /// top of the Search & Identify dialog).
    pub file_path: String,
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
    /// TV shows only: full details for the episodes of `seasons` (same
    /// order), so the Details pane can render them when selected.
    pub episode_details: Vec<Vec<EpisodeDetail>>,
    /// Movie sets only: per-member details, parallel to `members`.
    pub member_details: Vec<SetMemberDetail>,
    /// Job 12: characterart (person head-shots), keyed by the person's
    /// lower-cased name → image path. Rendered on the Cast tab for the names
    /// that have an image (the rest fall back to an initials placeholder).
    pub characterart: std::collections::HashMap<String, String>,
}

/// Details of one movie inside a Movie set (the same metadata as a standalone
/// movie row: abstract, release date, director, actors, fanart, …).
#[derive(Clone, PartialEq, Default)]
pub struct SetMemberDetail {
    pub title: String,
    pub year: String,
    pub plot: String,
    pub certification: String,
    pub runtime: String,
    pub director: String,
    pub actors: Vec<String>,
    pub path: String,
    /// Artwork file paths (poster, fanart, …).
    pub artwork: Vec<String>,
    /// External IDs line (e.g. "TMDB 123 · IMDB tt011").
    pub external_id: String,
}

impl Row {
    pub fn default_for(category: Category, title: &str, id: u64) -> Row {
        Row {
            id,
            uuid: String::new(),
            file_path: String::new(),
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
            episode_details: Vec::new(),
            member_details: Vec::new(),
            characterart: std::collections::HashMap::new(),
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

/// One row of the rename preview table (Java `MovieRenamerPreviewDialog` /
/// `TvShowRenamerPreviewDialog`): one entry (movie / TV show) and where its
/// folder + files would end up.
#[derive(Clone, PartialEq, Debug)]
pub struct RenamePreviewEntry {
    /// The row id (into `App::rows`) of the entry — used to scope the
    /// real rename to exactly the previewed rows.
    pub row_id: u64,
    /// The entry (movie / show) the row belongs to.
    pub entry: String,
    /// Old folder (where the media files currently live).
    pub old_folder: String,
    /// New folder after applying the rename profile.
    pub new_folder: String,
    /// Files unchanged by the rename (already in the right place).
    pub unchanged_files: usize,
    /// Files that would move / be renamed.
    pub changed_files: usize,
    /// True when two different entries would land on the same new folder
    /// (Java "renamerProblems" alert).
    pub problem: bool,
}

/// Per-file mapping shown in the details pane for the selected preview row
/// (Java `MediaFileTypeContainer` old → new).
#[derive(Clone, PartialEq, Debug)]
pub struct RenamePreviewFile {
    /// The file kind (VIDEO, POSTER, NFO, SUBTITLE, …).
    pub kind: String,
    /// Old absolute file path (as stored in the library).
    pub old_path: String,
    /// New absolute file path after applying the rename profile.
    pub new_path: String,
}

/// One entry's full preview (details pane): the folder move, its files, and
/// any stale files a real rename with cleanup would delete.
#[derive(Clone, PartialEq, Debug)]
pub struct RenamePreviewDetail {
    /// The entry title (movie / show).
    pub entry: String,
    pub old_folder: String,
    pub new_folder: String,
    pub files: Vec<RenamePreviewFile>,
    /// Stale files the renamer would delete (cleanup mode, dry-run).
    pub deleted: Vec<String>,
}

/// One media-file record the Edit files dialog shows and lets the user
/// edit (Java `MediaFileEditorPanel`). Mirrors the core `MediaFile` fields
/// that are meaningful to edit: type, codecs, resolution, subtitles.
#[derive(Clone, PartialEq, Debug)]
pub struct FileEntry {
    /// Stable UUID of the core `MediaFile` — used to update the record on
    /// save.
    pub file_id: String,
    /// File name (read-only — derived from the path).
    pub filename: String,
    /// File type label: VIDEO / NFO / POSTER / FANART / SUBTITLE / TRAILER
    /// / AUDIO / CHARACTERART / etc.
    pub file_type: String,
    pub video_codec: String,
    pub audio_codec: String,
    /// Resolution "WxH" (e.g. "1920x1080"); empty when unknown.
    pub resolution: String,
    /// Subtitle languages, comma-separated (e.g. "en, de").
    pub subtitle_languages: String,
}

/// The kind of a cast / crew entry in the Edit cast dialog. Mirrors
/// `tmm_core`'s `PersonType` but kept as a simple string here so the UI
/// model doesn't depend on the core crate.
#[derive(Clone, PartialEq, Debug)]
pub struct CastEntry {
    /// Person's name.
    pub name: String,
    /// The role they play (character name for actors; the crew sub-role
    /// otherwise, e.g. "Cinematography").
    pub role: String,
    /// Person type label (Actor / Director / Writer / Producer / Guest / Crew).
    pub person_type: String,
}

/// One result from a search/identification query (TMDB, TVDB, …). Shown in
/// the Search & Identify dialog's middle list; the selected one gets its
/// poster, title and overview rendered on the right.
#[derive(Clone, PartialEq)]
pub struct SearchHit {
    /// Provider id (e.g. the TMDB numeric id). Kept as the legacy numeric id
    /// for providers that expose one; for providers whose id is a string the
    /// value is the numeric part (or 0) and the string form lives in
    /// `provider_id`.
    pub id: i64,
    /// The provider's own id for this hit, in the provider's native form
    /// (e.g. `tt0111161` for IMDb, `4598` for AniDB). Populated by the new
    /// multi-provider dispatch.
    pub provider_id: String,
    /// Which provider produced this hit (`tmdb`, `imdb`, `ofdb`, …).
    pub provider: String,
    pub title: String,
    /// Release year (0 if unknown).
    pub year: i32,
    /// Vote average 0..10 from the provider (0 if unknown).
    pub vote: f32,
    /// Number of votes (0 if unknown).
    pub votes: u32,
    /// Short description shown in the preview pane.
    pub overview: String,
    /// Absolute URL of a poster image (may be empty).
    pub poster_url: String,
}
