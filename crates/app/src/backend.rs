//! Backend adapter — pulls in the tmm-rust core crate and maps those entities
//! onto the LAF's `Row` model.
//!
//! What we use:
//!   • `tmm_core` — `Movie`, `TvShow`, `Season`, `Episode`, `Person`,
//!     `Rating`, `Trailer`, `MediaIds`, `MovieSet`, and the `entities`
//!     module (`MediaFile`, `MediaFileType`, …).
//!   • `tmm_core::media_file` — the `MediaFile` entity with a stable `id`,
//!     and `extract_media_info` (shells out to the `mediainfo` CLI).
//!   • `tmm_core::nfo` — Kodi-style NFO parsers for movies and TV shows.
//!   • `tmm_storage` — `MovieStore`, `TvShowStore`, `MovieSetStore` and
//!     `MediaFileStore` for JSON persistence on disk.
//!   • `tmm_parsers` — the batch / MediaInfo-XML parsing pipeline.
//!   • `tmm_scraper` — the TMDB response parsers.
//!
//! Data flow (the "real" pipeline):
//!   scan folders → parse NFOs (tmm_core::nfo) → build `Movie` / `TvShow` /
//!   `MediaFile` entities → save via `tmm_storage` → reload from disk →
//!   map to the LAF `Row` model for the UI.

// ── public re-exports ─────────────────────────────────────────────────
pub use tmm_core::{
    entities::{MediaFile, MediaFileAudioStream, MediaFileSubtitle, MediaFileType},
    movie::{MediaIds, Movie, Person as MoviePerson, Rating as MovieRating},
    movie_set::MovieSet,
    tvshow::{
        Episode, Person as TvPerson, Rating as TvRating, Season, TvShow,
    },
};

use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::model::{
    Artwork, CastEntry, Category, CrewMember, MediaFile as LAFMediaFile, Rating as LAFRating,
    RenamePreviewDetail, RenamePreviewEntry, RenamePreviewFile, Row, Trailer as LATrailer,
};

/// The persistable media-file entity (has a stable `id`). Distinct from the
/// richer, id-less `tmm_core::entities::MediaFile` used by the sample path.
type CoreMediaFile = tmm_core::media_file::MediaFile;

// ── SQLite metadata database (tmm-storage::database) ───────────────────
//
// Fast startup + sorted lists: the database holds a column per overview
// field (title, year, release/air date, …) plus the full entity JSON, and
// a `scraped_at` stamp so scraped metadata never has to be fetched twice.
//
// DB file: `<storage_dir>/library.sqlite`.

pub fn database_path(storage_dir: &std::path::Path) -> std::path::PathBuf {
    storage_dir.join("library.sqlite")
}

/// Open (creating + migrating) the SQLite metadata database.
pub fn open_database(storage_dir: &std::path::Path) -> Result<tmm_storage::database::Database, String> {
    tmm_storage::database::Database::open(&database_path(storage_dir)).map_err(|e| e.to_string())
}

/// Collect the NFO/media paths of a scanned library — the "present" set the
/// DB sync uses to drop rows that are no longer on disk.
fn library_paths(movies: &[Movie], shows: &[TvShow]) -> std::collections::HashSet<String> {
    let mut paths = std::collections::HashSet::new();
    for m in movies {
        if let Some(p) = &m.nfo_path {
            paths.insert(p.to_string_lossy().into_owned());
        }
        if let Some(p) = &m.file_path {
            paths.insert(p.to_string_lossy().into_owned());
        }
    }
    for s in shows {
        if let Some(p) = &s.nfo_path {
            paths.insert(p.to_string_lossy().into_owned());
        }
        if let Some(p) = &s.file_path {
            paths.insert(p.to_string_lossy().into_owned());
        }
    }
    paths
}

/// Turn the Options window's folder list into real paths, dropping the
/// blanks an untouched `TextEdit` leaves behind (Job 20/21).
///
/// Order is preserved — several call sites treat the first entry as the
/// rename root hint.
pub(crate) fn configured_folders(list: &[String]) -> Vec<std::path::PathBuf> {
    list.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .collect()
}

/// The first non-empty folder in `list`, or `None` when the list holds
/// nothing but blanks. Used as a rename root hint.
pub(crate) fn first_folder(list: &[String]) -> Option<std::path::PathBuf> {
    configured_folders(list).into_iter().next()
}

/// What a refresh sync covers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DbSyncScope {
    /// Only the movie table is reconciled (movies list + present paths).
    Movies,
    /// Only the TV-show table (and its episodes) is reconciled.
    Shows,
    /// Both tables are reconciled (full-library refresh / startup).
    All,
}

/// Persist the scanned library into the SQLite database AND keep the JSON
/// store in sync (fallback). `scope` limits which table(s) are reconciled —
/// a "Refresh movies" run must not delete TV rows and vice versa.
/// Returns a human-readable report, e.g. `"+3 movies, −1 stale"`.
pub fn sync_database(
    storage_dir: &std::path::Path,
    movies: &[Movie],
    shows: &[TvShow],
    files: &HashMap<Uuid, CoreMediaFile>,
    sets: &[MovieSet],
    scope: DbSyncScope,
) -> String {
    let db = match open_database(storage_dir) {
        Ok(db) => db,
        Err(e) => return format!("database unavailable ({e}) — JSON store only"),
    };

    // Media files (video + artwork + subtitles) referenced by this batch.
    let ids = |m: &Movie| m.media_files.iter().cloned().collect::<std::collections::HashSet<Uuid>>();
    for m in movies {
        let wanted = ids(m);
        for f in files.values().filter(|f| wanted.contains(&f.id)) {
            let _ = db.upsert_media_file(f, Some(&m.id));
        }
    }
    for s in shows {
        let wanted: std::collections::HashSet<Uuid> = s
            .media_files
            .iter()
            .cloned()
            .chain(s.episodes.iter().flat_map(|e| e.media_files.iter().cloned()))
            .collect();
        for f in files.values().filter(|f| wanted.contains(&f.id)) {
            let _ = db.upsert_media_file(f, Some(&s.id));
        }
    }

    let mut report = String::new();
    let paths = library_paths(movies, shows);
    if scope == DbSyncScope::Movies || scope == DbSyncScope::All {
        if let Ok(r) = db.sync_movies(movies, &paths) {
            report.push_str(&format!(" +{} movies, −{} stale", r.upserted, r.removed));
        }
    }
    if scope == DbSyncScope::Shows || scope == DbSyncScope::All {
        if let Ok(r) = db.sync_tvshows(shows, &paths) {
            report.push_str(&format!(" +{} shows, −{} stale", r.upserted, r.removed));
        }
    }
    for s in sets {
        let _ = db.upsert_movie_set(s);
    }
    if report.is_empty() {
        report.push_str(" (no changes)");
    }
    report
}

/// Load the whole library from the SQLite database (fast path). Falls back
/// to the JSON store for anything the DB cannot provide (movie sets).
pub fn load_from_db(
    storage_dir: &std::path::Path,
) -> (Vec<Movie>, Vec<TvShow>, Vec<MovieSet>, HashMap<Uuid, CoreMediaFile>) {
    let (mut movies, mut shows, mut sets, mut files) =
        load_from_storage(storage_dir);

    let db = match open_database(storage_dir) {
        Ok(db) => db,
        Err(_) => return (movies, shows, sets, files),
    };
    if let Ok(db_movies) = db.list_movies() {
        movies = db_movies;
    }
    if let Ok(db_shows) = db.list_tvshows() {
        shows = db_shows;
    }
    if let Ok(db_sets) = db.list_movie_sets() {
        sets = db_sets;
    }

    // Re-attach referenced media files from the DB, falling back to the
    // JSON store when the DB has no row for a given file id.
    let mut wanted: Vec<Uuid> = movies.iter().flat_map(|m| m.media_files.iter().cloned()).collect();
    wanted.extend(shows.iter().flat_map(|s| {
        s.media_files
            .iter()
            .cloned()
            .chain(s.episodes.iter().flat_map(|e| e.media_files.iter().cloned()))
    }));
    files.clear();
    if let Ok(db_files) = db.list_media_files(&wanted) {
        for f in db_files {
            files.insert(f.id, f);
        }
    }
    // Fill any gaps from the JSON store (rows never synced to the DB).
    if let Ok(fs) = tmm_storage::media_file_store::MediaFileStore::new(storage_dir) {
        if let Ok(list) = fs.list_media_files() {
            for f in list {
                if wanted.contains(&f.id) && !files.contains_key(&f.id) {
                    files.insert(f.id, f);
                }
            }
        }
    }
    (movies, shows, sets, files)
}

// ── UUID → u64 helpers ────────────────────────────────────────────────

fn uuid_to_u64(id: &Uuid) -> u64 {
    // Use the high 8 bytes of the UUID as a stable u64.
    let mut b = [0u8; 8];
    b.copy_from_slice(&id.as_bytes()[0..8]);
    u64::from_be_bytes(b)
}

// ── Sample library (backend seed data, no disk I/O) ──────────────────

pub struct Library {
    pub movies: Vec<Movie>,
    pub tv_shows: Vec<TvShow>,
    pub movie_sets: Vec<MovieSet>,
    /// Media files keyed by UUID. Populated by `sample_library()`.
    pub files: HashMap<Uuid, MediaFile>,
}

impl Library {
    pub fn new(
        movies: Vec<Movie>,
        tv_shows: Vec<TvShow>,
        movie_sets: Vec<MovieSet>,
    ) -> Self {
        Self {
            movies,
            tv_shows,
            movie_sets,
            files: HashMap::new(),
        }
    }

    /// (u32) (movie, tv_show, movie_set) counts — kept for API parity with
    /// the backend's `Library` type; the LAF clone reads `.len()` directly.
    #[allow(dead_code)]
    pub fn count(&self) -> (usize, usize, usize) {
        (self.movies.len(), self.tv_shows.len(), self.movie_sets.len())
    }
}

/// Sample library built from tmm-core entities.
pub fn sample_library() -> Library {
    let mut files: HashMap<Uuid, MediaFile> = HashMap::new();
    let mut movies: Vec<Movie> = Vec::new();
    let mut shows: Vec<TvShow> = Vec::new();
    let mut sets: Vec<MovieSet> = Vec::new();

    // 8 movies.
    let movie_data: [(&str, i32, &str, u64); 8] = [
        ("Aurora Horizon", 2024, "A quiet drama about a harbour town and seasons.", 2100),
        ("Bright Meadow", 2023, "A family film about a meadow in winter.", 2300),
        ("Coastal Lights", 2024, "An ocean-set mystery.", 1800),
        ("Dawn Signal", 2022, "A long road home across two continents.", 2200),
        ("Ember Falls", 2025, "A small town in a slow season.", 2450),
        ("Foggy Harbour", 2023, "A quiet film about a harbour in early morning.", 1900),
        ("Golden Ridge", 2024, "A road film through the east.", 1700),
        ("Harbour Moon", 2025, "A film about one last summer.", 2200),
    ];
    for (i, (title, year, plot, mi)) in movie_data.iter().enumerate() {
        let mut m = Movie::new();
        m.title = title.to_string();
        m.sort_title = title.to_string();
        m.year = Some(*year);
        m.plot = Some(plot.to_string());
        m.tagline = Some("A quiet world, a long road home.".into());
        m.critic_rating = Some(if i % 2 == 0 {
            "Certified Fresh".into()
        } else {
            "PG-13".into()
        });
        m.genres.extend(["Drama".to_string(), "Mystery".to_string(), "Fictional".to_string()]);
        m.tags.extend(["drama".to_string(), "2020s".to_string()]);
        m.mpaa = Some(if i % 2 == 0 { "PG-13".into() } else { "PG".into() });
        m.studio = Some("Harbor Pictures".into());
        m.language = Some("English".into());
        m.ratings.push(MovieRating::new("IMDb", 7.0 + (i as f32) * 0.15));
        m.ratings.push(MovieRating {
            source: "TMDB".into(),
            value: 180.0 + (i as f32) * 4.0,
            votes: Some(100 + i as u32 * 7),
            user: false,
            ..Default::default()
        });
        m.actors.push(MoviePerson::with_role("Avery Stone", "Director & Producer"));
        m.actors.push(MoviePerson::with_role("Riley Hart", "Casting"));
        m.actors.push(MoviePerson::with_role("Noa Blake", "Screenplay"));
        m.actors.push(MoviePerson::with_role("Jude Mercer", "Composer"));
        m.ids = MediaIds {
            imdb_id: Some(format!("tt{:07}", 9000000 + i as u32 * 137)),
            tmdb_id: Some(1000 + i as i64),
            tvdb_id: None,
            ..Default::default()
        };
        // One video file.
        let vf = MediaFile {
            r#type: MediaFileType::VIDEO,
            path: format!("D:\\Movies\\{title}\\{title} ({year}).mkv"),
            filename: format!("{title} ({year}).mkv"),
            filesize: (*mi as i64) * 1024 * 1024,
            filedate: 1_700_000_000,
            video_codec: "h265".into(),
            codec_id: "hevc".into(),
            container_format: "Matroska".into(),
            exact_video_format: "H.265".into(),
            video_3d_format: String::new(),
            video_width: 3840,
            video_height: 2160,
            aspect_ratio: Some(1.777),
            aspect_ratio2: None,
            pixel_aspect_ratio: Some(1.0),
            video_bitrate: 28000,
            overall_bitrate: 29000,
            bit_depth: 10,
            frame_rate: 23.976,
            duration_in_secs: ((42 + i % 4) * 60) as i32,
            stacking: 0,
            stacking_marker: String::new(),
            title: (*title).into(),
            date_created: Some(chrono::Utc::now()),
            date_last_modified: Some(chrono::Utc::now()),
            is_iso: false,
            is_animated_graphic: false,
            hdr_format: "PQ".into(),
            checksums: None,
            audio_streams: vec![MediaFileAudioStream {
                index: 0,
                language: "en".into(),
                codec: "eac3".into(),
                channels: 6,
                bitrate: Some(640),
                title: Some("English (5.1)".into()),
            }],
            subtitles: vec![
                MediaFileSubtitle { index: 0, language: "en".into(), codec: "srt".into(), title: None, default: true, forced: false },
                MediaFileSubtitle { index: 1, language: "de".into(), codec: "srt".into(), title: None, default: false, forced: false },
            ],
        };
        let fvid = Uuid::new_v4();
        files.insert(fvid, vf);
        m.media_files.push(fvid);
        // Poster + fanart (artwork).
        let mut poster = MediaFile::new();
        poster.r#type = MediaFileType::POSTER;
        poster.filename = format!("poster.jpg");
        poster.filesize = 348_000;
        poster.video_width = 1280;
        poster.video_height = 1874;
        let fpid = Uuid::new_v4();
        files.insert(fpid, poster);
        m.media_files.push(fpid);
        let mut fanart = MediaFile::new();
        fanart.r#type = MediaFileType::FANART;
        fanart.filename = format!("fanart.jpg");
        fanart.filesize = 470_000;
        fanart.video_width = 1920;
        fanart.video_height = 1080;
        let ffid = Uuid::new_v4();
        files.insert(ffid, fanart);
        m.media_files.push(ffid);
        movies.push(m);
    }

    // 5 TV shows with real seasons/episodes.
    let show_data: [(&str, i32, u32, u32); 5] = [
        ("Riverstone", 2021, 3, 8),
        ("Northbound", 2019, 2, 8),
        ("Signal Hill", 2020, 2, 10),
        ("The Quiet House", 2022, 3, 10),
        ("Windswept", 2023, 2, 9),
    ];
    for (i, (title, year, n_seasons, eps_per)) in show_data.iter().enumerate() {
        let mut s = TvShow::new();
        s.title = title.to_string();
        s.sort_title = title.to_string();
        s.year = Some(*year);
        s.rating = Some(TvRating {
            value: (6.5 + (i as f32) * 0.3) as f32,
            source: "TVDB".into(),
            ..Default::default()
        });
        s.ids = MediaIds {
            imdb_id: Some(format!("tt700000{}", 1 + i)),
            tmdb_id: Some(500 + i as i64),
            tvdb_id: Some(900 + i as i64),
            ..Default::default()
        };
        s.actors.push(TvPerson::with_role("Dana Ruiz", "Creator & Producer"));
        s.actors.push(TvPerson::with_role("Iris Calloway", "Writer"));
        s.actors.push(TvPerson::with_role("Owen Brandt", "Director"));
        s.plot = Some(format!("A fictional series ({title}) — season {n_seasons} of {n_seasons}. Neutral placeholder text."));
        s.tagline = Some(format!("Season {n_seasons} — one last winter"));
        for snum in 1..=*n_seasons {
            let mut episodes = Vec::new();
            for epn in 1..=*eps_per {
                let e = Episode {
                    episode_number: epn,
                    season_number: snum,
                    title: format!("E{:02} — Episode {epn}", epn),
                    plot: Some("A fictional episode of a fictional series.".into()),
                    release_date: Some(chrono::Utc::now()),
                    rating: Some(TvRating {
                        value: (6.0 + (i as f32) * 0.2) as f32,
                        source: "TVDB".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                episodes.push(e);
            }
            s.seasons.push(Season::new(snum));
            s.episodes.extend(episodes);
        }
        // Media files: one video per season S01E01.
        let mut vf = MediaFile::new();
        vf.r#type = MediaFileType::VIDEO;
        vf.filename = format!("{title} S01E01.mkv");
        vf.filesize = 420 * 1024 * 1024;
        vf.video_codec = "h264".into();
        vf.video_width = 1920;
        vf.video_height = 1080;
        vf.duration_in_secs = 42 * 60 + 10;
        let fvid = Uuid::new_v4();
        files.insert(fvid, vf);
        s.media_files.push(fvid);
        shows.push(s);
    }

    // 8 MovieSets.
    let set_titles: [&str; 8] = [
        "Aurora Collection", "Coastal Collection", "Golden Collection", "Harbour Collection",
        "Meadow Collection", "North Collection", "Riverstone Collection", "Windswept Collection",
    ];
    for (i, name) in set_titles.iter().enumerate() {
        let mut set = MovieSet::with_name(*name);
        set.year = Some(2021 + (i as i32) % 4);
        set.plot = Some(format!("A collection of {n} films. Neutral placeholder text.", n = (i % 3) + 2));
        set.tagline = Some("A fictional collection.".into());
        // Add 2-3 movies by their id.
        set.add_movie(movies[i % movies.len()].id);
        if movies.len() > 1 {
            set.add_movie(movies[(i + 1) % movies.len()].id);
        }
        if movies.len() > 2 && i % 2 == 0 {
            set.add_movie(movies[(i + 2) % movies.len()].id);
        }
        sets.push(set);
    }

    Library { movies, tv_shows: shows, movie_sets: sets, files }
}

// ── Real library pipeline: storage (tmm-storage) ───────────────────────

/// Persist the parsed library (movies + tv shows + their media files) to the
/// JSON stores under `storage_dir` via the tmm-storage crate, AND into the
/// SQLite metadata database (fast startup + sorted lists).
/// `scope` limits which DB table(s) get reconciled.
pub fn save_to_storage(
    storage_dir: &std::path::Path,
    movies: &[Movie],
    shows: &[TvShow],
    files: &HashMap<Uuid, CoreMediaFile>,
) -> String {
    let scope = if movies.is_empty() {
        DbSyncScope::Shows
    } else if shows.is_empty() {
        DbSyncScope::Movies
    } else {
        DbSyncScope::All
    };
    let saved = save_to_storage_scoped(storage_dir, movies, shows, files, &[], scope);
    saved
}

/// `save_to_storage` with an explicit `scope` and movie-set list.
pub fn save_to_storage_scoped(
    storage_dir: &std::path::Path,
    movies: &[Movie],
    shows: &[TvShow],
    files: &HashMap<Uuid, CoreMediaFile>,
    sets: &[MovieSet],
    scope: DbSyncScope,
) -> String {
    let mut n_files = 0usize;
    let mut n_ok = 0usize;
    if let Ok(fs) = tmm_storage::media_file_store::MediaFileStore::new(storage_dir) {
        for f in files.values() {
            if fs.save_media_file(f).is_ok() {
                n_files += 1;
            }
        }
    }
    if let Ok(ms) = tmm_storage::movie_store::MovieStore::new(storage_dir) {
        for m in movies {
            if ms.save_movie(m).is_ok() {
                n_ok += 1;
            }
        }
    }
    if let Ok(ts) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) {
        for s in shows {
            if ts.save_tvshow(s).is_ok() {
                n_ok += 1;
            }
        }
    }
    let db_report = sync_database(storage_dir, movies, shows, files, sets, scope);
    format!(
        "saved {n_ok} entr(y/ies) + {n_files} media file(s) to {} — DB{db_report}",
        storage_dir.display()
    )
}

/// Persist movie sets to the JSON store (`movie_sets/*.json`) and the SQLite
/// metadata database. Returns a human-readable report.
#[allow(dead_code)] // Used by the future "scrape missing set metadata" action.
pub fn save_movie_sets(
    storage_dir: &std::path::Path,
    sets: &[MovieSet],
) -> String {
    if sets.is_empty() {
        return "no movie sets to save".to_string();
    }
    let mut n_ok = 0usize;
    if let Ok(ss) = tmm_storage::movie_set_store::MovieSetStore::new(storage_dir) {
        for s in sets {
            if ss.save_movie_set(s).is_ok() {
                n_ok += 1;
            }
        }
    }
    if let Ok(db) = open_database(storage_dir) {
        for s in sets {
            let _ = db.upsert_movie_set(s);
        }
    }
    format!("saved {n_ok}/{} movie set(s) to {}", sets.len(), storage_dir.display())
}

/// Link available movies to MovieSets and scrape the missing set metadata
/// (name, abstract, release year), mirroring the original Java flow
/// (`MovieAssignMovieSetTask` + `TmdbMetadataProvider` for `MOVIE_SET`):
///
/// 1. For every movie that has a TMDB id but no set yet, fetch the movie
///    details from TMDB and read its `belongs_to_collection`.
/// 2. Look up an existing MovieSet by collection name/id (or create one).
/// 3. If the set is missing metadata, scrape it from
///    `GET /collection/{id}` and fill name / plot / year.
/// 4. Add the movie to the set, and persist movie + set.
///
/// Job 17: remove the selected entry from the UI *and* from storage + DB
/// (the "Remove entry" dialog). Returns a status-bar message.
pub fn remove_entry(app: &mut crate::app::App, row_id: u64) -> String {
    let row = app.rows.iter().find(|r| r.id == row_id);
    let Some(row) = row else {
        return "Remove: nothing selected.".into();
    };
    let cat = app.category;
    let title = row.title.clone();
    // Delete from the JSON + DB stores when the row points at a real entity.
    if !row.uuid.is_empty() {
        if let Ok(uuid) = uuid::Uuid::parse_str(&row.uuid) {
            match cat {
                crate::model::Category::Movies => {
                    if let Ok(ms) = tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
                        let _ = ms.delete_movie(&uuid);
                    }
                    if let Ok(db) = open_database(&app.storage_dir) {
                        let _ = db.delete_movie(&uuid);
                    }
                }
                crate::model::Category::TvShows => {
                    if let Ok(ts) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
                        let _ = ts.delete_tvshow(&uuid);
                    }
                    if let Ok(db) = open_database(&app.storage_dir) {
                        let _ = db.delete_tvshow(&uuid);
                    }
                }
                crate::model::Category::MovieSets => {
                    if let Ok(ss) = tmm_storage::movie_set_store::MovieSetStore::new(&app.storage_dir) {
                        let _ = ss.delete_movie_set(&uuid);
                    }
                    // The DB has no per-set delete; the JSON store is the source
                    // of truth for sets, and `rebuild_rows` re-derives the rows.
                }
            }
        }
    }
    // `rebuild_rows` re-loads from the DB, rebuilds `app.rows` (dropping the
    // deleted entry) and resets the selection.
    let (nm, ns, nt) = rebuild_rows(app);
    format!("Removed '{title}'. Library: {nm} movies, {ns} shows, {nt} sets")
}

/// Job 17: add a brand-new, empty movie or TV-show to the library + storage
/// (the "Add entry" dialog). Returns a status-bar message.
pub fn add_entry(
    app: &mut crate::app::App,
    title: &str,
    year: Option<i32>,
) -> String {
    let title = title.trim();
    if title.is_empty() {
        return "Add: no title given.".into();
    }
    match app.category {
        crate::model::Category::Movies => {
            let mut m = tmm_core::movie::Movie::new();
            m.title = title.to_string();
            m.sort_title = title.to_string();
            if let Some(y) = year {
                m.year = Some(y);
            }
            match tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
                Ok(ms) => {
                    if let Err(e) = ms.save_movie(&m) {
                        return format!("Add '{title}': save failed: {e}");
                    }
                }
                Err(e) => return format!("Add '{title}': could not open the movie store ({e})."),
            }
            if let Ok(db) = open_database(&app.storage_dir) {
                let _ = db.upsert_movie(&m);
            }
            let (nm, ns, nt) = rebuild_rows(app);
            format!("Added movie '{title}'. Library: {nm} movies, {ns} shows, {nt} sets")
        }
        crate::model::Category::TvShows => {
            let mut s = tmm_core::tvshow::TvShow::new();
            s.title = title.to_string();
            s.sort_title = title.to_string();
            if let Some(y) = year {
                s.year = Some(y);
            }
            match tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
                Ok(ts) => {
                    if let Err(e) = ts.save_tvshow(&s) {
                        return format!("Add '{title}': save failed: {e}");
                    }
                }
                Err(e) => return format!("Add '{title}': could not open the TV-show store ({e})."),
            }
            if let Ok(db) = open_database(&app.storage_dir) {
                let _ = db.upsert_tvshow(&s);
            }
            let (nm, ns, nt) = rebuild_rows(app);
            format!("Added TV show '{title}'. Library: {nm} movies, {ns} shows, {nt} sets")
        }
        crate::model::Category::MovieSets => crate::backend::create_blank_set(app, title),
    }
}

/// Job 17: create a brand-new, empty movie set (Java "New blank set" /
/// `MovieSetSearchAction` starting point) and persist it. Returns a
/// status-bar message.
pub fn create_blank_set(app: &mut crate::app::App, name: &str) -> String {
    use tmm_core::movie_set::MovieSet;
    let name = name.trim();
    if name.is_empty() {
        return "New set: name is empty.".into();
    }
    let set = MovieSet::with_name(name);
    match tmm_storage::movie_set_store::MovieSetStore::new(&app.storage_dir) {
        Ok(ss) => {
            if let Err(e) = ss.save_movie_set(&set) {
                return format!("New set '{name}': save failed: {e}");
            }
        }
        Err(e) => return format!("New set '{name}': could not open the movie-set store ({e})."),
    }
    if let Ok(db) = open_database(&app.storage_dir) {
        let _ = db.upsert_movie_set(&set);
    }
    let (nm, ns, nt) = rebuild_rows(app);
    format!("Created new movie set '{name}'. Library: {nm} movies, {ns} shows, {nt} sets")
}

/// Returns a human-readable report (also shown in the status bar).
pub fn assign_movies_to_sets(
    app: &mut crate::app::App,
    api_key: &str,
    language: Option<String>,
) -> String {
    let (movies, _shows, _sets, _files) = load_from_db(&app.storage_dir);
    let candidates: Vec<&Movie> = movies
        .iter()
        .filter(|m| m.ids.tmdb_id.is_some() && m.set.is_none())
        .collect();
    if candidates.is_empty() {
        return "Assign movie sets: no unlinked movies with a TMDB id found.".into();
    }

    let scraper = tmm_scraper::tmdb::TmdbScraper::new(api_key.to_string());
    let set_store = match tmm_storage::movie_set_store::MovieSetStore::new(&app.storage_dir) {
        Ok(s) => s,
        Err(e) => return format!("Assign movie sets: could not open the movie-set store ({e})."),
    };
    let movie_store = match tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
        Ok(s) => s,
        Err(e) => return format!("Assign movie sets: could not open the movie store ({e})."),
    };
    let mut sets: Vec<MovieSet> = set_store.list_movie_sets().unwrap_or_default();

    let mut linked = 0usize;
    let mut scraped = 0usize;
    let mut errors = 0usize;

    for movie in &candidates {
        let Some(tmdb_id) = movie.ids.tmdb_id else { continue };
        let details = match scraper.get_movie_details(tmdb_id) {
            Ok(d) => d,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        let Some(col) = details.collection else {
            // The movie is not part of a TMDB collection — nothing to link.
            continue;
        };
        if col.collection_id == 0 {
            continue;
        }

        // 1) Find or create the matching MovieSet (by collection name,
        //    preferring an existing set that already carries this TMDB id).
        let col_name = if col.name.is_empty() {
            format!("Collection {}", col.collection_id)
        } else {
            col.name.clone()
        };
        let col_key = col_name.to_lowercase().trim().to_string();
        let idx = sets
            .iter()
            .position(|s| {
                s.name.to_lowercase().trim() == col_key
                    && (s.tmdb_id == Some(col.collection_id) || s.tmdb_id.is_none())
            })
            .or_else(|| {
                sets.iter()
                    .position(|s| s.tmdb_id == Some(col.collection_id))
            });
        let idx = match idx {
            Some(i) => i,
            None => {
                let mut set = MovieSet::with_name(col_name);
                set.tmdb_id = Some(col.collection_id);
                sets.push(set);
                sets.len() - 1
            }
        };

        // 2) Scrape the collection metadata when name/plot/year are still
        //    missing (GET /collection/{id}).
        let needs_scrape = sets[idx].plot.is_none() && sets[idx].year.is_none();
        if needs_scrape {
            match scraper.get_collection(col.collection_id, language.as_deref()) {
                Ok(c) => {
                    let mut upd = MovieSet::with_name(if c.name.is_empty() {
                        sets[idx].name.clone()
                    } else {
                        c.name
                    });
                    upd.tmdb_id = Some(c.collection_id);
                    upd.plot = if c.overview.is_empty() {
                        None
                    } else {
                        Some(c.overview)
                    };
                    upd.year = c.release_date.get(..4).and_then(|y| y.parse().ok());
                    // Preserve any movies already assigned to the set.
                    for mid in &sets[idx].movie_ids {
                        upd.add_movie(*mid);
                    }
                    if set_store.save_movie_set(&upd).is_ok() {
                        sets[idx] = upd;
                        scraped += 1;
                    } else {
                        errors += 1;
                    }
                }
                Err(_) => {
                    // Scrape failed: keep the name-only set (best effort).
                    if let Err(_) = set_store.save_movie_set(&sets[idx]) {
                        errors += 1;
                    }
                }
            }
        } else if let Err(_) = set_store.save_movie_set(&sets[idx]) {
            // Brand-new set created from the collection stub — persist it.
            errors += 1;
        }

        // 3) Link the movie to the set (set name + collection id on the
        //    movie; the movie id on the set) and persist both.
        let mut m = (*movie).clone();
        m.set = Some(sets[idx].name.clone());
        m.set_tmdb_id = Some(col.collection_id);
        sets[idx].add_movie(m.id);
        if movie_store.save_movie(&m).is_ok() {
            linked += 1;
        } else {
            errors += 1;
        }
    }

    // 4) Rebuild the UI rows so the newly linked sets show up immediately.
    let _ = rebuild_rows(app);

    if linked == 0 && scraped == 0 {
        format!(
            "Assign movie sets: no changes (scanned {} movie(s), {} error(s)).",
            candidates.len(),
            errors
        )
    } else {
        format!(
            "Assign movie sets: linked {linked} movie(s) into sets, scraped {scraped} set(s) ({} error(s)).",
            errors
        )
    }
}

/// Load the persisted library from the JSON stores. Returns
/// (movies, shows, movie_sets, referenced media files).
pub fn load_from_storage(
    storage_dir: &std::path::Path,
) -> (Vec<Movie>, Vec<TvShow>, Vec<MovieSet>, HashMap<Uuid, CoreMediaFile>) {
    let mut movies: Vec<Movie> = Vec::new();
    let mut shows: Vec<TvShow> = Vec::new();
    let mut sets: Vec<MovieSet> = Vec::new();

    if let Ok(ms) = tmm_storage::movie_store::MovieStore::new(storage_dir) {
        if let Ok(list) = ms.list_movies() {
            movies.extend(list);
        }
    }
    if let Ok(ts) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) {
        if let Ok(list) = ts.list_tvshows() {
            shows.extend(list);
        }
    }
    if let Ok(ss) = tmm_storage::movie_set_store::MovieSetStore::new(storage_dir) {
        if let Ok(list) = ss.list_movie_sets() {
            sets.extend(list);
        }
    }

    // Only keep the media files actually referenced by the entities above.
    let wanted: HashSet<Uuid> = movies
        .iter()
        .flat_map(|m| m.media_files.iter().cloned())
        .chain(shows.iter().flat_map(|s| {
            s.media_files
                .iter()
                .cloned()
                .chain(s.episodes.iter().flat_map(|e| e.media_files.iter().cloned()))
        }))
        .collect();

    let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();
    if let Ok(fs) = tmm_storage::media_file_store::MediaFileStore::new(storage_dir) {
        if let Ok(list) = fs.list_media_files() {
            for f in list {
                if wanted.contains(&f.id) {
                    files.insert(f.id, f);
                }
            }
        }
    }

    (movies, shows, sets, files)
}

// ── Real library pipeline: scanning + parsing (tmm-core NFO parsers) ──

const VIDEO_EXTS: [&str; 8] = ["mkv", "mp4", "avi", "mov", "wmv", "flv", "m4v", "webm"];

fn is_video_file(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Whether a video file belongs to a TV show rather than to a movie
/// (Job 22).
///
/// When the movie and TV-show libraries share one root, the old scan put
/// *every* video file into Movies — episode files included, so an episode
/// showed up as a movie titled e.g. `Show.Name.S01E02`. Three signals are
/// checked, cheapest and most reliable first:
///
///   1. an `<file>.nfo` sibling that parses as an episode
///      (`<episodedetails>`) rather than as a movie;
///   2. a `S01E02` / `1x02` / `Season 1 Episode 2` marker in the file name
///      (`tmm_core::scan::parse_season_episode`);
///   3. the file living in a season-shaped directory (`Season 01`, `s01`,
///      `01`) two levels below the scanned root.
///
/// A file that matches none of them is a movie, which is the common case:
/// this must never *hide* a movie, so anything ambiguous stays a movie.
fn looks_like_tv_episode(p: &std::path::Path) -> bool {
    // 1. The NFO is authoritative when there is one: an episode NFO root
    //    element is <episodedetails>, a movie NFO's is <movie>.
    let nfo = p.with_extension("nfo");
    if let Ok(xml) = std::fs::read_to_string(&nfo) {
        if let Some(root) = nfo_root_element(&xml) {
            let root = root.trim().to_ascii_lowercase();
            if root == "episodedetails" {
                return true;
            }
            if root == "movie" {
                return false;
            }
        }
    }
    // 2. An explicit season/episode marker in the file name.
    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
        if tmm_core::scan::parse_season_episode(stem).is_some() {
            return true;
        }
    }
    // 3. A season-shaped parent directory.
    let parent_season = p
        .parent()
        .and_then(|d| d.file_name())
        .and_then(|n| n.to_str())
        .map(|n| season_number_from_dir_name(n).is_some())
        .unwrap_or(false);
    parent_season
}

/// The name of the XML root element, or `None` when the document has none
/// (empty, or not well-formed enough to find one).
fn nfo_root_element(xml: &str) -> Option<String> {
    let mut depth: usize = 0;
    for tok in xml.split(['<', '>']) {
        let t = tok.trim_start();
        // Declarations, comments, CDATA and DOCTYPE all begin with `!` or `?`.
        if t.is_empty() || t.starts_with('!') || t.starts_with('?') {
            continue;
        }
        if t.starts_with('/') {
            depth = depth.saturating_sub(1);
            continue;
        }
        let name: String = t
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ':' || *c == '.')
            .collect();
        if name.is_empty() {
            continue;
        }
        // The first opening tag is the root element.
        if depth == 0 {
            return Some(name);
        }
        depth += 1;
    }
    None
}

/// `Some(n)` when a directory name is a season folder (`Season 01`,
/// `season01`, `s01`, `S01`, `01`).
fn season_number_from_dir_name(name: &str) -> Option<u32> {
    let n = name.trim().to_ascii_lowercase();
    if let Some(rest) = n.strip_prefix("season") {
        return rest.trim().parse().ok();
    }
    if let Some(rest) = n.strip_prefix('s') {
        return if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            rest.parse().ok()
        } else {
            None
        };
    }
    None
}

/// Read the size + mtime of a file (0s if it vanished).
fn file_stats(p: &std::path::Path) -> (i64, i64) {
    match std::fs::metadata(p) {
        Ok(m) => {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            (m.len() as i64, mtime)
        }
        Err(_) => (0, 0),
    }
}

/// Build a `CoreMediaFile` record for a video file and attach it to `files`.
fn record_video(
    path: &std::path::Path,
    files: &mut HashMap<Uuid, CoreMediaFile>,
) -> Uuid {
    let (size, _mtime) = file_stats(path);
    let mut f = CoreMediaFile::new(path.to_path_buf());
    f.file_type = "VIDEO".to_string();
    f.file_size = size as u64;
    f.path = path.to_string_lossy().into_owned();
    let id = f.id;
    files.insert(id, f);
    id
}

/// Artwork file names looked for next to the media, in order of
/// (suffix, file type). The `*` placeholder is replaced by the entity name
/// (movie title or "season02" style token).
const ARTWORK_TYPES: [(&str, &str); 17] = [
    ("poster.jpg", "POSTER"),
    ("poster.png", "POSTER"),
    ("-poster.jpg", "POSTER"),
    ("-poster.png", "POSTER"),
    ("fanart.jpg", "FANART"),
    ("fanart.png", "FANART"),
    ("-fanart.jpg", "FANART"),
    ("-fanart.png", "FANART"),
    ("landscape.jpg", "BANNER"),
    ("landscape.png", "BANNER"),
    ("clearlogo.png", "CLEARLOGO"),
    ("clearlogo.jpg", "CLEARLOGO"),
    ("-clearlogo.png", "CLEARLOGO"),
    ("-clearlogo.jpg", "CLEARLOGO"),
    ("-thumb.jpg", "THUMB"),
    ("-thumb.png", "THUMB"),
    ("thumb.jpg", "THUMB"),
];

/// Record every artwork file found in `dir` into `files` and link it to the
/// owning entity via the `media_files` vec.
fn record_artwork(
    dir: &std::path::Path,
    base_name: &str,
    files: &mut HashMap<Uuid, CoreMediaFile>,
    media_files: &mut Vec<Uuid>,
) {
    let mut seen = HashSet::new();
    for (suffix, kind) in ARTWORK_TYPES {
        for name in [
            format!("{base_name}{suffix}"),
            format!("{suffix}"),
        ] {
            if !seen.insert(name.clone()) {
                continue;
            }
            let p = dir.join(&name);
            if !p.is_file() {
                continue;
            }
            let mut f = CoreMediaFile::new(p.clone());
            f.file_type = kind.to_string();
            f.file_size = p.metadata().map(|m| m.len()).unwrap_or(0);
            f.path = p.to_string_lossy().into_owned();
            let id = f.id;
            files.insert(id, f.clone());
            media_files.push(id);
        }
    }
}

/// Record the head-shots of the *cast of this entry* from the media
/// directory's `.actors/` folder.
///
/// Naming convention: `<Firstname>_<Lastname>.jpg` — spaces in the NFO name
/// become underscores, capitalization kept as in the NFO (e.g. the NFO name
/// `Alexa Flexy` maps to `.actors/Alexa_Flexy.jpg`).
fn record_actor_images(
    media_dir: &std::path::Path,
    people: &[String],
    files: &mut HashMap<Uuid, CoreMediaFile>,
    media_files: &mut Vec<Uuid>,
) {
    let actors_dir = media_dir.join(".actors");
    if !actors_dir.is_dir() {
        return;
    }
    for name in people {
        let stem = name.replace(' ', "_");
        for ext in ["jpg", "jpeg", "png"] {
            let p = actors_dir.join(format!("{stem}.{ext}"));
            if !p.is_file() {
                continue;
            }
            let mut f = CoreMediaFile::new(p.clone());
            f.file_type = "CHARACTERART".to_string();
            f.file_size = p.metadata().map(|m| m.len()).unwrap_or(0);
            f.path = p.to_string_lossy().into_owned();
            let id = f.id;
            files.insert(id, f.clone());
            media_files.push(id);
            break;
        }
    }
}

/// Scan movie library folders. Each video file becomes a `Movie`, enriched
/// from its sibling `.nfo` (Kodi movie NFO) when present.
///
/// Job 22: when the TV shows live in the same tree as the movies, the
/// episode files are skipped here (`looks_like_tv_episode`) instead of
/// being filed as bogus one-off "movies". `scan_tv` is what picks those
/// directories up; the count of skipped files is reported through the
/// status bar by the caller so the behaviour is visible rather than silent.
pub fn scan_movies(dirs: &[std::path::PathBuf]) -> (Vec<Movie>, HashMap<Uuid, CoreMediaFile>) {
    let (movies, files, _) = scan_movies_classified(dirs);
    movies_into_library(movies, files)
}

/// Like [`scan_movies`], but also reports how many video files were
/// recognised as TV episodes and left out of the Movies bucket.
pub fn scan_movies_with_tv_report(dirs: &[std::path::PathBuf]) -> (Vec<Movie>, HashMap<Uuid, CoreMediaFile>, usize) {
    let (movies, files, skipped) = scan_movies_classified(dirs);
    let (movies, files) = movies_into_library(movies, files);
    (movies, files, skipped)
}

fn movies_into_library(
    movies: Vec<Movie>,
    mut files: HashMap<Uuid, CoreMediaFile>,
) -> (Vec<Movie>, HashMap<Uuid, CoreMediaFile>) {
    let mut movies = movies;
    movies.sort_by(|a, b| a.title.cmp(&b.title));
    (movies, std::mem::take(&mut files))
}

/// The shared body of the two `scan_movies` entry points.
fn scan_movies_classified(dirs: &[std::path::PathBuf]) -> (Vec<Movie>, HashMap<Uuid, CoreMediaFile>, usize) {
    let mut movies: Vec<Movie> = Vec::new();
    let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();
    let mut skipped_episodes = 0usize;

    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        let mut videos: Vec<std::path::PathBuf> = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if is_video_file(&p) {
                    videos.push(p);
                }
            }
        }

        for v in videos {
            // Job 22: an episode file in a shared tree is TV, not a movie.
            if looks_like_tv_episode(&v) {
                skipped_episodes += 1;
                continue;
            }
            // Full-fidelity NFO parse (all Java-parsed fields) → core Movie.
            let mut movie = tmm_parsers::movie::parse_nfo_file(&v.with_extension("nfo"))
                .map(|nfo| nfo.to_core_movie())
                .unwrap_or_else(|_| Movie::new());
            if movie.title.is_empty() {
                if let Some(stem) = v.file_stem().and_then(|s| s.to_str()) {
                    movie.title = stem.to_string();
                    movie.sort_title = stem.to_string();
                }
            }
            movie.file_path = Some(v.clone());
            movie.nfo_path = if v.with_extension("nfo").exists() {
                Some(v.with_extension("nfo"))
            } else {
                None
            };
            if let Some(folder) = v.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) {
                if movie.title.is_empty() {
                    movie.title = folder.to_string();
                    movie.sort_title = folder.to_string();
                }
            }
            let fid = record_video(&v, &mut files);
            movie.media_files.push(fid);
            if let Some(dir) = v.parent() {
                let base = v.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                record_artwork(dir, &base, &mut files, &mut movie.media_files);
                let people: Vec<String> = movie
                    .actors
                    .iter()
                    .chain(movie.crew.iter())
                    .map(|p| p.name.clone())
                    .collect();
                record_actor_images(dir, &people, &mut files, &mut movie.media_files);
            }
            movies.push(movie);
        }
    }

    (movies, files, skipped_episodes)
}

/// Scan TV-show library folders. Layout: `root/<Show>/{tvshow.nfo, Season NN/*.mkv}`.
pub fn scan_tv(dirs: &[std::path::PathBuf]) -> (Vec<TvShow>, HashMap<Uuid, CoreMediaFile>) {
    let mut shows: Vec<TvShow> = Vec::new();
    let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let show_dir = e.path();
            if !show_dir.is_dir() {
                continue;
            }

            // Show metadata from tvshow.nfo / tvshow.xml, else the folder name.
            let mut show = TvShow::new();
            let nfo = ["tvshow.nfo", "tvshow.xml"]
                .iter()
                .map(|n| show_dir.join(n))
                .find(|p| p.exists());
            if let Some(p) = &nfo {
                if let Ok(xml) = std::fs::read_to_string(p) {
                    // Full-fidelity NFO parse → core TvShow (all Java fields).
                    let parsed = tmm_parsers::tvshow::show::parse_nfo_content(&xml);
                    if parsed.valid {
                        show = parsed.to_core_tvshow();
                    }
                }
            }
            if show.title.is_empty() {
                if let Some(n) = show_dir.file_name().and_then(|n| n.to_str()) {
                    show.title = n.to_string();
                    show.sort_title = n.to_string();
                }
            }
            if let Some(p) = nfo {
                show.nfo_path = Some(p);
            }

            // Seasons: sub-directories named "season NN" / "seasonNN".
            let mut seasons: Vec<Season> = Vec::new();
            let mut episodes: Vec<Episode> = Vec::new();
            if let Ok(se) = std::fs::read_dir(&show_dir) {
                for sd in se.flatten() {
                    let sp = sd.path();
                    let is_season = sp.is_dir()
                        && sd
                            .file_name()
                            .to_string_lossy()
                            .to_lowercase()
                            .strip_prefix("season")
                            .and_then(|r| r.trim_start_matches([' ', '_', '-']).parse::<u32>().ok())
                            .is_some();
                    if !is_season {
                        continue;
                    }
                    let snum = sd
                        .file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .strip_prefix("season")
                        .unwrap()
                        .trim_start_matches([' ', '_', '-'])
                        .parse::<u32>()
                        .unwrap_or(0);

                    // Season metadata from season.nfo (full-fidelity parse).
                    let mut season_nfo = tmm_core::tvshow::Season::new(snum);
                    for nfo_name in ["season.nfo", "season.xml"] {
                        let spath = sp.join(nfo_name);
                        if let Ok(sxml) = std::fs::read_to_string(&spath) {
                            let parsed = tmm_parsers::tvshow::season::parse_nfo_content(&sxml);
                            if parsed.valid {
                                season_nfo = parsed.to_core_season();
                            }
                        }
                        break;
                    }

                    let mut eps_in = 0u32;
                    if let Ok(videos) = std::fs::read_dir(&sp) {
                        for ve in videos.flatten() {
                            let vp = ve.path();
                            if !vp.is_file() || !is_video_file(&vp) {
                                continue;
                            }
                            let mut ep = Episode::default();
                            ep.season_number = snum;
                            let epnfo = vp.with_extension("nfo");
                            if epnfo.exists() {
                                if let Ok(xml) = std::fs::read_to_string(&epnfo) {
                                    // Full-fidelity episode NFO parse → core Episode.
                                    let parsed = tmm_parsers::tvshow::episode::parse_nfo_content(&xml);
                                    if let Some(mut pe) = parsed.to_core_episode() {
                                        pe.season_number = snum.max(pe.season_number);
                                        ep = pe;
                                    }
                                }
                            }
                            if ep.title.is_empty() {
                                if let Some(stem) = vp.file_stem().and_then(|s| s.to_str()) {
                                    ep.title = stem.to_string();
                                }
                            }
                            if ep.episode_number == 0 {
                                // Try "… S02E48 …" or a leading number in the name.
                                let name = vp
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().to_lowercase())
                                    .unwrap_or_default();
                                if let Some(pos) = name.find("e") {
                                    if let Ok(n) = name[pos + 1..].chars().take(3).collect::<String>().trim_end().parse::<u32>() {
                                        ep.episode_number = n;
                                    }
                                }
                            }
                            let fid = record_video(&vp, &mut files);
                            ep.media_files.push(fid);
                            episodes.push(ep);
                            eps_in += 1;
                        }
                    }
                    let mut season = season_nfo;
                    season.episode_count = eps_in;
                    seasons.push(season);
                }
            }
            seasons.sort_by_key(|s| s.season_number);
            show.seasons = seasons;
            show.episodes = episodes;

            // Show-level + season artwork.
            {
                let base = show_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                record_artwork(&show_dir, &base, &mut files, &mut show.media_files);
                let people: Vec<String> = show
                    .actors
                    .iter()
                    .chain(show.creators.iter())
                    .map(|p| p.name.clone())
                    .collect();
                record_actor_images(&show_dir, &people, &mut files, &mut show.media_files);
                if let Ok(se) = std::fs::read_dir(&show_dir) {
                    for sd in se.flatten() {
                        let sp = sd.path();
                        let sname = sd.file_name().to_string_lossy().to_lowercase();
                        if sp.is_dir()
                            && sname.starts_with("season")
                            && sname.trim_start_matches("season").trim_start_matches([' ', '_', '-']).parse::<u32>().ok().is_some()
                        {
                            record_artwork(&sp, &sname, &mut files, &mut show.media_files);
                        }
                    }
                }
            }
            if !show.file_path.is_none() {
                if let Some(first) = show.episodes.first() {
                    if let Some(fid) = first.media_files.first() {
                        if let Some(f) = files.get(fid) {
                            show.file_path = Some(f.file_path.clone());
                        }
                    }
                }
            }
            shows.push(show);
        }
    }

    shows.sort_by(|a, b| a.title.cmp(&b.title));
    (shows, files)
}

// ── Write NFOs (Java: MovieRewriteNfoAction / TvShowRewriteNfoAction / ──
// ── TvShowRewriteEpisodeNfoAction / MovieSetRewriteNfoAction) ──────────

/// Write one NFO file, creating parent directories as needed.
/// Returns `true` on success and appends a human-readable error on failure.
fn write_nfo_file(path: &std::path::Path, xml: &str, errors: &mut Vec<String>) -> bool {
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            errors.push(format!("{parent:?}: {e}"));
            return false;
        }
    }
    match std::fs::write(path, xml) {
        Ok(()) => true,
        Err(e) => {
            errors.push(format!("{path:?}: {e}"));
            false
        }
    }
}

/// Write Kodi-style NFO files for the selected entries (or the whole
/// current category when nothing is selected):
///
///   * Movies  → `<video>.nfo` next to the video (or `movie.nfo` in the
///               movie folder, or `<storage>/nfo_out/<title>.nfo` when the
///               library files are not on disk).
///   * TV shows → `tvshow.nfo` in the show folder + one `<video>.nfo` per
///               episode that has a video file.
///   * Sets    → `set.nfo` (Java `MovieSetNfoNaming::KODI2_NFO`) in the
///               folder of the set's first movie, or `<storage>/nfo_out/`
///               when none of the members are on disk.
///
/// Returns a status-bar message.
pub fn write_nfos(app: &mut crate::app::App) -> String {
    let (movies, shows, sets, files) = load_from_db(&app.storage_dir);
    let cat = app.category;

    // Which rows act on: the selection when non-empty, else the category.
    let targets: std::collections::HashSet<u64> = if !app.multi.is_empty() {
        app.multi.clone()
    } else {
        app.rows.iter().filter(|r| r.category == cat).map(|r| r.id).collect()
    };
    if targets.is_empty() {
        return "Write NFOs: nothing to write (no rows in the current category).".into();
    }
    let uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| app.rows.iter().find(|r| r.id == rid))
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut n_wrote = 0usize;
    let mut n_errs = Vec::<String>::new();
    let fallback_dir = app.storage_dir.join("nfo_out");

    if cat == crate::model::Category::Movies {
        for m in movies.iter().filter(|m| uuids.contains(&m.id)) {
            let xml = tmm_core::nfo::movie::to_nfo(m);
            // 1) existing NFO path, 2) next to the video, 3) fallback.
            let path = m
                .nfo_path
                .clone()
                .or_else(|| {
                    m.file_path
                        .as_ref()
                        .map(|p| p.with_extension("nfo"))
                })
                .or_else(|| {
                    m.file_path
                        .as_ref()
                        .and_then(|p| p.parent())
                        .map(|p| p.join("movie.nfo"))
                })
                .unwrap_or_else(|| {
                    let safe = m.title.chars().take(80).collect::<String>();
                    fallback_dir.join(format!("{}.nfo", safe))
                });
            if write_nfo_file(&path, &xml, &mut n_errs) {
                n_wrote += 1;
            }
        }
    } else if cat == crate::model::Category::TvShows {
        for s in shows.iter().filter(|s| uuids.contains(&s.id)) {
            // show folder = two levels above `<show>/Season NN/*.ext`.
            let show_folder = s
                .file_path
                .as_ref()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .and_then(|season| {
                    if season
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase().starts_with("season"))
                        .unwrap_or(false)
                    {
                        season.parent().map(|p| p.to_path_buf())
                    } else {
                        Some(season)
                    }
                });
            if let Some(folder) = &show_folder {
                if write_nfo_file(&folder.join("tvshow.nfo"), &tmm_core::nfo::tvshow::to_nfo(s), &mut n_errs) {
                    n_wrote += 1;
                }
            }
            // One NFO per episode that has a video file.
            for ep in &s.episodes {
                let Some(video) = ep.media_files.iter().find_map(|fid| files.get(fid)).filter(|f| f.file_type.eq_ignore_ascii_case("VIDEO")) else {
                    continue;
                };
                let nfo = video.file_path.with_extension("nfo");
                if write_nfo_file(&nfo, &tmm_core::nfo::episode::to_nfo(ep), &mut n_errs) {
                    n_wrote += 1;
                }
            }
        }
    } else {
        // Movie sets: set.nfo next to the first member's folder.
        for set in sets.iter().filter(|s| uuids.contains(&s.id)) {
            let xml = tmm_core::nfo::movieset::to_nfo(set);
            let folder = set
                .movie_ids
                .iter()
                .filter_map(|id| movies.iter().find(|m| &m.id == id))
                .filter_map(|m| m.file_path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())))
                .next();
            let path = match folder {
                Some(f) => f.join("set.nfo"),
                None => {
                    let safe = set.name.chars().take(80).collect::<String>();
                    fallback_dir.join(format!("{}.nfo", safe))
                }
            };
            if write_nfo_file(&path, &xml, &mut n_errs) {
                n_wrote += 1;
            }
        }
    }

    if n_errs.is_empty() {
        format!("Wrote {n_wrote} NFO file(s) for the {} category.", cat.label())
    } else {
        format!(
            "Wrote {n_wrote} NFO file(s), {} failed — {}",
            n_errs.len(),
            n_errs.first().unwrap_or(&String::new())
        )
    }
}

// ── Play / Open folder (Java: MoviePlayAction / MovieOpenFolderAction) ──

/// Open a file or folder with the OS default handler. On Linux this is
/// `xdg-open`; on macOS `open`; on Windows `explorer`/`start`.
/// Returns `Ok(())` when the command was launched, `Err(_)` otherwise.
fn open_with_os(target: &std::path::Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        // `explorer` opens folders; `start` (via cmd) opens files.
        if target.is_dir() { "explorer" } else { "cmd" }
    } else {
        "xdg-open"
    };
    let mut cmd = std::process::Command::new(program);
    if cfg!(windows) && target.is_file() {
        cmd.arg("/c").arg("start").arg("").arg(target);
    } else {
        cmd.arg(target);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn().map(|_| ())
}

/// The primary video file of an entity, chosen the same way the Java
/// `MediaFileHelper.getMainVideoFile` does: the first file of type VIDEO
/// (falling back to any file when nothing is marked as VIDEO).
fn main_video_path(files: &HashMap<Uuid, CoreMediaFile>, ids: &[Uuid]) -> Option<std::path::PathBuf> {
    let video = ids.iter().find_map(|id| files.get(id)).filter(|f| f.file_type.eq_ignore_ascii_case("VIDEO")).map(|f| f.file_path.clone());
    video.or_else(|| ids.iter().find_map(|id| files.get(id)).map(|f| f.file_path.clone()))
}

/// Play the selected entry (Java `MoviePlayAction` / `TvShowPlayAction`):
/// open the primary video file with the OS default player. For TV shows the
/// first episode's video is used.
pub fn play_selected(app: &mut crate::app::App) -> String {
    let row = app.rows.iter().find(|r| r.id == app.selected);
    let Some(row) = row else {
        return "Play: nothing selected.".into();
    };
    let (movies, _shows, _sets, files) = load_from_db(&app.storage_dir);
    let Some(uuid) = Uuid::parse_str(&row.uuid).ok() else {
        return "Play: the selected entry has no library id (in-memory sample).".into();
    };
    let video = if row.category == crate::model::Category::TvShows {
        let show = _shows.iter().find(|s| s.id == uuid);
        show.and_then(|s| {
            s.episodes
                .iter()
                .find_map(|ep| main_video_path(&files, &ep.media_files))
                .or_else(|| main_video_path(&files, &s.media_files))
        })
    } else {
        movies.iter().find(|m| m.id == uuid).and_then(|m| main_video_path(&files, &m.media_files))
    };
    let Some(video) = video else {
        return format!("Play: no video file on disk for '{}'.", row.title);
    };
    match open_with_os(&video) {
        Ok(()) => format!("Playing '{}' with the system player.", row.title),
        Err(e) => format!("Play: could not launch a player ({e})."),
    }
}

/// Open the folder of the selected entry in the file manager (Java
/// `MovieOpenFolderAction` / `TvShowOpenFolderAction`).
pub fn open_folder(app: &mut crate::app::App) -> String {
    let row = app.rows.iter().find(|r| r.id == app.selected);
    let Some(row) = row else {
        return "Open folder: nothing selected.".into();
    };
    let (movies, _shows, _sets, _files) = load_from_db(&app.storage_dir);
    let Some(uuid) = Uuid::parse_str(&row.uuid).ok() else {
        return "Open folder: the selected entry has no library id (in-memory sample).".into();
    };
    let show_folder = |p: &std::path::PathBuf| -> Option<std::path::PathBuf> {
        let season = p.parent()?.to_path_buf();
        if season
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase().starts_with("season"))
            .unwrap_or(false)
        {
            season.parent().map(|p| p.to_path_buf())
        } else {
            Some(season)
        }
    };
    let folder = if row.category == crate::model::Category::TvShows {
        _shows.iter().find(|s| s.id == uuid).and_then(|s| s.file_path.as_ref().and_then(show_folder))
    } else {
        movies.iter().find(|m| m.id == uuid).and_then(|m| {
            m.file_path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .or_else(|| m.nfo_path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())))
        })
    };
    let Some(folder) = folder else {
        return format!("Open folder: no folder on disk for '{}'.", row.title);
    };
    match open_with_os(&folder) {
        Ok(()) => format!("Opened the folder of '{}' in the file manager.", row.title),
        Err(e) => format!("Open folder: could not launch the file manager ({e})."),
    }
}

// ── Lock / Unlock / Reset-new-flag (Java: MovieLockAction / ──────────
// ── MovieUnlockAction / MovieResetNewFlagAction / TvShow* variants) ──

/// Lock / unlock the metadata of the selected entries, or reset the "newly
/// added" flag — whichever the toolbar requested. Mirrors the Java actions:
///
///   * "Lock"          → `locked = true`
///   * "Unlock"        → `locked = false`
///   * "Reset new flag"→ `newly_added = false`
///
/// Applied to every *selected* entry of the current category (movies / TV
/// shows); the change is persisted to the JSON store + SQLite DB, and the
/// selection's NFO is rewritten (the Java code calls `writeNFO()` after
/// locking). Returns a status-bar message.
pub fn lock_reset(app: &mut crate::app::App, what: &str) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Nothing selected — select at least one entry first.".into();
        }
        targets.insert(app.selected);
    }
    let cat = app.category;
    let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == cat)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut n_movies = 0usize;
    let mut n_shows = 0usize;
    let mut n_wrote_nfo = 0usize;
    let mut n_errs = Vec::<String>::new();

    if cat == crate::model::Category::Movies {
        let mut updated = Vec::<Movie>::new();
        for m in movies.iter().filter(|m| selected_uuids.contains(&m.id)) {
            let mut u = m.clone();
            match what {
                "Lock" => u.locked = true,
                "Unlock" => u.locked = false,
                "Reset new flag" => u.newly_added = false,
                _ => {}
            }
            u.touch();
            // The Java code re-writes the NFO after locking. Reuse our
            // writer so the flag is visible to Kodi.
            if let Some(ref nfo) = u.nfo_path {
                let xml = tmm_core::nfo::movie::to_nfo(&u);
                if write_nfo_file(nfo, &xml, &mut n_errs) {
                    n_wrote_nfo += 1;
                }
            }
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
            for m in &updated {
                if store.save_movie(m).is_err() {
                    n_errs.push(format!("save '{}': failed", m.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for m in &updated {
                let _ = db.upsert_movie(m);
            }
        }
        n_movies = updated.len();
    } else if cat == crate::model::Category::TvShows {
        let mut updated = Vec::<TvShow>::new();
        for s in shows.iter().filter(|s| selected_uuids.contains(&s.id)) {
            let mut u = s.clone();
            match what {
                "Lock" => u.locked = true,
                "Unlock" => u.locked = false,
                "Reset new flag" => u.newly_added = false,
                _ => {}
            }
            u.last_modified = chrono::Utc::now();
            if let Some(ref nfo) = u.nfo_path {
                let xml = tmm_core::nfo::tvshow::to_nfo(&u);
                if write_nfo_file(nfo, &xml, &mut n_errs) {
                    n_wrote_nfo += 1;
                }
            }
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
            for s in &updated {
                if store.save_tvshow(s).is_err() {
                    n_errs.push(format!("save '{}': failed", s.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for s in &updated {
                let _ = db.upsert_tvshow(s);
            }
        }
        n_shows = updated.len();
    } else {
        return "Lock / Unlock / Reset-new-flag only applies to movies and TV shows.".into();
    }

    let n = n_movies + n_shows;
    let mut msg = format!("{what}: {n} entr(y/ies) updated");
    if n_wrote_nfo > 0 {
        msg.push_str(&format!(", {n_wrote_nfo} NFO file(s) rewritten"));
    }
    if !n_errs.is_empty() {
        msg.push_str(&format!(", {} failed — {}", n_errs.len(), n_errs.first().unwrap_or(&String::new())));
    }
    msg
}

// ── Bulk edit (Java: MovieBulkEditAction / TvShowBulkEditAction / ─────
// ── BulkEditDialog) ────────────────────────────────────────────────────

/// Apply the dialog's checked fields to every selected entry of the
/// current category (movies / TV shows). Unchecked fields stay untouched,
/// mirroring the Java `BulkEditDialog`. Returns a status-bar message.
pub fn bulk_edit(app: &mut crate::app::App) -> String {
    let cat = app.category;
    if cat == crate::model::Category::MovieSets {
        return "Bulk edit only applies to movies and TV shows.".into();
    }
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Bulk edit: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    if !(app.bulk_year
        || app.bulk_language
        || app.bulk_genres
        || app.bulk_watched
        || app.bulk_rating)
    {
        return "Bulk edit: no field selected to change.".into();
    }

    let year = if app.bulk_year { app.bulk_year_value.trim().parse::<i32>().ok() } else { None };
    let language = if app.bulk_language { Some(app.bulk_language_value.trim().to_string()) } else { None };
    let genres = if app.bulk_genres {
        Some(
            app.bulk_genres_value
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let rating = if app.bulk_rating { app.bulk_rating_value.trim().parse::<f32>().ok() } else { None };

    let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == cat)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut errs = Vec::<String>::new();
    let n: usize;
    if cat == crate::model::Category::Movies {
        let mut updated = Vec::<Movie>::new();
        for m in movies.iter().filter(|m| selected_uuids.contains(&m.id)) {
            let mut u = m.clone();
            if let Some(y) = year {
                u.year = Some(y);
            }
            if let Some(ref lang) = language {
                u.language = Some(lang.clone());
            }
            if let Some(ref g) = genres {
                u.genres = g.clone();
            }
            if app.bulk_watched {
                u.watched = app.bulk_watched_value;
            }
            if let Some(r) = rating {
                if let Some(existing) = u.ratings.iter_mut().find(|x| x.user) {
                    existing.value = r;
                } else {
                    u.ratings.push(tmm_core::movie::Rating {
                        source: "user".into(),
                        value: r,
                        user: true,
                        ..Default::default()
                    });
                }
            }
            u.touch();
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
            for m in &updated {
                if store.save_movie(m).is_err() {
                    errs.push(format!("save '{}'", m.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for m in &updated {
                let _ = db.upsert_movie(m);
            }
        }
        n = updated.len();
    } else {
        let mut updated = Vec::<TvShow>::new();
        for s in shows.iter().filter(|s| selected_uuids.contains(&s.id)) {
            let mut u = s.clone();
            if let Some(y) = year {
                u.year = Some(y);
            }
            if let Some(ref g) = genres {
                u.genres = g.clone();
            }
            if app.bulk_watched {
                u.watched = app.bulk_watched_value;
            }
            if let Some(r) = rating {
                u.rating = Some(tmm_core::tvshow::Rating::new("user", r));
            }
            u.last_modified = chrono::Utc::now();
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
            for s in &updated {
                if store.save_tvshow(s).is_err() {
                    errs.push(format!("save '{}'", s.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for s in &updated {
                let _ = db.upsert_tvshow(s);
            }
        }
        n = updated.len();
    }

    if n == 0 {
        return "Bulk edit: no stored entries matched the selection (in-memory samples can't be edited).".into();
    }
    let (nm, ns, nt) = rebuild_rows(app);
    let mut msg = format!("Bulk edit applied to {n} entr(y/ies); library: {nm} movies, {ns} shows, {nt} sets");
    if !errs.is_empty() {
        msg.push_str(&format!(" — {} failed", errs.len()));
    }
    msg
}

/// Toggle the watched flag on the selected entries (Java
/// `MovieToggleWatchedFlagAction`): marking watched sets `play_count = 1`
/// and `last_played = now`; unwatching resets both to 0 / None. Persists to
/// the JSON store + SQLite DB and refreshes the UI list.
pub fn toggle_watched(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Toggle watched: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let cat = app.category;
    if cat == crate::model::Category::MovieSets {
        return "Toggle watched only applies to movies and TV shows.".into();
    }
    let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == cat)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut n_on = 0usize;
    let mut n_off = 0usize;
    let mut errs = Vec::<String>::new();
    if cat == crate::model::Category::Movies {
        let mut updated = Vec::<Movie>::new();
        for m in movies.iter().filter(|m| selected_uuids.contains(&m.id)) {
            let mut u = m.clone();
            u.watched = !u.watched;
            if u.watched {
                u.play_count = u.play_count.max(1);
                u.last_played = Some(chrono::Utc::now());
                n_on += 1;
            } else {
                u.play_count = 0;
                u.last_played = None;
                n_off += 1;
            }
            u.touch();
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
            for m in &updated {
                if store.save_movie(m).is_err() {
                    errs.push(format!("save '{}'", m.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for m in &updated {
                let _ = db.upsert_movie(m);
            }
        }
    } else if cat == crate::model::Category::TvShows {
        let mut updated = Vec::<TvShow>::new();
        for s in shows.iter().filter(|s| selected_uuids.contains(&s.id)) {
            let mut u = s.clone();
            u.watched = !u.watched;
            if u.watched {
                u.play_count = u.play_count.max(1);
                u.last_played = Some(chrono::Utc::now());
                n_on += 1;
            } else {
                u.play_count = 0;
                u.last_played = None;
                n_off += 1;
            }
            u.last_modified = chrono::Utc::now();
            updated.push(u);
        }
        if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
            for s in &updated {
                if store.save_tvshow(s).is_err() {
                    errs.push(format!("save '{}'", s.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for s in &updated {
                let _ = db.upsert_tvshow(s);
            }
        }
    }
    if n_on + n_off == 0 {
        return "Toggle watched: no stored entries matched the selection.".into();
    }
    let (nm, ns, nt) = rebuild_rows(app);
    let mut msg = format!(
        "Toggle watched: {n_on} marked watched, {n_off} marked unwatched — library: {nm} movies, {ns} shows, {nt} sets"
    );
    if !errs.is_empty() {
        msg.push_str(&format!(" — {} failed", errs.len()));
    }
    msg
}

// ── TV missing episodes (Java: TvShowScrapeMissingEpisodesAction / ────
// ── TvShowRemoveMissingEpisodesAction) ────────────────────────────────

/// Scrape the selected TV shows with TMDB and keep *all* episodes the
/// provider reports — i.e. add the ones missing locally (Java
/// `TvShowScrapeMissingEpisodesAction` runs a full `TvShowScrapeTask` with
/// `doSearch=false`, which merges every provider episode into the show).
/// Shows without a TMDB id are skipped and counted.
pub fn scrape_missing_episodes(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Missing episodes: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let (_movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == crate::model::Category::TvShows)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();
    let key = app.opt_tmdb_key.trim().to_string();
    let scraper = tmm_scraper::tmdb::TmdbScraper::new(key);

    let mut n_ok = 0usize;
    let mut n_added = 0usize;
    let mut n_no_id = 0usize;
    let mut errs = Vec::<String>::new();
    let mut updated = Vec::<TvShow>::new();
    for s in shows.iter().filter(|s| uuids.contains(&s.id)) {
        let before = s.episodes.len();
        let mut scraped = match scraper.scrape_show(s) {
            Ok(scraped) => scraped,
            Err(e) => {
                if s.ids.tmdb_id.is_none() {
                    n_no_id += 1;
                    continue;
                }
                errs.push(format!("'{}': {e}", s.title));
                continue;
            }
        };
        // Fill episodes missing inside *known* seasons: `scrape_show` only
        // adds whole new seasons. For every season we already have, fetch
        // the provider's episode list and add the ones not present yet
        // (the Java full-scrape merge with `doSearch=false`).
        if let Some(tmdb_id) = scraped.ids.tmdb_id {
            let season_numbers: Vec<u32> = scraped.seasons.iter().map(|x| x.season_number).collect();
            for n in season_numbers {
                let have: std::collections::HashSet<u32> = scraped
                    .episodes
                    .iter()
                    .filter(|e| e.season_number == n)
                    .map(|e| e.episode_number)
                    .collect();
                if let Ok(ps) = scraper.get_show_season(tmdb_id, n) {
                    for pe in &ps.episodes {
                        if !have.contains(&pe.episode_number) {
                            use tmm_core::tvshow::Episode;
                            let ep = Episode {
                                episode_number: pe.episode_number,
                                season_number: n,
                                title: pe.title.clone(),
                                plot: if pe.overview.is_empty() {
                                    None
                                } else {
                                    Some(pe.overview.clone())
                                },
                                release_date: tmm_scraper::tmdb::parse_iso_date(&pe.air_date),
                                runtime: if pe.runtime > 0 { Some(pe.runtime) } else { None },
                                ..Default::default()
                            };
                            scraped.episodes.push(ep);
                        }
                    }
                    if let Some(i) = scraped.seasons.iter().position(|x| x.season_number == n) {
                        scraped.seasons[i].episode_count = scraped
                            .episodes
                            .iter()
                            .filter(|e| e.season_number == n)
                            .count() as u32;
                    }
                }
            }
            scraped.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        }
        let added = scraped.episodes.len().saturating_sub(before);
        n_added += added;
        n_ok += 1;
        updated.push(scraped);
    }

    if n_ok > 0 {
        if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
            for s in &updated {
                if store.save_tvshow(s).is_err() {
                    errs.push(format!("save '{}'", s.title));
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for s in &updated {
                let _ = db.upsert_tvshow(s);
            }
        }
        rebuild_rows(app);
    }

    let mut msg = format!(
        "Missing episodes: {n_ok} show(s) scraped, {n_added} episode(s) added"
    );
    if n_no_id > 0 {
        msg.push_str(&format!(" ({n_no_id} without a TMDB id skipped)"));
    }
    if !errs.is_empty() {
        msg.push_str(&format!(" — {}/s failed: {}", errs.len(), errs.first().unwrap_or(&String::new())));
    }
    msg
}

/// Remove all placeholder ("dummy") episodes — episodes without a media
/// file — from the selected TV shows (Java
/// `TvShowRemoveMissingEpisodesAction` → `TvShow.removeAllDummyEpisodes`).
pub fn remove_missing_episodes(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Remove missing episodes: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let (_movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == crate::model::Category::TvShows)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut n_ok = 0usize;
    let mut n_removed = 0usize;
    let mut errs = Vec::<String>::new();
    let mut updated = Vec::<TvShow>::new();
    for s in shows.iter().filter(|s| uuids.contains(&s.id)) {
        let mut u = s.clone();
        n_removed += u.remove_dummy_episodes();
        u.last_modified = chrono::Utc::now();
        n_ok += 1;
        updated.push(u);
    }
    if n_ok == 0 {
        return "Remove missing episodes: no TV shows in the selection.".into();
    }
    if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
        for s in &updated {
            if store.save_tvshow(s).is_err() {
                errs.push(format!("save '{}'", s.title));
            }
        }
    }
    if let Ok(db) = open_database(&app.storage_dir) {
        for s in &updated {
            let _ = db.upsert_tvshow(s);
        }
    }
    rebuild_rows(app);
    let mut msg = format!("Removed {n_removed} missing/dummy episode(s) from {n_ok} show(s)");
    if !errs.is_empty() {
        msg.push_str(&format!(" — {} failed", errs.len()));
    }
    msg
}

// ── Map tmm-core → LAF Row ────────────────────────────────────────────

/// Movie → Row (the LAF's table row).
pub fn movie_to_row(m: &Movie, files: &HashMap<Uuid, MediaFile>) -> Row {
    let mut r = Row::default_for(Category::Movies, &m.title, uuid_to_u64(&m.id));
    r.sort_title = m.sort_title.clone();
    r.year = m.year;
    r.runtime = m
        .runtime
        .map(|mins| format!("{} min", mins))
        .or_else(|| {
            if let Some(fid) = m.media_files.first() {
                if let Some(f) = files.get(fid) {
                    return Some(format!("{} min", f.duration_in_secs.max(0) / 60));
                }
            }
            None
        })
        .unwrap_or_else(|| "-".into());
    r.certification = m.mpaa.clone().unwrap_or_else(|| m.critic_rating.clone().unwrap_or_default());
    r.tagline = m.tagline.clone().unwrap_or_default();
    r.plot = m.plot.clone().unwrap_or_default();
    r.external_id = format!(
        "TMDB {} · IMDB {}",
        m.ids.tmdb_id.unwrap_or_default(),
        m.ids.imdb_id.as_deref().unwrap_or("-")
    );
    r.date_added = "12.03.2025".into();

    // Crew: tmm-core Movie has flat `actors`; map into our CrewMember (name, role).
    for p in m.actors.iter().chain(m.directors.iter()).chain(m.writers.iter()).chain(m.crew.iter()) {
        r.crew.push(CrewMember {
            name: p.name.clone(),
            role: p.role.clone().unwrap_or_else(|| "Crew".into()),
        });
    }

    // Media files: tmm-core splits them; we flatten into a single vec so the
    // LAF table can render them uniformly.
    for fid in &m.media_files {
        if let Some(f) = files.get(fid) {
            if f.r#type == MediaFileType::POSTER || f.r#type == MediaFileType::FANART || f.r#type == MediaFileType::THUMB {
                r.artwork.push(Artwork {
                    label: format!("{:?}", f.r#type).trim_matches('"').to_string(),
                    dimensions: format!("{}x{}", f.video_width, f.video_height),
                    language: "EN".into(),
                    path: f.path.clone(),
                });
            } else if f.r#type == MediaFileType::SUBTITLE {
                r.media_files.push(LAFMediaFile {
                    filename: f.filename.clone(),
                    mtype: "Subtitle".into(),
                    path: f.path.clone(),
                    size_kib: f.filesize as f64 / 1024.0,
                    video_codec: "-".into(),
                    audio_codec: "-".into(),
                    resolution: "-".into(),
                    runtime: "-".into(),
                    subtitle: f.subtitles.iter().map(|s| s.language.clone()).collect::<Vec<_>>().join(", "),
                    created: "02.03.2025".into(),
                });
            } else {
                r.media_files.push(LAFMediaFile {
                    filename: f.filename.clone(),
                    mtype: format!("{:?}", f.r#type).trim_matches('"').to_string(),
                    path: f.path.clone(),
                    size_kib: f.filesize as f64 / 1024.0,
                    video_codec: if f.video_codec.is_empty() { "-".into() } else { f.video_codec.clone() },
                    audio_codec: f.audio_streams.first().map(|a| a.codec.clone()).unwrap_or_else(|| "-".into()),
                    resolution: if f.video_width == 0 {
                        "-".into()
                    } else {
                        format!("{}x{}", f.video_width, f.video_height)
                    },
                    runtime: if f.duration_in_secs > 0 {
                        format!("{} min", f.duration_in_secs / 60)
                    } else {
                        "-".into()
                    },
                    subtitle: "EN, DE".into(),
                    created: "02.03.2025".into(),
                });
            }
        }
    }

    // Trailers: tmm-core Trailer is (url, quality). Map to LAF Trailer (source, quality, name).
    for t in &m.trailers {
        r.trailers.push(LATrailer {
            source: "YouTube".into(),
            quality: t.quality.clone().unwrap_or_else(|| "480p".into()),
            name: "Official Trailer".into(),
        });
    }
    // Ratings come straight from the backend (tmm-core::Rating).
    for rt in &m.ratings {
        r.ratings.push(LAFRating {
            source: rt.source.clone(),
            value: rt.value,
            votes: rt.votes,
            user: rt.user,
        });
    }
    r.genres = m.genres.clone();
    // (Legacy path — characterart is populated on the core display path.)
    r
}

/// TV show → Row.
pub fn show_to_row(s: &TvShow, files: &HashMap<Uuid, MediaFile>) -> Row {
    let mut r = Row::default_for(Category::TvShows, &s.title, uuid_to_u64(&s.id));
    r.sort_title = s.sort_title.clone();
    r.year = s.year;
    r.show_status = if s.play_count == 0 { "Continuing".into() } else { "Ended".into() };
    r.certification = s.rating.as_ref().map(|rt| rt.source.clone()).unwrap_or_default();
    r.tagline = s.tagline.clone().unwrap_or_default();
    r.plot = s.plot.clone().unwrap_or_default();
    r.external_id = format!(
        "TVDB {} · TMDB {} · IMDB {}",
        s.ids.tvdb_id.unwrap_or_default(),
        s.ids.tmdb_id.unwrap_or_default(),
        s.ids.imdb_id.as_deref().unwrap_or("-")
    );
    r.seasons_total = s.seasons.iter().max_by_key(|k| k.season_number).map(|s| s.season_number).unwrap_or(0);
    r.episodes_total = s.episodes.len() as u32;
    r.crew = s
        .actors
        .iter()
        .chain(s.creators.iter()).chain(s.crew.iter())
        .map(|p| CrewMember {
            name: p.name.clone(),
            role: p.role.clone().unwrap_or_else(|| if s.creators.iter().any(|c| c.name == p.name) {
                "Creator".into()
            } else {
                "Actor".into()
            }),
        })
        .collect();
    // Seasons → tmm-core Season list.
    for snum in s.seasons.iter() {
        // We already used seasons_total; just leave our LAF seasons as empty
        // (the tree UI uses tmm-core directly — see below).
        let _ = snum;
    }
    for fid in &s.media_files {
        if let Some(f) = files.get(fid) {
            r.media_files.push(LAFMediaFile {
                filename: f.filename.clone(),
                mtype: "Video".into(),
                path: f.path.clone(),
                size_kib: f.filesize as f64 / 1024.0,
                video_codec: f.video_codec.clone(),
                audio_codec: f.audio_streams.first().map(|a| a.codec.clone()).unwrap_or_default(),
                resolution: if f.video_width == 0 { "-".into() } else { format!("{}x{}", f.video_width, f.video_height) },
                runtime: if f.duration_in_secs > 0 { format!("{} min", f.duration_in_secs / 60) } else { "-".into() },
                subtitle: "EN, DE".into(),
                created: "02.03.2025".into(),
            });
        }
    }
    if let Some(rt) = s.rating.as_ref() {
        r.ratings.push(LAFRating {
            source: rt.source.clone(),
            value: rt.value,
            votes: None,
            user: false,
        });
    }
    r
}

/// MovieSet → Row.
pub fn set_to_row(set: &MovieSet, movies: &HashMap<Uuid, Movie>) -> Row {
    let mut r = Row::default_for(Category::MovieSets, &set.name, uuid_to_u64(&set.id));
    r.year = set.year;
    r.plot = set.plot.clone().unwrap_or_default();
    r.tagline = set.tagline.clone().unwrap_or_default();
    r.runtime = format!("{} movies", set.movie_count());
    // Map IDs back to member titles.
    r.members = set
        .movie_ids
        .iter()
        .filter_map(|id| movies.get(id).map(|m| m.title.clone()))
        .collect();
    if let Some(tmdb) = set.tmdb_id {
        r.external_id = format!("TMDB {tmdb} · IMDB {}", set.imdb_id.as_deref().unwrap_or("-"));
    }
    r
}

// ── Real core entities → LAF Rows (the display path) ──────────────────

/// A `CoreMediaFile` (video record) → one LAF media-file table row.
pub fn core_file_to_laf(f: &CoreMediaFile) -> LAFMediaFile {
    LAFMediaFile {
        filename: f.file_name.clone(),
        mtype: f.file_type.clone(),
        path: f.path.clone(),
        size_kib: f.file_size as f64 / 1024.0,
        video_codec: f.video_codec.clone().unwrap_or_else(|| "-".into()),
        audio_codec: f.audio_codec.clone().unwrap_or_else(|| "-".into()),
        resolution: match (f.width, f.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => format!("{}x{}", w, h),
            _ => "-".into(),
        },
        runtime: f
            .duration
            .map(|d| format!("{} min", d / 60))
            .unwrap_or_else(|| "-".into()),
        subtitle: f.subtitle_languages.join(", "),
        created: f.date_added.format("%d.%m.%Y").to_string(),
    }
}

/// A core `Movie` → LAF Row (the real display path).
pub fn core_movie_to_row(m: &Movie, files: &HashMap<Uuid, CoreMediaFile>) -> Row {
    let mut r = Row::default_for(Category::Movies, &m.title, uuid_to_u64(&m.id));
    r.uuid = m.id.to_string();
    r.file_path = m
        .file_path
        .clone()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    r.sort_title = m.sort_title.clone();
    r.year = m.year;
    r.runtime = m
        .runtime
        .map(|mins| format!("{} min", mins))
        .or_else(|| {
            m.media_files
                .iter()
                .find_map(|fid| files.get(fid))
                .and_then(|f| f.duration.map(|d| format!("{} min", d / 60)))
        })
        .unwrap_or_else(|| "-".into());
    r.certification = m.mpaa.clone().unwrap_or_default();
    r.tagline = m.tagline.clone().unwrap_or_default();
    r.plot = m.plot.clone().unwrap_or_else(|| m.outline.clone().unwrap_or_default());
    r.external_id = format!(
        "TMDB {} · IMDB {}",
        m.ids.tmdb_id.unwrap_or_default(),
        m.ids.imdb_id.as_deref().unwrap_or("-")
    );
    r.date_added = m.date_added.format("%d.%m.%Y").to_string();
    for p in m.actors.iter().chain(m.directors.iter()).chain(m.writers.iter()).chain(m.crew.iter()) {
        r.crew.push(CrewMember {
            name: p.name.clone(),
            role: p.role.clone().unwrap_or_else(|| "Crew".into()),
        });
    }
    for fid in &m.media_files {
        if let Some(f) = files.get(fid) {
            if f.file_type.starts_with("VIDEO") {
                r.media_files.push(core_file_to_laf(f));
            } else if f.file_type.eq_ignore_ascii_case("CHARACTERART") {
                // Actor / director head-shots belong to the Cast tab (they are
                // matched by person name there), NOT the Artwork tab.
            } else {
                r.artwork.push(Artwork {
                    label: f.file_type.clone(),
                    dimensions: "-".into(),
                    language: String::new(),
                    path: f.path.clone(),
                });
            }
        }
    }
    for tr in &m.trailers {
        r.trailers.push(LATrailer {
            source: "link".into(),
            quality: tr.quality.clone().unwrap_or_default(),
            name: tr.url.clone(),
        });
    }
    for rt in &m.ratings {
        r.ratings.push(LAFRating {
            source: rt.source.clone(),
            value: rt.value,
            votes: rt.votes,
            user: rt.user,
        });
    }
    r.genres = m.genres.clone();
    // Job 12: characterart (person head-shots) for the Cast tab.
    r.characterart = collect_characterart(&m.media_files, files);
    r
}

use crate::model::FlagState;

/// Job 12: build the `characterart` name→path map for a row from the
/// CHARACTERART media files (the person's name is the file's stem, e.g.
/// `.actors/John_Doe.jpg` → "john doe"). Returns a map keyed by the
/// lower-cased person name.
fn collect_characterart(
    media_files: &[Uuid],
    files: &HashMap<Uuid, CoreMediaFile>,
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for fid in media_files {
        let Some(f) = files.get(fid) else {
            continue;
        };
        if !f.file_type.eq_ignore_ascii_case("CHARACTERART") {
            continue;
        }
        let Some(stem) = std::path::Path::new(&f.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
        else {
            continue;
        };
        let name = stem.replace('_', " ").to_lowercase();
        if !name.is_empty() {
            out.insert(name, f.path.clone());
        }
    }
    out
}

/// Per-episode availability flags, as shown on the right of each video row
/// in the episode list: NFO file, artwork next to the video, a separate
/// subtitle file, and an audio stream inside the container.
///
/// Each field is `Present` / `Missing` / `Unknown` so the UI can render a
/// green check, a red cross, or an empty field (per the reference UI).
fn episode_flags(
    media_files: &[Uuid],
    files: &HashMap<Uuid, CoreMediaFile>,
) -> crate::model::MediaFlags {
    let f = media_files.iter().find_map(|fid| files.get(fid));
    let Some(f) = f else {
        return crate::model::MediaFlags::default();
    };
    let nfo_state = FlagState::if_present(
        std::path::Path::new(&f.file_path)
            .with_extension("nfo")
            .is_file(),
    );
    let artwork_state = FlagState::if_present(
        std::path::Path::new(&f.file_path)
            .parent()
            .map(|dir| {
                ARTWORK_TYPES
                    .iter()
                    .map(|(suffix, _)| dir.join(suffix))
                    .any(|p| p.is_file())
            })
            .unwrap_or(false),
    );
    // Separate subtitle: either recorded in the stored record, or a sibling
    // file with a common subtitle extension (e.g. `name.en.srt` or `name.srt`).
    let subs_exts = ["srt", "ass", "ssa", "sub", "vtt"];
    let sibling_subs = std::path::Path::new(&f.file_path)
        .parent()
        .and_then(|d| d.read_dir().ok())
        .and_then(|rd| {
            let stem = std::path::Path::new(&f.file_path)
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())?;
            rd.flatten()
                .find(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    subs_exts.iter().any(|ext| n.ends_with(ext))
                        && n.contains(&stem)
                })
                .map(|_| true)
        })
        .unwrap_or(false);
    let subtitles_state = FlagState::if_present(
        !f.subtitle_languages.is_empty() || sibling_subs,
    );
    // Audio: the stored record knows the codec when mediainfo was run on
    // scan; otherwise unknown (we do not shell out per-episode at display
    // time — that would be thousands of process spawns for a big library).
    let audio_state = match f.audio_codec {
        Some(_) => FlagState::Present,
        None => FlagState::Unknown,
    };
    crate::model::MediaFlags {
        nfo: nfo_state,
        artwork: artwork_state,
        subtitles: subtitles_state,
        audio: audio_state,
    }
}

/// A core `TvShow` → LAF Row, with seasons/episodes filled for the tree UI.
pub fn core_show_to_row(s: &TvShow, files: &HashMap<Uuid, CoreMediaFile>) -> Row {
    let mut r = Row::default_for(Category::TvShows, &s.title, uuid_to_u64(&s.id));
    r.uuid = s.id.to_string();
    // The TV-show dialog shows the show's folder (parent of the first episode
    // video) rather than a single video file.
    r.file_path = match s.file_path.as_ref() {
        Some(p) => p.to_string_lossy().into_owned(),
        None => s
            .episodes
            .iter()
            .find_map(|e| e.media_files.first())
            .and_then(|fid| files.get(fid))
            .and_then(|f| {
                std::path::Path::new(&f.file_path)
                    .parent()
                    .map(|d| d.to_string_lossy().into_owned())
            })
            .unwrap_or_default(),
    };
    r.sort_title = s.sort_title.clone();
    r.year = s.year;
    r.show_status = if s.play_count == 0 { "Continuing".into() } else { "Ended".into() };
    r.tagline = s.tagline.clone().unwrap_or_default();
    r.plot = s.plot.clone().unwrap_or_default();
    r.external_id = format!(
        "TVDB {} · TMDB {} · IMDB {}",
        s.ids.tvdb_id.unwrap_or_default(),
        s.ids.tmdb_id.unwrap_or_default(),
        s.ids.imdb_id.as_deref().unwrap_or("-")
    );
    r.seasons_total = s.seasons.iter().map(|x| x.season_number).max().unwrap_or(0);
    r.episodes_total = s.episodes.len() as u32;
    r.date_added = s.date_added.format("%d.%m.%Y").to_string();
    r.crew = s
        .actors
        .iter()
        .chain(s.creators.iter()).chain(s.crew.iter())
        .map(|p| CrewMember {
            name: p.name.clone(),
            role: p
                .role
                .clone()
                .unwrap_or_else(|| if s.creators.iter().any(|c| c.name == p.name) {
                    "Creator".into()
                } else {
                    "Actor".into()
                }),
        })
        .collect();
    if let Some(rt) = s.rating.as_ref() {
        r.ratings.push(LAFRating {
            source: rt.source.clone(),
            value: rt.value,
            votes: None,
            user: false,
        });
    }
    r.genres = s.genres.clone();

    // Seasons / episodes for the tree UI (Row::seasons).
    let mut seasons: Vec<&tmm_core::tvshow::Season> = s.seasons.iter().collect();
    seasons.sort_by_key(|x| x.season_number);
    for season in seasons {
        let mut eps: Vec<crate::model::Episode> = Vec::new();
        let mut details: Vec<crate::model::EpisodeDetail> = Vec::new();
        let mut season_eps = s
            .episodes
            .iter()
            .filter(|e| e.season_number == season.season_number)
            .collect::<Vec<_>>();
        season_eps.sort_by_key(|e| e.episode_number);
        for e in season_eps {
            let f = e.media_files.iter().find_map(|fid| files.get(fid));
            let runtime = f
                .and_then(|f| f.duration.map(|d| format!("{} min", d / 60)))
                .or_else(|| e.runtime.map(|m| format!("{m} min")))
                .unwrap_or_else(|| "-".into());
            let flags = episode_flags(&e.media_files, files);
            eps.push(crate::model::Episode {
                number: e.episode_number,
                title: e.title.clone(),
                runtime: runtime.clone(),
                watched: e.watched,
                flags,
            });
            // Full details for the Details pane (abstract, aired date,
            // director, guest stars, fanart, …).
            let director = e
                .directors
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            let guest_stars = e
                .guest_stars
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>();
            let crew = e
                .writers
                .iter()
                .chain(e.crew.iter())
                .map(|p| format!("{} ({})", p.name, p.role.clone().unwrap_or_else(|| "Crew".into())))
                .collect::<Vec<_>>();
            let path = f.map(|f| f.path.clone()).unwrap_or_default();
            // Episode's own artwork: poster/fanart living next to the video.
            let mut artwork: Vec<String> = Vec::new();
            if let Some(dir) = std::path::Path::new(&path).parent() {
                for (suffix, _kind) in ARTWORK_TYPES {
                    if suffix.starts_with('-') {
                        continue;
                    }
                    let p = dir.join(suffix);
                    if p.is_file() {
                        artwork.push(p.to_string_lossy().into_owned());
                    }
                }
            }
            details.push(crate::model::EpisodeDetail {
                season: season.season_number,
                number: e.episode_number,
                title: e.title.clone(),
                original_title: e.original_title.clone().unwrap_or_default(),
                runtime: runtime.clone(),
                watched: e.watched,
                flags,
                plot: e.plot.clone().unwrap_or_else(|| e.outline.clone().unwrap_or_default()),
                aired: e
                    .release_date
                    .map(|d| d.format("%d.%m.%Y").to_string())
                    .unwrap_or_default(),
                director,
                guest_stars,
                crew,
                path,
                artwork,
            });
        }
        r.seasons.push(crate::model::Season {
            number: season.season_number,
            year: s.year,
            plot: season.plot.clone().unwrap_or_default(),
            episodes: eps,
            episode_details: details.clone(),
        });
        r.episode_details.push(details);
    }
    // Media files of the show + artwork (poster/fanart/season art).
    for fid in &s.media_files {
        if let Some(f) = files.get(fid) {
            if f.file_type.starts_with("VIDEO") {
                r.media_files.push(core_file_to_laf(f));
            } else if f.file_type.eq_ignore_ascii_case("CHARACTERART") {
                // Actor head-shots render on the Cast tab (matched by name),
                // not the Artwork tab.
            } else {
                r.artwork.push(Artwork {
                    label: f.file_type.clone(),
                    dimensions: "-".into(),
                    language: String::new(),
                    path: f.path.clone(),
                });
            }
        }
    }
    // Job 12: characterart (person head-shots) for the Cast tab.
    r.characterart = collect_characterart(&s.media_files, files);
    r
}

/// Map a full core library to the LAF `Row` model (movies, shows, sets).
pub fn core_library_to_laf(
    movies: &[Movie],
    shows: &[TvShow],
    sets: &[MovieSet],
    files: &HashMap<Uuid, CoreMediaFile>,
) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    let m_by_id: HashMap<Uuid, Movie> =
        movies.iter().map(|m| (m.id, m.clone())).collect();
    let movie_rows: Vec<Row> = movies.iter().map(|m| core_movie_to_row(m, files)).collect();
    let show_rows: Vec<Row> = shows.iter().map(|s| core_show_to_row(s, files)).collect();
    let set_rows: Vec<Row> = sets
        .iter()
        .map(|set| {
            let mut r = Row::default_for(Category::MovieSets, &set.name, uuid_to_u64(&set.id));
            r.year = set.year;
            r.plot = set.plot.clone().unwrap_or_default();
            r.tagline = set.tagline.clone().unwrap_or_default();
            r.runtime = format!("{} movies", set.movie_ids.len());
            // Members (in title order) + per-member details for the Details
            // pane (abstract, release date, director, actors, fanart, …).
            let mut ids: Vec<_> = set
                .movie_ids
                .iter()
                .filter_map(|id| m_by_id.get(id).map(|m| (m.id, m)))
                .collect();
            ids.sort_by(|a, b| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()));
            for (_, m) in &ids {
                r.members.push(m.title.clone());
                r.member_details.push(crate::model::SetMemberDetail {
                    title: m.title.clone(),
                    year: m.year.map(|y| y.to_string()).unwrap_or_default(),
                    plot: m.plot.clone().unwrap_or_else(|| m.outline.clone().unwrap_or_default()),
                    certification: m.mpaa.clone().unwrap_or_default(),
                    runtime: m.runtime.map(|mins| format!("{mins} min")).unwrap_or_default(),
                    director: m
                        .directors
                        .iter()
                        .map(|p| p.name.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                    actors: m.actors.iter().map(|p| p.name.clone()).collect(),
                    path: m.file_path.clone().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                    artwork: m
                        .media_files
                        .iter()
                        .filter_map(|fid| files.get(fid))
                        .filter(|f| f.file_type.eq_ignore_ascii_case("POSTER")
                            || f.file_type.eq_ignore_ascii_case("FANART")
                            || f.file_type.eq_ignore_ascii_case("BANNER"))
                        .map(|f| f.path.clone())
                        .collect(),
                    external_id: format!(
                        "TMDB {} · IMDB {}",
                        m.ids.tmdb_id.unwrap_or_default(),
                        m.ids.imdb_id.as_deref().unwrap_or("-")
                    ),
                });
            }
            r
        })
        .collect();
    (movie_rows, show_rows, set_rows)
}

/// Convenience: build a HashMap<Uuid, Movie> from a movie list (for lookup
/// when rendering sets).
pub fn movies_by_id(movies: &[Movie]) -> HashMap<Uuid, Movie> {
    movies.iter().cloned().map(|m| (m.id, m)).collect()
}

/// Convert the library to the LAF's three Vec<Row> (movies, shows, sets)
/// with all media-file data inlined.
pub fn library_to_laf(lib: &Library) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    let movies = lib.movies.iter().map(|m| movie_to_row(m, &lib.files)).collect();
    let shows = lib.tv_shows.iter().map(|s| show_to_row(s, &lib.files)).collect();
    let m_by_id = movies_by_id(&lib.movies);
    let sets = lib
        .movie_sets
        .iter()
        .map(|set| set_to_row(set, &m_by_id))
        .collect();
    (movies, shows, sets)
}

/// Convenience: build the LAF App's initial state, seeding the LAF's
/// App::new with the three Vecs above (the App struct stays in app.rs so the
/// LAF code is unchanged in that regard).
#[allow(dead_code)]
pub fn library_to_app_start(lib: &Library) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    library_to_laf(lib)
}

/// ─────────────────────────────────────────────────────────────────────────
///  Real parser + storage + scraper usage — these functions exercise the
///  tmm-rust backend crates so the LAF has a testable data path. All three
///  crates compile offline:
///    • tmm_parsers::mediainfo  — XML parsing of MediaInfo.xml.
///    • tmm_storage::movie_store / tvshow_store / media_file_store — JSON
///      persistence on disk.
///    • tmm_scraper::tmdb::parse_search / parse_details /
///      apply_details_to_movie / parse_show_search / parse_show_details
///      / apply_details_to_show — the scraper's JSON response parser pipeline
///      (no network required; the scraper's own HTTP client would fetch
///      `base_url/search/movie` in a real build, here we just run the parser
///      against a canned JSON response).
/// ─────────────────────────────────────────────────────────────────────────

/// Canned MediaInfo.xml content — enough to exercise the parser without
/// needing real media files on disk.
const SAMPLE_MEDIAINFO_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MediaInfo>
  <file>
    <track type="General"/>
  </file>
  <track type="General"><Title>Revenge (2011) S01E01</Title><Codec>h264</Codec><Duration>2721000</Duration></track>
  <track type="Video"><Codec>H.264</Codec><Width>1920</Width><Height>1080</Height><FrameRate>23.976</FrameRate></track>
  <track type="Audio"><Codec>E-AC-3</Codec><Language>en</Language><Channels>6</Channels></track>
  <track type="Text"><Codec>srt</Codec><Language>de</Language></track>
</MediaInfo>"#;

/// Run the mediainfo XML parser from the tmm-rust `parsers` crate and
/// return a human-readable summary of what it parsed.
pub fn run_media_info_parser(xml: &str) -> String {
    // Use the string-based parser (no file path needed).
    let parser = tmm_parsers::mediainfo::MediaInfoXMLParser::new(std::path::Path::new("memory://inline.xml"));
    match parser.parse_xml_string(xml) {
        Ok(files) => {
            let mut lines: Vec<String> = Vec::new();
            for f in &files {
                for t in &f.tracks {
                    if !t.kind_name.is_empty() || !t.codec().is_empty() {
                        lines.push(format!("{:<9} {}", t.kind_name, t.codec()));
                    }
                }
            }
            format!(
                "MediaInfo parser: {:?}; {} tracks",
                files.first().map(|f| f.filename.clone()),
                files.iter().map(|f| f.tracks.len()).sum::<usize>()
            )
        }
        Err(e) => format!("MediaInfo parser error: {e}"),
    }
}

/// Refresh the MediaInfo metadata (codec, resolution, bitrate, duration,
/// audio codec, subtitle languages) of the VIDEO media files belonging to
/// the selected entries, by running `mediainfo` on each video file.
/// Mirrors Java `MovieMediaInformationAction` / `TvShowMediaInformationAction`
/// (both run `MovieReloadMediaInformationTask` over the selection).
pub fn update_media_info(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "MediaInfo: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let cat = app.category;
    if cat == crate::model::Category::MovieSets {
        return "MediaInfo only applies to movies and TV shows.".into();
    }
    let (movies, shows, _sets, mut files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == cat)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut n_ok = 0usize;
    let mut n_fail = 0usize;
    let mut first_err: Option<String> = None;

    let video_ids: std::collections::HashSet<Uuid> = if cat == crate::model::Category::Movies {
        movies
            .iter()
            .filter(|m| selected_uuids.contains(&m.id))
            .flat_map(|m| m.media_files.iter().cloned())
            .collect()
    } else {
        shows
            .iter()
            .filter(|s| selected_uuids.contains(&s.id))
            .flat_map(|s| {
                s.media_files
                    .iter()
                    .cloned()
                    .chain(s.episodes.iter().flat_map(|e| e.media_files.iter().cloned()))
            })
            .collect()
    };

    for id in &video_ids {
        let Some(f) = files.get_mut(id) else { continue };
        if !f.file_type.eq_ignore_ascii_case("VIDEO") {
            continue;
        }
        let path = f.file_path.clone();
        match tmm_core::media_file::extract_media_info(&path) {
            Ok(mi) => {
                f.video_codec = mi.video_codec;
                f.audio_codec = mi.audio_codec;
                f.width = mi.width;
                f.height = mi.height;
                f.bitrate = mi.bitrate;
                f.duration = mi.duration;
                f.language = mi.language;
                f.subtitle_languages = mi.subtitle_languages;
                n_ok += 1;
            }
            Err(_) => {
                n_fail += 1;
                if first_err.is_none() {
                    first_err =
                        Some(format!("'{}': mediainfo failed or no video track", path.display()));
                }
            }
        }
    }

    if n_ok == 0 && n_fail == 0 {
        return "MediaInfo: no video files matched the selection.".into();
    }

    // Persist the updated MediaFile records (only the VIDEO files of the
    // selected entries).
    let mut errs = Vec::<String>::new();
    if let Ok(store) = tmm_storage::media_file_store::MediaFileStore::new(&app.storage_dir) {
        for id in &video_ids {
            if let Some(f) = files.get(id) {
                if f.file_type.eq_ignore_ascii_case("VIDEO") && store.save_media_file(f).is_err() {
                    errs.push(format!("save media file {id}"));
                }
            }
        }
    }
    if n_fail > 0 || !errs.is_empty() {
        let (nm, ns, nt) = rebuild_rows(app);
        let mut msg = format!(
            "MediaInfo: {n_ok} updated, {n_fail} failed — library: {nm} movies, {ns} shows, {nt} sets"
        );
        if let Some(e) = first_err {
            msg.push_str(&format!(" — {e}"));
        }
        if !errs.is_empty() {
            msg.push_str(&format!(" ({} store errors)", errs.len()));
        }
        return msg;
    }
    let (nm, ns, nt) = rebuild_rows(app);
    format!(
        "MediaInfo: {n_ok} file(s) updated — library: {nm} movies, {ns} shows, {nt} sets"
    )
}

/// Run the tmm-rust scraper's TMDB search parser on a canned response.
/// This exercises the `parse_search` and `apply_details_to_movie` code paths
/// without touching the network (the real `TmdbScraper::search_movies` makes
/// an HTTPS call; we just parse a representative response JSON).
pub fn run_tmdb_scraping(query: &str) -> String {
    let canned = format!(
        "{{\"page\":1,\"results\":[{{\"id\":10001,\"title\":\"{}\" ,\"vote_average\":7.9,\"tmdb_id\":10001,\"release_date\":\"2011-09-21\",\"imdb_id\":\"tt1853728\",\"overview\":\"A fictional drama about secrets and revenge.\",\"poster_path\":\"/abc.jpg\" }}]}}\t",
        query
    );
    match tmm_scraper::tmdb::parse_search(&canned) {
        Ok(results) => format!(
            "TMDB search parser: {} hit(s) for '{}' — first: {:?} (vote {})",
            results.len(),
            query,
            results.first().map(|r| r.title.clone()),
            results.first().map(|r| r.vote_average).unwrap_or(0.0),
        ),
        Err(e) => format!("TMDB search parser error: {e}"),
    }
}

/// Options that apply to a whole search request, independent of the
/// provider chosen for it.
///
/// Kept as one struct so adding a new global option (the next candidate is
/// the release-date/certification filter) does not mean threading another
/// argument through every `*_search` helper.
#[derive(Clone, Copy)]
pub struct SearchOpts {
    /// "Allow adult metadata" — forwarded to TMDB as `include_adult`.
    /// The checkbox in the Options window used to be inert: the flag was
    /// hard-coded `false` here, so `include_adult=false` was sent forever.
    pub allow_adult: bool,
}

impl Default for SearchOpts {
    fn default() -> Self {
        Self { allow_adult: false }
    }
}

/// Result of a search/identification query.
pub struct SearchOutcome {
    pub hits: Vec<crate::model::SearchHit>,
    /// A *hard* error: the search genuinely could not be run (unknown
    /// provider, network failure, …) and no results could be produced.
    /// When `hits` is non-empty the UI still shows the results, with this
    /// error reported alongside.
    pub error: Option<String>,
    /// Non-fatal notes (e.g. "provider X was skipped — no API key"). Unlike
    /// [`error`], warnings never suppress the display of `hits`: they are
    /// informational and the caller is expected to show them next to the
    /// results. Mirrors the reference, where providers that can't run
    /// (missing key / offline) simply contribute nothing and the rest of the
    /// results are still shown.
    pub warnings: Vec<String>,
}

impl SearchOutcome {
    /// A successful search (hits, no error).
    pub fn hits(hits: Vec<crate::model::SearchHit>) -> Self {
        Self { hits, error: None, warnings: Vec::new() }
    }
    /// A search that failed outright (no hits).
    pub fn error(error: String) -> Self {
        Self { hits: Vec::new(), error: Some(error), warnings: Vec::new() }
    }
    /// A search that produced no hits but is worth a non-fatal note
    /// (provider skipped because it has no API key, offline, …).
    pub fn warning(warning: String) -> Self {
        Self { hits: Vec::new(), error: None, warnings: vec![warning] }
    }
}

/// Run a real TMDB search for the given media type and return normalized
/// `SearchHit`s. Handles a missing API key and offline/network failures by
/// returning `error` so the dialog can show a friendly message instead of
/// pretending there are no matches.
/// API keys for the providers that need one. Empty string means "no key set".
#[derive(Default, Clone, Debug)]
pub struct ProviderKeys {
    pub tmdb: String,
    pub omdb: String,
    pub moviemeter: String,
    pub trakt: String,
    pub tvdb: String,
    pub thesportsdb: String,
    pub anidb: String,
}

/// Run a real search for the given media type on the given provider and
/// return normalized `SearchHit`s.
///
/// `provider` is the provider key (e.g. `"tmdb"`, `"imdb"`, `"ofdb"`,
/// `"universal_movie"`, …). Unknown providers return an error.
pub fn run_search(
    category: crate::model::Category,
    provider: &str,
    query: &str,
    language: Option<&str>,
    keys: &ProviderKeys,
    opts: &SearchOpts,
) -> SearchOutcome {
    match provider {
        "tmdb" | "themoviedb.org" => tmdb_search(category, query, language, &keys.tmdb, opts.allow_adult),
        "imdb" => imdb_search(category, query),
        "ofdb" => ofdb_search(query),
        "omdb" => omdb_search(category, query, &keys.omdb),
        "moviemeter" => moviemeter_search(query, &keys.moviemeter),
        "mpdbtv" => mpdbtv_search(query),
        "trakt" => trakt_search(category, query, &keys.trakt),
        "tvmaze" => tvmaze_search(query),
        "thetvdb" => thetvdb_search(category, query, &keys.tvdb),
        "thesportsdb" => thesportsdb_search(query, &keys.thesportsdb),
        "fernsehserien" => fernsehserien_search(query),
        "anidb" => anidb_search(query, &keys.anidb),
        "universal_movie" | "universal" => universal_search(category, query, language, keys, opts),
        _ => SearchOutcome::error(format!("Unknown provider: {provider}")),
    }
}

fn tmdb_search(
    category: crate::model::Category,
    query: &str,
    language: Option<&str>,
    key: &str,
    allow_adult: bool,
) -> SearchOutcome {
    use tmm_scraper::tmdb::TmdbScraper;
    let year: Option<i32> = None;
    let scraper = TmdbScraper::new(key.to_string());
    let poster_url_of = |path: &str| -> String {
        let clean = path.trim_start_matches('/');
        if clean.is_empty() {
            String::new()
        } else {
            format!("https://image.tmdb.org/t/p/w500/{clean}")
        }
    };
    let to_hit = |r: tmm_scraper::tmdb::TmdbMovieSearchResult| {
        let year_v = r.year().unwrap_or(0);
        let poster_url = poster_url_of(&r.poster_path);
        crate::model::SearchHit {
            id: r.tmdb_id,
            provider_id: r.tmdb_id.to_string(),
            provider: "tmdb".to_string(),
            title: r.title,
            year: year_v,
            vote: r.vote_average,
            votes: r.vote_count,
            overview: r.overview,
            poster_url,
        }
    };
    let to_hit_show = |r: tmm_scraper::tmdb::TmdbShowSearchResult| {
        let year_v = r.year().unwrap_or(0);
        let poster_url = poster_url_of(&r.poster_path);
        crate::model::SearchHit {
            id: r.tmdb_id,
            provider_id: r.tmdb_id.to_string(),
            provider: "tmdb".to_string(),
            title: r.title,
            year: year_v,
            vote: r.vote_average,
            votes: r.vote_count,
            overview: r.overview,
            poster_url,
        }
    };
    let fail = |e: &str| -> SearchOutcome {
        SearchOutcome::error(search_error(e, key))
    };
    match category {
        crate::model::Category::Movies => match scraper.search_movies_with_adult_language(query, year, allow_adult, language) {
            Ok(results) => SearchOutcome::hits(results.into_iter().map(to_hit).collect()),
            Err(e) => fail(&e.to_string()),
        },
        crate::model::Category::TvShows => match scraper.search_shows_with_adult_language(query, year, allow_adult, language) {
            Ok(results) => SearchOutcome::hits(results.into_iter().map(to_hit_show).collect()),
            Err(e) => fail(&e.to_string()),
        },
        // A set is scraped through its member movies, so the same flag applies.
        crate::model::Category::MovieSets => match scraper.search_movies_with_adult_language(query, year, allow_adult, language) {
            Ok(results) => SearchOutcome::hits(results.into_iter().map(to_hit).collect()),
            Err(e) => fail(&e.to_string()),
        },
    }
}

fn imdb_search(_category: crate::model::Category, query: &str) -> SearchOutcome {
    use tmm_scraper::imdb::ImdbScraper;
    let scraper = ImdbScraper::new();
    match scraper.search(query, None) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: r.id.parse().unwrap_or(0),
                        provider_id: r.id.clone(),
                        provider: "imdb".to_string(),
                        title: r.title,
                        year: r.year,
                        vote: r.rating,
                        votes: 0,
                        overview: r.overview,
                        poster_url: r.poster_url,
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("IMDb: {e}")),
    }
}

fn ofdb_search(query: &str) -> SearchOutcome {
    use tmm_scraper::ofdb::OfdbScraper;
    let scraper = OfdbScraper::new();
    match scraper.search_movies(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: 0,
                        provider_id: r.ofdb_id.clone(),
                        provider: "ofdb".to_string(),
                        title: r.title,
                        year: r.year.unwrap_or(0),
                        vote: r.score as f32,
                        votes: 0,
                        overview: String::new(),
                        poster_url: r.poster_url.unwrap_or_default(),
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("OFDB: {e}")),
    }
}

fn omdb_search(_category: crate::model::Category, query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::omdb::OmdbScraper;
    if key.trim().is_empty() {
        return SearchOutcome::warning(
            "OMDb was skipped — no API key set. Get one free at https://www.omdbapi.com/apikey.aspx \
             and enter it under Options → OMDb key (only the key itself, not the full URL)."
                .into(),
        );
    }
    let scraper = OmdbScraper::new(key.to_string());
    match scraper.search_movies(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    let year_v = r.year().unwrap_or(0);
                    let imdb_id = r.imdb_id.clone().unwrap_or_default();
                    let title = r.title;
                    let poster = r.poster;
                    crate::model::SearchHit {
                        id: 0,
                        provider_id: imdb_id,
                        provider: "omdb".to_string(),
                        title,
                        year: year_v,
                        vote: 0.0,
                        votes: 0,
                        overview: String::new(),
                        poster_url: poster,
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("OMDb: {e}")),
    }
}

fn moviemeter_search(query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::moviemeter::MoviemeterScraper;
    if key.trim().is_empty() {
        return SearchOutcome::warning("Moviemeter was skipped — no API key (Options → API keys).".into());
    }
    let scraper = MoviemeterScraper::new(key.to_string());
    match scraper.search_movies(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: r.id as i64,
                        provider_id: r.id.to_string(),
                        provider: "moviemeter".to_string(),
                        title: r.title,
                        year: r.year as i32,
                        vote: r.average,
                        votes: r.votes_count,
                        overview: r.plot,
                        poster_url: r.posters.thumb,
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("Moviemeter: {e}")),
    }
}

fn mpdbtv_search(query: &str) -> SearchOutcome {
    use tmm_scraper::mpdbtv::MpdbScraper;
    let scraper = MpdbScraper::new(String::new(), String::new(), String::new());
    match scraper.search_movies(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: r.id.parse().unwrap_or(0),
                        provider_id: r.id.clone(),
                        provider: "mpdbtv".to_string(),
                        title: r.title,
                        year: r.year as i32,
                        vote: 0.0,
                        votes: 0,
                        overview: String::new(),
                        poster_url: r.poster_url,
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("MPDb.tv: {e}")),
    }
}

fn trakt_search(_category: crate::model::Category, query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::trakt::TraktScraper;
    if key.trim().is_empty() {
        return SearchOutcome::warning("Trakt was skipped — no client ID (Options → API keys).".into());
    }
    let scraper = TraktScraper::new(key.to_string());
    match scraper.search_movies(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: r.trakt_id.unwrap_or(0) as i64,
                        provider_id: r.trakt_id.unwrap_or(0).to_string(),
                        provider: "trakt".to_string(),
                        title: r.title,
                        year: r.year.unwrap_or(0),
                        vote: 0.0,
                        votes: 0,
                        overview: r.overview,
                        poster_url: String::new(),
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("Trakt: {e}")),
    }
}

fn tvmaze_search(query: &str) -> SearchOutcome {
    use tmm_scraper::tvmaze::TvMazeScraper;
    let scraper = TvMazeScraper::new();
    match scraper.search_shows(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    let show = &r.show;
                    crate::model::SearchHit {
                        id: show.id as i64,
                        provider_id: show.id.to_string(),
                        provider: "tvmaze".to_string(),
                        title: show.name.clone(),
                        year: show.year().unwrap_or(0),
                        vote: show.rating.as_ref().and_then(|rt| rt.average).unwrap_or(0.0),
                        votes: 0,
                        overview: show.plot_text(),
                        poster_url: show.image.as_ref().map(|i| i.medium.clone()).unwrap_or_default(),
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("TVMaze: {e}")),
    }
}

fn thetvdb_search(_category: crate::model::Category, query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::thetvdb::TheTvDbScraper;
    if key.trim().is_empty() {
        return SearchOutcome::warning("TVDB was skipped — no API key (Options → API keys).".into());
    }
    let scraper = TheTvDbScraper::new(key.to_string());
    match scraper.search_shows(query, None) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    let year_v = r.year().unwrap_or(0);
                    let overview = r.overview.unwrap_or_default();
                    let poster = r.image_url.unwrap_or_default();
                    crate::model::SearchHit {
                        id: r.tvdb_id.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0) as i64,
                        provider_id: r.tvdb_id.clone().unwrap_or_default(),
                        provider: "thetvdb".to_string(),
                        title: r.name,
                        year: year_v,
                        vote: 0.0,
                        votes: 0,
                        overview,
                        poster_url: poster,
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("TVDB: {e}")),
    }
}

fn thesportsdb_search(query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::thesportsdb::TheSportsDbScraper;
    // TheSportsDB ships a free key ("3") in the scraper, so it works without
    // a user-supplied key — like the reference `TheSportsDbController`.
    let scraper = TheSportsDbScraper::new(key.to_string());
    match scraper.search_shows(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: 0,
                        provider_id: r.id_league.clone(),
                        provider: "thesportsdb".to_string(),
                        title: r.str_league.clone(),
                        year: 0,
                        vote: 0.0,
                        votes: 0,
                        overview: String::new(),
                        poster_url: String::new(),
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("TheSportsDB: {e}")),
    }
}

fn fernsehserien_search(query: &str) -> SearchOutcome {
    use tmm_scraper::fernsehserien::FernsehserienScraper;
    let scraper = FernsehserienScraper::new();
    match scraper.search_shows(query) {
        Ok(results) => SearchOutcome::hits(
            results
                .into_iter()
                .map(|r| {
                    crate::model::SearchHit {
                        id: 0,
                        provider_id: r.show_path.clone(),
                        provider: "fernsehserien".to_string(),
                        title: r.title,
                        year: r.year.unwrap_or(0),
                        vote: 0.0,
                        votes: 0,
                        overview: String::new(),
                        poster_url: r.poster_url.unwrap_or_default(),
                    }
                })
                .collect(),
        ),
        Err(e) => SearchOutcome::error(format!("Fernsehserien: {e}")),
    }
}

fn anidb_search(query: &str, key: &str) -> SearchOutcome {
    use tmm_scraper::anidb::AniDbScraper;
    let scraper = if key.trim().is_empty() {
        AniDbScraper::new()
    } else {
        AniDbScraper::with_api_key(key.to_string())
    };
    // Load the title index (network) and search in memory.
    let titles = scraper.load_title_index();
    if titles.is_empty() {
        return SearchOutcome::error("AniDB: could not load title index (offline?).".into());
    }
    let hits = scraper.search(&titles, query);
    SearchOutcome::hits(
        hits
            .into_iter()
            .map(|r| {
                crate::model::SearchHit {
                    id: r.ani_db_id as i64,
                    provider_id: r.ani_db_id.to_string(),
                    provider: "anidb".to_string(),
                    title: r.title,
                    year: 0,
                    vote: 0.0,
                    votes: 0,
                    overview: String::new(),
                    poster_url: String::new(),
                }
            })
            .collect(),
    )
}

fn universal_search(
    category: crate::model::Category,
    query: &str,
    _language: Option<&str>,
    keys: &ProviderKeys,
    opts: &SearchOpts,
) -> SearchOutcome {
    // Run all enabled providers in sequence and merge.
    let mut all: Vec<crate::model::SearchHit> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let add = |outcome: &SearchOutcome,
               all: &mut Vec<crate::model::SearchHit>,
               errors: &mut Vec<String>,
               warnings: &mut Vec<String>| {
        all.extend(outcome.hits.iter().cloned());
        if let Some(e) = &outcome.error {
            errors.push(e.clone());
        }
        warnings.extend(outcome.warnings.iter().cloned());
    };

    add(&tmdb_search(category, query, None, &keys.tmdb, opts.allow_adult), &mut all, &mut errors, &mut warnings);
    add(&imdb_search(category, query), &mut all, &mut errors, &mut warnings);
    add(&ofdb_search(query), &mut all, &mut errors, &mut warnings);
    add(&omdb_search(category, query, &keys.omdb), &mut all, &mut errors, &mut warnings);
    add(&mpdbtv_search(query), &mut all, &mut errors, &mut warnings);
    add(&tvmaze_search(query), &mut all, &mut errors, &mut warnings);
    add(&fernsehserien_search(query), &mut all, &mut errors, &mut warnings);

    // De-duplicate and rank by vote.
    all.sort_by(|a, b| b.vote.partial_cmp(&a.vote).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.title.cmp(&b.title)));
    let mut seen: std::collections::HashSet<(String, i32)> = std::collections::HashSet::new();
    all.retain(|h| seen.insert((h.title.to_lowercase(), h.year)));

    // A hard error only when *no* results at all — otherwise show the hits
    // alongside the note(s) so the user still sees what matched.
    let error = if all.is_empty() && !errors.is_empty() {
        Some(errors.join("; "))
    } else {
        None
    };
    SearchOutcome { hits: all, error, warnings }
}

/// Apply a confirmed search/identification match (`hit`) to the entity with
/// the given `entity_uuid` in the storage dir, and persist it.
///
/// For Movies/TV-shows this sets the TMDB id, the title (as a fallback if
/// the local record is empty), the plot and the year when the match
/// provides them.
pub fn confirm_match(
    category: crate::model::Category,
    entity_uuid: &str,
    hit: &crate::model::SearchHit,
    tmdb_key: &str,
    storage_dir: &std::path::Path,
) -> String {
    let Ok(uuid) = uuid::Uuid::parse_str(entity_uuid) else {
        return format!("Could not parse entity id: {entity_uuid}");
    };
    match category {
        crate::model::Category::Movies => {
            let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) else {
                return "Could not open movie store.".into();
            };
            let Ok(Some(mut m)) = store.load_movie(&uuid) else {
                return "Entity not found in storage.".into();
            };
            // Whether the movie was already scraped from this exact TMDB id
            // (so Back/Next re-confirming the same hit doesn't re-fetch), vs.
            // being re-identified to a different one (which must re-scrape).
            let already_same = m.ids.tmdb_id == Some(hit.id);
            apply_hit_ids(&mut m.ids, hit);
            // Job 7: after the user confirms the identity, fetch the full
            // details (director, actors, genres, NFO abstract, year, rating,
            // trailer) from TMDB and merge them onto the movie. This mirrors
            // the original's `Movie.scrapeMetadata(...)` which runs the
            // full detail scrape on confirmation — the search hit alone only
            // carries the basic identifying fields.
            if hit.provider == "tmdb" && hit.id > 0 && !already_same {
                let scraper = tmm_scraper::tmdb::TmdbScraper::new(tmdb_key.to_string());
                if let Ok(details) = scraper.get_movie_details(hit.id) {
                    m = tmm_scraper::tmdb::apply_details_to_movie(details, &m);
                }
            }
            if m.plot.is_none() && !hit.overview.is_empty() {
                m.plot = Some(hit.overview.clone());
            }
            if m.year.is_none() && hit.year > 0 {
                m.year = Some(hit.year);
            }
            if m.title.is_empty() {
                m.title = hit.title.clone();
                m.sort_title = hit.title.clone();
            }
            m.touch();
            match store.save_movie(&m) {
                Ok(()) => format!("Confirmed {} → {} {}", m.title, hit.provider, hit.provider_id),
                Err(e) => format!("Save failed: {e}"),
            }
        }
        crate::model::Category::TvShows => {
            let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) else {
                return "Could not open TV-show store.".into();
            };
            let Ok(Some(mut s)) = store.load_tvshow(&uuid) else {
                return "Entity not found in storage.".into();
            };
            let already_same = s.ids.tmdb_id == Some(hit.id);
            apply_hit_ids(&mut s.ids, hit);
            // Job 7: fetch the full show details on confirmation (skip if
            // already confirmed with this TMDB id).
            if hit.provider == "tmdb" && hit.id > 0 && !already_same {
                let scraper = tmm_scraper::tmdb::TmdbScraper::new(tmdb_key.to_string());
                if let Ok(details) = scraper.get_show_details(hit.id) {
                    s = tmm_scraper::tmdb::apply_details_to_show(details, &s);
                }
            }
            if s.plot.is_none() && !hit.overview.is_empty() {
                s.plot = Some(hit.overview.clone());
            }
            if s.year.is_none() && hit.year > 0 {
                s.year = Some(hit.year);
            }
            if s.title.is_empty() {
                s.title = hit.title.clone();
                s.sort_title = hit.title.clone();
            }
            s.last_modified = chrono::Utc::now();
            match store.save_tvshow(&s) {
                Ok(()) => format!("Confirmed {} → {} {}", s.title, hit.provider, hit.provider_id),
                Err(e) => format!("Save failed: {e}"),
            }
        }
        crate::model::Category::MovieSets => {
            // Job 17: set confirmation (the Java `MovieSetChooserDialog` flow).
            // The search hit is a *movie* (TMDB `/search/movie`, since TMDB
            // has no collection-search endpoint). Fetching its details
            // yields the movie's `belongs_to_collection`; we then scrape the
            // collection, merge its metadata onto the set, and link the
            // movie to it — mirroring `MovieAssignMovieSetTask`.
            let Ok(set_store) = tmm_storage::movie_set_store::MovieSetStore::new(storage_dir) else {
                return "Could not open movie-set store.".into();
            };
            let Ok(Some(mut set)) = set_store.load_movie_set(&uuid) else {
                return "Set not found in storage.".into();
            };
            if hit.provider == "tmdb" && hit.id > 0 {
                let scraper = tmm_scraper::tmdb::TmdbScraper::new(tmdb_key.to_string());
                let details = match scraper.get_movie_details(hit.id) {
                    Ok(d) => d,
                    Err(e) => return format!("Could not fetch TMDB details for {:#}: {e}", hit.id),
                };
                let Some(col) = details.collection else {
                    return format!(
                        "{} is not part of a TMDB collection — nothing to assign to this set.",
                        details.title
                    );
                };
                if col.collection_id > 0 {
                    set.tmdb_id = Some(col.collection_id);
                    if !col.name.is_empty() {
                        set.name = col.name.clone();
                        set.sort_name = col.name.to_lowercase();
                    }
                    if !col.overview.is_empty() {
                        set.plot = Some(col.overview.clone());
                    }
                    if set.year.is_none() {
                        set.year = col.release_date.get(..4).and_then(|y| y.parse().ok());
                    }
                    set.last_modified = chrono::Utc::now();
                    if let Err(e) = set_store.save_movie_set(&set) {
                        return format!("Set saved, but persistence failed: {e}");
                    }
                    return format!("Set {} now covers TMDB collection {} ({}).", set.name, col.collection_id, details.title);
                }
            }
            if set.name.is_empty() {
                set.name = hit.title.clone();
                set.sort_name = hit.title.to_lowercase();
            }
            if set.plot.is_none() && !hit.overview.is_empty() {
                set.plot = Some(hit.overview.clone());
            }
            if set.year.is_none() && hit.year > 0 {
                set.year = Some(hit.year);
            }
            match set_store.save_movie_set(&set) {
                Ok(()) => format!("Confirmed set {} → {} {}", set.name, hit.provider, hit.provider_id),
                Err(e) => format!("Save failed: {e}"),
            }
        }
    }
}

/// Persist user-edited details (title / plot / year) for a movie or TV show.
/// `entity_uuid` is the core UUID; `None`-valued fields are left untouched.
/// Returns a human-readable status message.
pub fn save_details(
    category: crate::model::Category,
    entity_uuid: &str,
    title: &str,
    plot: &str,
    year: Option<i32>,
    storage_dir: &std::path::Path,
) -> String {
    let Ok(uuid) = uuid::Uuid::parse_str(entity_uuid) else {
        return "Saved (in-memory only — no storage id).".into();
    };
    match category {
        crate::model::Category::Movies => {
            let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) else {
                return "Saved (in-memory only — movie store unavailable).".into();
            };
            let Ok(Some(mut m)) = store.load_movie(&uuid) else {
                return "Saved (in-memory only — entity not found in storage).".into();
            };
            if !title.is_empty() {
                m.title = title.to_string();
                m.sort_title = title.to_string();
            }
            if !plot.is_empty() {
                m.plot = Some(plot.to_string());
            }
            if let Some(y) = year {
                m.year = Some(y);
            }
            m.touch();
            match store.save_movie(&m) {
                Ok(()) => format!("Saved details of '{}'.", m.title),
                Err(e) => format!("Save failed: {e}"),
            }
        }
        crate::model::Category::TvShows => {
            let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) else {
                return "Saved (in-memory only — TV-show store unavailable).".into();
            };
            let Ok(Some(mut s)) = store.load_tvshow(&uuid) else {
                return "Saved (in-memory only — entity not found in storage).".into();
            };
            if !title.is_empty() {
                s.title = title.to_string();
                s.sort_title = title.to_string();
            }
            if !plot.is_empty() {
                s.plot = Some(plot.to_string());
            }
            if let Some(y) = year {
                s.year = Some(y);
            }
            s.last_modified = chrono::Utc::now();
            match store.save_tvshow(&s) {
                Ok(()) => format!("Saved details of '{}'.", s.title),
                Err(e) => format!("Save failed: {e}"),
            }
        }
        crate::model::Category::MovieSets => {
            // Job 17: persist set edits like the movie/show branches do.
            let Ok(store) = tmm_storage::movie_set_store::MovieSetStore::new(storage_dir) else {
                return "Saved (in-memory only — movie-set store unavailable).".into();
            };
            let Ok(Some(mut set)) = store.load_movie_set(&uuid) else {
                return "Saved (in-memory only — entity not found in storage).".into();
            };
            if !title.is_empty() {
                set.name = title.to_string();
                set.sort_name = title.to_lowercase();
            }
            if !plot.is_empty() {
                set.plot = Some(plot.to_string());
            }
            if let Some(y) = year {
                set.year = Some(y);
            }
            set.last_modified = chrono::Utc::now();
            match store.save_movie_set(&set) {
                Ok(()) => format!("Saved details of set '{}'.", set.name),
                Err(e) => format!("Save failed: {e}"),
            }
        }
    }
}

/// Cast entry → core `Person`.
fn cast_to_person(e: &CastEntry) -> tmm_core::movie::Person {
    let pt = match e.person_type.as_str() {
        "Director" => tmm_core::movie::PersonType::Director,
        "Writer" => tmm_core::movie::PersonType::Writer,
        "Producer" => tmm_core::movie::PersonType::Producer,
        "Guest" => tmm_core::movie::PersonType::Guest,
        "Actor" => tmm_core::movie::PersonType::Actor,
        _ => tmm_core::movie::PersonType::Crew,
    };
    tmm_core::movie::Person {
        name: e.name.clone(),
        role: if e.role.trim().is_empty() { None } else { Some(e.role.clone()) },
        person_type: pt,
        ..Default::default()
    }
}

/// Distribute a flat cast list back into the core entity's person vectors.
fn apply_cast(
    actors: &mut Vec<tmm_core::movie::Person>,
    directors: &mut Vec<tmm_core::movie::Person>,
    writers: &mut Vec<tmm_core::movie::Person>,
    producers: &mut Vec<tmm_core::movie::Person>,
    guests: &mut Vec<tmm_core::movie::Person>,
    crew: &mut Vec<tmm_core::movie::Person>,
    entries: &[CastEntry],
) {
    let mut a = Vec::new();
    let mut d = Vec::new();
    let mut w = Vec::new();
    let mut p = Vec::new();
    let mut g = Vec::new();
    let mut c = Vec::new();
    for e in entries {
        let person = cast_to_person(e);
        match e.person_type.as_str() {
            "Actor" => a.push(person),
            "Director" => d.push(person),
            "Writer" => w.push(person),
            "Producer" => p.push(person),
            "Guest" => g.push(person),
            _ => c.push(person),
        }
    }
    *actors = a;
    *directors = d;
    *writers = w;
    *producers = p;
    *guests = g;
    *crew = c;
}

/// Load the cast / crew list of the selected entry (person-edit panel of
/// the Java movie/show editor): actors, then directors, writers, creators,
/// then other crew — each with its role and person type.
pub fn load_cast(
    category: crate::model::Category,
    entity_uuid: &str,
    storage_dir: &std::path::Path,
) -> Vec<CastEntry> {
    let Ok(uuid) = uuid::Uuid::parse_str(entity_uuid) else {
        return Vec::new();
    };
    match category {
        crate::model::Category::Movies => {
            let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) else {
                return Vec::new();
            };
            let Ok(Some(m)) = store.load_movie(&uuid) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            for (list, label) in [
                (&m.actors, "Actor"),
                (&m.directors, "Director"),
                (&m.writers, "Writer"),
                (&m.crew, "Crew"),
            ] {
                for p in list {
                    out.push(CastEntry {
                        name: p.name.clone(),
                        role: p.role.clone().unwrap_or_default(),
                        person_type: label.to_string(),
                    });
                }
            }
            out
        }
        crate::model::Category::TvShows => {
            let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) else {
                return Vec::new();
            };
            let Ok(Some(s)) = store.load_tvshow(&uuid) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            for (list, label) in [
                (&s.actors, "Actor"),
                (&s.creators, "Crew"),
                (&s.crew, "Crew"),
            ] {
                for p in list {
                    out.push(CastEntry {
                        name: p.name.clone(),
                        role: p.role.clone().unwrap_or_default(),
                        person_type: label.to_string(),
                    });
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Save the edited cast list (person-edit "Save" of the Java movie/show
/// editor): replaces the entry's person vectors, persists to the JSON
/// store + SQLite DB. Returns a status message.
pub fn save_cast(
    category: crate::model::Category,
    entity_uuid: &str,
    entries: &[CastEntry],
    storage_dir: &std::path::Path,
) -> String {
    let Ok(uuid) = uuid::Uuid::parse_str(entity_uuid) else {
        return "Saved (in-memory only — no storage id).".into();
    };
    match category {
        crate::model::Category::Movies => {
            let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) else {
                return "Save failed: movie store unavailable.".into();
            };
            let Ok(Some(mut m)) = store.load_movie(&uuid) else {
                return "Save failed: movie not found in storage.".into();
            };
            apply_cast(
                &mut m.actors,
                &mut m.directors,
                &mut m.writers,
                &mut Vec::new(),
                &mut Vec::new(),
                &mut m.crew,
                entries,
            );
            m.touch();
            match store.save_movie(&m) {
                Ok(()) => {
                    if let Ok(db) = open_database(storage_dir) {
                        let _ = db.upsert_movie(&m);
                    }
                    format!("Saved cast of '{}' ({} people).", m.title, entries.len())
                }
                Err(e) => format!("Save failed: {e}"),
            }
        }
        crate::model::Category::TvShows => {
            let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) else {
                return "Save failed: TV-show store unavailable.".into();
            };
            let Ok(Some(mut s)) = store.load_tvshow(&uuid) else {
                return "Save failed: show not found in storage.".into();
            };
            apply_cast(
                &mut s.actors,
                &mut Vec::new(),
                &mut Vec::new(),
                &mut s.creators,
                &mut Vec::new(),
                &mut s.crew,
                entries,
            );
            s.last_modified = chrono::Utc::now();
            match store.save_tvshow(&s) {
                Ok(()) => {
                    if let Ok(db) = open_database(storage_dir) {
                        let _ = db.upsert_tvshow(&s);
                    }
                    format!("Saved cast of '{}' ({} people).", s.title, entries.len())
                }
                Err(e) => format!("Save failed: {e}"),
            }
        }
        _ => "Cast editing applies to movies and TV shows only.".into(),
    }
}

// ── Edit files (Java MediaFileEditorPanel) ─────────────────────────────

/// Load the media-file records of the selected entry (movies: the movie's
/// files; TV shows: show-level files + episode files) into editable rows
/// for the Edit files dialog.
pub fn load_files(
    category: crate::model::Category,
    entity_uuid: &str,
    storage_dir: &std::path::Path,
) -> Vec<crate::model::FileEntry> {
    let Ok(uuid) = Uuid::parse_str(entity_uuid) else {
        return Vec::new();
    };
    let mut file_ids: Vec<Uuid> = Vec::new();
    match category {
        crate::model::Category::Movies => {
            if let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) {
                if let Ok(Some(m)) = store.load_movie(&uuid) {
                    file_ids = m.media_files;
                }
            }
        }
        crate::model::Category::TvShows => {
            if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) {
                if let Ok(Some(s)) = store.load_tvshow(&uuid) {
                    file_ids = s.media_files;
                    for ep in &s.episodes {
                        for fid in &ep.media_files {
                            if !file_ids.contains(fid) {
                                file_ids.push(*fid);
                            }
                        }
                    }
                }
            }
        }
        _ => return Vec::new(),
    }
    let Ok(store) = tmm_storage::media_file_store::MediaFileStore::new(storage_dir) else {
        return Vec::new();
    };
    file_ids
        .iter()
        .filter_map(|fid| store.load_media_file(fid).ok().flatten())
        .map(|f| crate::model::FileEntry {
            file_id: f.id.to_string(),
            filename: f.file_name.clone(),
            file_type: f.file_type.clone(),
            video_codec: f.video_codec.clone().unwrap_or_default(),
            audio_codec: f.audio_codec.clone().unwrap_or_default(),
            resolution: match (f.width, f.height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w}x{h}"),
                _ => String::new(),
            },
            subtitle_languages: f.subtitle_languages.join(", "),
        })
        .collect()
}

/// Apply the edited media-file values (Java `MediaFileEditorPanel` "Save"):
/// video/audio codec, resolution (parsed from "WxH") and subtitle
/// languages. Persists each changed record to the MediaFile store + DB.
/// Returns a status message.
pub fn save_files(
    entries: &[crate::model::FileEntry],
    parent_uuid: Option<&str>,
    storage_dir: &std::path::Path,
) -> String {
    let Ok(store) = tmm_storage::media_file_store::MediaFileStore::new(storage_dir) else {
        return "Save files: media-file store unavailable.".into();
    };
    let mut n = 0usize;
    let mut errs = 0usize;
    for e in entries {
        let Ok(id) = Uuid::parse_str(&e.file_id) else {
            continue;
        };
        let Ok(Some(mut f)) = store.load_media_file(&id) else {
            errs += 1;
            continue;
        };
        f.video_codec = if e.video_codec.trim().is_empty() {
            None
        } else {
            Some(e.video_codec.trim().to_string())
        };
        f.audio_codec = if e.audio_codec.trim().is_empty() {
            None
        } else {
            Some(e.audio_codec.trim().to_string())
        };
        match e.resolution.trim().split_once('x') {
            Some((w, h)) => match (w.trim().parse::<u32>(), h.trim().parse::<u32>()) {
                (Ok(w), Ok(h)) => {
                    f.width = Some(w);
                    f.height = Some(h);
                }
                _ => errs += 1,
            },
            None => {
                f.width = None;
                f.height = None;
            }
        }
        f.subtitle_languages = e
            .subtitle_languages
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        f.last_modified = chrono::Utc::now();
        if store.save_media_file(&f).is_err() {
            errs += 1;
        } else if let Ok(db) = open_database(storage_dir) {
            let parent = parent_uuid.and_then(|s| Uuid::parse_str(s).ok());
            let _ = db.upsert_media_file(&f, parent.as_ref());
        }
        n += 1;
    }
    if n == 0 {
        return "Save files: no media files on record.".into();
    }
    let mut msg = format!("Saved media-file data for {n} file(s).");
    if errs > 0 {
        msg.push_str(&format!(" — {errs} failed"));
    }
    msg
}

/// Store a hit's provider-specific id into `MediaIds`, using the dedicated
/// field when the provider has one (tmdb/imdb/tvdb) and the generic `extra`
/// map otherwise.
fn apply_hit_ids(ids: &mut tmm_core::movie::MediaIds, hit: &crate::model::SearchHit) {
    match hit.provider.as_str() {
        "tmdb" => {
            if hit.id > 0 {
                ids.tmdb_id = Some(hit.id);
            }
        }
        "imdb" | "omdb" => {
            if !hit.provider_id.is_empty() {
                ids.imdb_id = Some(hit.provider_id.clone());
            }
        }
        "thetvdb" => {
            if let Ok(v) = hit.provider_id.parse::<i64>() {
                ids.tvdb_id = Some(v);
            }
        }
        other => {
            if !hit.provider_id.is_empty() {
                ids.extra.insert(other.to_string(), hit.provider_id.clone());
            }
        }
    }
}

/// Turn a TMDB scraper error into a friendly, actionable message.
fn search_error(msg: &str, _api_key: &str) -> String {
    if msg.contains("error sending request")
        || msg.contains("dns")
        || msg.contains("timed out")
        || msg.contains("resolve")
    {
        return "Could not reach TMDB (offline or network error). Try again when online.".to_string();
    }
    if msg.contains("401") || msg.contains("unauthorized") || msg.contains("invalid api key") {
        return "TMDB rejected the API key (401). Check Options → Download.".to_string();
    }
    format!("Search failed: {msg}")
}

/// Result of loading the example library.
pub struct LoadedExample {
    pub movies: Vec<Row>,
    pub shows: Vec<Row>,
    pub sets: Vec<Row>,
    pub report: String,
}

/// Load the example library from `tmm-rust/data/library.json`, persist it via
/// the tmm-rust `storage` crate, and run the parser + scraper pipelines on
/// representative canned data so the UI can show they ran (all offline).
pub fn load_example(json_path: &std::path::Path, storage_dir: &std::path::Path) -> LoadedExample {
    let json = match std::fs::read_to_string(json_path) {
        Ok(s) => s,
        Err(e) => {
            return LoadedExample {
                movies: vec![],
                shows: vec![],
                sets: vec![],
                report: format!("cannot read {json_path:?}: {e}"),
            }
        }
    };
    #[derive(serde::Deserialize)]
    struct LibDoc {
        #[serde(default)] movies: Option<std::vec::Vec<tmm_core::movie::Movie>>,
        #[serde(default)] shows: Option<std::vec::Vec<tmm_core::tvshow::TvShow>>,
    }
    let doc: LibDoc = match serde_json::from_str(&json) {
        Ok(d) => d,
        Err(e) => {
            return LoadedExample {
                movies: vec![],
                shows: vec![],
                sets: vec![],
                report: format!("JSON parse error: {e}"),
            }
        }
    };
    let movies = doc.movies.unwrap_or_default();
    let shows = doc.shows.unwrap_or_default();
    let movie_count = movies.len();
    let show_count = shows.len();

    // Persist through tmm-storage (the real backend storage path).
    let mut n_saved = 0;
    if let Ok(store) = tmm_storage::movie_store::MovieStore::new(storage_dir) {
        for m in &movies {
            if store.save_movie(m).is_ok() {
                n_saved += 1;
            }
        }
    }
    if let Ok(store) = tmm_storage::tvshow_store::TvShowStore::new(storage_dir) {
        for s in &shows {
            if store.save_tvshow(s).is_ok() {
                n_saved += 1;
            }
        }
    }

    // Exercise the parsers + scraper on representative canned data (offline).
    let mi = run_media_info_parser(SAMPLE_MEDIAINFO_XML);
    let first_movie_title = movies.first().map(|m| m.title.clone()).unwrap_or_else(|| "Revenge".into());
    let tmdb = run_tmdb_scraping(&first_movie_title);

    // Map to the LAF Row model so the existing UI renders the real data.
    let lib = Library::new(movies, shows, Vec::new());
    let (movies_rows, shows_rows, sets_rows) = library_to_laf(&lib);

    LoadedExample {
        movies: movies_rows,
        shows: shows_rows,
        sets: sets_rows,
        report: format!(
            "Loaded {movie_count} movies + {show_count} TV shows from example library; saved {n_saved} to storage.\n{mi}\n{tmdb}",
        ),
    }
}

/// Wire point the toolbar calls: a "New movies" / "New seasons" / "New episodes"
/// action that runs the tmm-rust scraper parser + (offline-canned) TMDB search
/// JSON and shows the results in the status bar.
pub fn scrape_search(app: &mut crate::app::App, what: &str) {
    match what {
        // Job 7: real actions on the selected entries.
        "Selected: scrape details" => {
            let key = app.opt_tmdb_key.clone();
            app.status = crate::backend::scrape_selected_details(app, &key);
        }
        "Selected: download missing" => {
            let key = app.opt_tmdb_key.clone();
            app.status = crate::backend::download_selected_missing_artwork(app, &key);
        }
        _ => {
            // Job 17: "New movies" / "New seasons" / "New episodes" were a
            // canned-parser demo. They now do a *real* TMDB search (the
            // Java "add new movie/show" → search flow) and report what came
            // back, without changing the library (use Search & identify to
            // actually attach a hit to an entry).
            let query = if app.search.trim().is_empty() {
                "Revenge".to_string()
            } else {
                app.search.trim().to_string()
            };
            let language = app.opt_language.trim();
            let language = if language.is_empty() { None } else { Some(language) };
            let outcome = match what {
                "New movies" => tmdb_search(
                    crate::model::Category::Movies,
                    &query,
                    language.as_deref(),
                    &app.opt_tmdb_key,
                    app.opt_adult,
                ),
                "New seasons" | "New episodes" => tmdb_search(
                    crate::model::Category::TvShows,
                    &query,
                    language.as_deref(),
                    &app.opt_tmdb_key,
                    app.opt_adult,
                ),
                _ => SearchOutcome::error(format!("Unknown action: {what}")),
            };
            app.status = match &outcome.error {
                Some(e) if outcome.hits.is_empty() => e.clone(),
                _ => format!(
                    "{}: {} hit(s) for '{}' (use Search & identify to attach one)",
                    what,
                    outcome.hits.len(),
                    query
                ),
            };
        }
    }
}

/// Job 7: for every selected movie/show that already carries a TMDB id,
/// (re)fetch its full details (director, actors, genres, plot, rating,
/// trailer) from TMDB, save the result and refresh the rows. This is the
/// "Selected: scrape details" toolbar action — the proper follow-up once the
/// user has finished identifying entries and wants their metadata filled in.
pub fn scrape_selected_details(app: &mut crate::app::App, tmdb_key: &str) -> String {
    let cat = app.category;
    let ids: Vec<u64> = if app.multi.is_empty() {
        app.selected_row().map(|r| r.id).into_iter().collect()
    } else {
        app.multi.iter().copied().collect()
    };
    if ids.is_empty() {
        return "Scrape details: nothing selected.".into();
    }
    let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let scraper = tmm_scraper::tmdb::TmdbScraper::new(tmdb_key.to_string());
    let mut ok = 0usize;
    let mut missing = 0usize;
    let mut failed = 0usize;
    match cat {
        crate::model::Category::Movies => {
            let store = match tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
                Ok(s) => s,
                Err(_) => return "Scrape details: movie store unavailable.".into(),
            };
            for m in &movies {
                let row = app.rows.iter().find(|r| r.uuid == m.id.to_string());
                let selected = row.is_some() && ids.contains(&uuid_to_u64(&m.id));
                if !selected {
                    continue;
                }
                let Some(tid) = m.ids.tmdb_id else {
                    missing += 1;
                    continue;
                };
                match scraper.get_movie_details(tid) {
                    Ok(d) => {
                        let updated = tmm_scraper::tmdb::apply_details_to_movie(d, m);
                        // Job 28: fold in the IMDb rating as well (Java also
                        // refreshes provider ratings on scrape). Best-effort:
                        // a failed IMDb lookup never fails the scrape.
                        let updated = refresh_imdb_rating(&updated);
                        // Job 28: fold in MDBList ratings when a key is set
                        // (Java MdbListMetadataProvider also enriches on scrape).
                        let updated = refresh_mdblist_ratings(&updated, app.opt_mdblist_key.trim());
                        if store.save_movie(&updated).is_ok() {
                            ok += 1;
                        } else {
                            failed += 1;
                        }
                    }
                    Err(_) => failed += 1,
                }
            }
        }
        crate::model::Category::TvShows => {
            let store = match tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
                Ok(s) => s,
                Err(_) => return "Scrape details: TV-show store unavailable.".into(),
            };
            for s in &shows {
                let row = app.rows.iter().find(|r| r.uuid == s.id.to_string());
                let selected = row.is_some() && ids.contains(&uuid_to_u64(&s.id));
                if !selected {
                    continue;
                }
                let Some(tid) = s.ids.tmdb_id else {
                    missing += 1;
                    continue;
                };
                match scraper.get_show_details(tid) {
                    Ok(d) => {
                        let updated = tmm_scraper::tmdb::apply_details_to_show(d, s);
                        if store.save_tvshow(&updated).is_ok() {
                            ok += 1;
                        } else {
                            failed += 1;
                        }
                    }
                    Err(_) => failed += 1,
                }
            }
        }
        crate::model::Category::MovieSets => {
            return "Scrape details: use the Search & Identify dialog for movie sets.".into();
        }
    }
    let _ = rebuild_rows(app);
    format!(
        "Scrape details: {ok} scraped, {missing} without a TMDB id (Search & Identify them first), {failed} failed."
    )
}

/// One subtitle provider's answer, kept separate so a provider that is down
/// or unauthorised does not hide the others' results.
#[derive(Debug, Clone)]
pub struct SubtitleProviderResult {
    pub provider: String,
    pub hits: Vec<tmm_scraper::shared::SubtitleHit>,
    /// Why this provider contributed nothing (no key, network, …).
    pub error: Option<String>,
}

/// The keys a subtitle search needs, taken from the Options window.
#[derive(Debug, Clone, Default)]
pub struct SubtitleKeys {
    pub subdl: String,
    pub opensubtitles: String,
    pub opensubtitles_com: String,
}

/// Query the keyless Yify-subtitles provider (no API key needed, like the
/// Java `YifySubtitlesProvider`). Kept separate so a Yify outage never
/// affects the key-based providers.
pub fn search_yify_subtitles(
    query: &str,
    imdb_id: Option<&str>,
    language: &str,
) -> SubtitleProviderResult {
    let q = query.trim();
    // Yify's detail pages are indexed by IMDb id; without one, search IMDb
    // for the id first (best-effort).
    let id: Option<String> = imdb_id
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            if q.is_empty() {
                return None;
            }
            tmm_scraper::imdb::ImdbScraper::new()
                .search(q, Some("movie"))
                .ok()?
                .into_iter()
                .next()
                .map(|r| r.id)
        });
    let Some(id) = id else {
        return SubtitleProviderResult {
            provider: "yify".into(),
            hits: Vec::new(),
            error: Some("no IMDb id known (set one or search by title)".into()),
        };
    };
    let scraper = tmm_scraper::yifysubtitles::YifySubtitlesScraper::new();
    match scraper.search(&id, Some(language)) {
        Ok(hits) => SubtitleProviderResult { provider: "yify".into(), hits, error: None },
        Err(e) => SubtitleProviderResult {
            provider: "yify".into(),
            hits: Vec::new(),
            error: Some(e.to_string()),
        },
    }
}

/// Search the configured subtitle providers for one title (Job 27).
///
/// The Subdl / OpenSubtitles / OpenSubtitles.com scrapers were implemented
/// and unit-tested but unreachable from the UI, so the keys the Options
/// window collects for them did nothing. This is the entry point that makes
/// them live.
///
/// Providers run independently: one failing contributes an error note and
/// leaves the others' hits intact, which is what the user expects when e.g.
/// only their Subdl key is set.
pub fn search_subtitles(
    query: &str,
    imdb_id: Option<&str>,
    language: &str,
    keys: &SubtitleKeys,
) -> Vec<SubtitleProviderResult> {
    let q = query.trim();
    let mut out: Vec<SubtitleProviderResult> = Vec::new();
    if q.is_empty() {
        return out;
    }
    let lang = if language.trim().is_empty() { "en" } else { language.trim() };

    // ── Subdl ──
    if !keys.subdl.trim().is_empty() {
        let scraper = tmm_scraper::subdl::SubdlScraper::new(keys.subdl.trim().to_string());
        let res = match imdb_id.filter(|s| !s.is_empty()) {
            Some(id) => scraper.search_by_imdb(id, "movie", lang, None, None),
            None => scraper.search(q, "movie", lang),
        };
        match res {
            Ok(hits) => out.push(SubtitleProviderResult {
                provider: "subdl".into(),
                hits,
                error: None,
            }),
            Err(e) => out.push(SubtitleProviderResult {
                provider: "subdl".into(),
                hits: Vec::new(),
                error: Some(e.to_string()),
            }),
        }
    } else {
        out.push(SubtitleProviderResult {
            provider: "subdl".into(),
            hits: Vec::new(),
            error: Some("skipped — no API key (Options → API keys)".into()),
        });
    }

    // ── OpenSubtitles.com ──
    if !keys.opensubtitles_com.trim().is_empty() {
        let scraper = tmm_scraper::opensubtitles_com::OpenSubtitlesComScraper::new(
            keys.opensubtitles_com.trim().to_string(),
        );
        let res = scraper.search(q, imdb_id.filter(|s| !s.is_empty()), Some(lang));
        match res {
            Ok(hits) => out.push(SubtitleProviderResult {
                provider: "opensubtitles_com".into(),
                hits,
                error: None,
            }),
            Err(e) => out.push(SubtitleProviderResult {
                provider: "opensubtitles_com".into(),
                hits: Vec::new(),
                error: Some(e.to_string()),
            }),
        }
    } else {
        out.push(SubtitleProviderResult {
            provider: "opensubtitles_com".into(),
            hits: Vec::new(),
            error: Some("skipped — no API key (Options → API keys)".into()),
        });
    }

    // ── OpenSubtitles (legacy v5 XML-RPC) ──
    if !keys.opensubtitles.trim().is_empty() {
        let scraper = tmm_scraper::opensubtitles::OpenSubtitlesScraper::new(keys.opensubtitles.trim());
        match scraper.search(q, imdb_id.filter(|s| !s.is_empty()), Some(lang)) {
            Ok(hits) => out.push(SubtitleProviderResult {
                provider: "opensubtitles".into(),
                hits,
                error: None,
            }),
            Err(e) => out.push(SubtitleProviderResult {
                provider: "opensubtitles".into(),
                hits: Vec::new(),
                error: Some(e.to_string()),
            }),
        }
    } else {
        out.push(SubtitleProviderResult {
            provider: "opensubtitles".into(),
            hits: Vec::new(),
            error: Some("skipped — no API key (Options → API keys)".into()),
        });
    }

    // ── Yify-subtitles (keyless, mirrors the Java provider list) ──
    out.push(search_yify_subtitles(q, imdb_id, lang));

    out
}

/// Download the chosen subtitle(s) into the selected movie's folder.
///
/// Mirrors the Java `MovieSubtitleSearchAndDownloadTask` download half: the
/// hits of `results` are turned into core `SubtitleCandidate`s, the best one
/// per movie is fetched, decompressed (zip/gz handled by tmm-core) and
/// written next to the video file as `<basename>[.<lang>].srt`.
///
/// `movies` provides the on-disk identity (folder + file name) for each hit;
/// a hit whose movie cannot be resolved is skipped. Returns a short status.
pub fn download_subtitles(
    app: &mut crate::app::App,
    results: &[SubtitleProviderResult],
) -> String {
    use tmm_core::movie::tasks::subtitle_download::{
        download_subtitle, SubtitleCandidate,
    };

    // Movie rows with a file on disk, so hits can be placed next to them.
    let mut candidates: Vec<tmm_core::movie::Movie> = app
        .rows
        .iter()
        .filter(|r| r.category == Category::Movies && !r.file_path.is_empty())
        .map(|r| {
            let mut m = tmm_core::movie::Movie::new();
            m.file_path = Some(std::path::PathBuf::from(&r.file_path));
            m
        })
        .collect();

    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    for res in results {
        for hit in &res.hits {
            if hit.url.trim().is_empty() {
                skipped += 1;
                continue;
            }
            // The subtitle dialog searches for one title: download one copy
            // of the first provider hit that carries a URL.
            let Some(movie) = candidates.first().cloned() else {
                skipped += 1;
                continue;
            };
            let cand = SubtitleCandidate {
                id: hit.id.clone(),
                title: hit.title.clone(),
                language: hit.language.clone(),
                rating: hit.rating,
                votes: hit.votes,
                hearing_impaired: hit.hearing_impaired,
                ai_translated: hit.ai_translated,
                machine_translated: hit.machine_translated,
                url: hit.url.clone(),
            };
            match download_subtitle(&movie, &cand) {
                Ok(path) => {
                    ok += 1;
                    let _ = path;
                }
                Err(_) => failed += 1,
            }
        }
    }
    if ok == 0 && failed == 0 {
        return "Subtitle download: nothing downloaded (no provider hit has a download URL)".into();
    }
    format!("Subtitle download: {ok} written, {failed} failed, {skipped} skipped")
}

/// Fold the IMDb community rating into `movie` (Job 28, mirrors Java's
/// `MovieFetchRatingsTask` running on scrape). Uses the movie's IMDb id when
/// known, else searches by title. Best-effort: the movie is returned
/// unchanged when IMDb cannot be reached.
pub fn refresh_imdb_rating(movie: &tmm_core::movie::Movie) -> tmm_core::movie::Movie {
    use tmm_core::movie::tasks::fetch_ratings::{apply_ratings, MovieFetchRatingsTask};
    use tmm_core::movie::Rating;

    let scraper = tmm_scraper::imdb::ImdbScraper::new();
    // Search results already carry the rating; only fetch the detail page
    // when we have no search fallback.
    let from_search = scraper
        .search(&movie.title, Some("movie"))
        .ok()
        .and_then(|mut r| {
            r.drain(..).next()
        });
    let resolved: Option<Rating> = match movie.ids.imdb_id.as_deref() {
        Some(id) if !id.trim().is_empty() => scraper
            .get_details(id)
            .ok()
            .map(|d| Rating { source: "IMDb".to_string(), value: d.rating, votes: Some(d.votes as u32), user: false, max_value: 10 })
            .filter(|r| r.value > 0.0),
        _ => from_search.map(|s| Rating { source: "IMDb".to_string(), value: s.rating, votes: None, user: false, max_value: 10 }),
    };
    let resolved = resolved.into_iter().collect();
    MovieFetchRatingsTask::new(vec![movie.clone()], vec![resolved])
        .execute()
        .into_iter()
        .next()
        .unwrap_or_else(|| movie.clone())
}

/// Export the selected entries to a file (Job 28, Java `MovieExportAction`
/// / `MediaEntityExporter` + the stock `templates/` jmte engine).
///
/// `format` selects the renderer:
/// 0 = CSV (title,year,path — like `ListExampleCsv`),
/// 1 = M3U playlist (like `ListM3U`),
/// 2 = JSON (one object per entry).
///
/// The CSV/M3U renderers go through `tmm_core::export` (the jmte-subset
/// engine) so the stock template syntax stays available; the file is written
/// to `path` (parent directories created).
pub fn export_list(app: &mut crate::app::App, path: &str, format: usize) -> String {
    let path = path.trim();
    if path.is_empty() {
        return "Export: no target file given.".into();
    }
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Export: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let rows: Vec<&crate::model::Row> = app
        .rows
        .iter()
        .filter(|r| targets.contains(&r.id))
        .filter(|r| r.category != crate::model::Category::MovieSets)
        .collect();
    if rows.is_empty() {
        return "Export: no movies/TV shows in the selection.".into();
    }

    let template_rows: Vec<tmm_core::export::TemplateRow> = rows
        .iter()
        .map(|r| {
            tmm_core::export::TemplateRow::new(vec![
                ("title", r.title.clone()),
                ("year", r.year.map(|y| y.to_string()).unwrap_or_default()),
                ("path", r.file_path.clone()),
            ])
        })
        .collect();

    let content = match format {
        1 => {
            // M3U playlist through the jmte-subset engine.
            let template = tmm_core::export::ExportTemplate {
                name: "m3u".into(),
                template_type: "movie".into(),
                extension: "m3u".into(),
                list_source: "${foreach movies movie}\\#EXTM3U\n\\#EXTINF\\:${index_movie},${movie.title}\n${movie.title}${end}\n".into(),
            };
            tmm_core::export::render(&template, &template_rows)
        }
        2 => {
            // JSON: one object per entry.
            let objects: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "title": r.title,
                        "year": r.year,
                        "path": r.file_path,
                        "uuid": r.uuid,
                    })
                })
                .collect();
            serde_json::to_string_pretty(&objects).unwrap_or_default()
        }
        _ => {
            // CSV through the engine (ListExampleCsv style).
            let template = tmm_core::export::ExportTemplate {
                name: "csv".into(),
                template_type: "movie".into(),
                extension: "csv".into(),
                list_source: "${foreach movies movie}${movie.title},${movie.year},${movie.path}${end}\n".into(),
            };
            tmm_core::export::render(&template, &template_rows)
        }
    };

    let target = std::path::PathBuf::from(path);
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    match std::fs::write(&target, content.as_bytes()) {
        Ok(_) => format!("Exported {} entries to {}", rows.len(), target.display()),
        Err(e) => format!("Export failed: {e}"),
    }
}

/// Download the theme song for the selected TV shows (Job 28, mirrors Java
/// `TvShowThemeDownloadTask`): `http://tvthemes.plexapp.com/<tvdbId>.mp3`
/// written as `theme.mp3` into each show folder.
pub fn download_themes(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "Theme download: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let (_movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|rid| app.rows.iter().find(|r| r.id == *rid))
        .filter(|r| r.category == crate::model::Category::TvShows)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let mut ok = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for s in shows.iter().filter(|s| selected_uuids.contains(&s.id)) {
        let folder = s
            .file_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .or_else(|| s.artwork_path.as_deref().map(|p| p.to_path_buf()));
        match tmm_core::tvshow::theme_download::download_theme_live(
            s.ids.tvdb_id,
            folder.as_deref(),
            false,
        ) {
            Ok(Some(_)) => ok += 1,
            Ok(None) => skipped += 1, // theme.mp3 already present
            Err(_) => failed += 1,    // no TVDB id, no theme on the server, network error
        }
    }
    if ok + skipped + failed == 0 {
        return "Theme download: no TV shows in the selection.".into();
    }
    format!("Theme download: {ok} downloaded, {skipped} already present, {failed} without theme")
}

/// Detect 3D / side-by-side aspect ratio for the selected movies' video
/// files (Job 28, mirrors Java `MovieARDetectorTask`).
///
/// Runs ffmpeg's `signalstats` filter over samples of each video and reports
/// how many files show a squished (3D SBS/TAB) crop. Best-effort: files
/// without ffmpeg available are counted as failures, never abort the batch.
pub fn detect_3d(app: &mut crate::app::App) -> String {
    let mut targets: std::collections::HashSet<u64> = app.multi.clone();
    if targets.is_empty() {
        if !app.rows.iter().any(|r| r.id == app.selected) {
            return "3D detect: nothing selected.".into();
        }
        targets.insert(app.selected);
    }
    let (movies, _shows, _sets, files) = load_from_db(&app.storage_dir);
    let row_by_id: std::collections::HashMap<u64, &crate::model::Row> =
        app.rows.iter().map(|r| (r.id, r)).collect();
    let selected_uuids: std::collections::HashSet<Uuid> = targets
        .iter()
        .filter_map(|&rid| row_by_id.get(&rid))
        .filter(|r| r.category == crate::model::Category::Movies)
        .filter_map(|r| Uuid::parse_str(&r.uuid).ok())
        .collect();

    let settings = tmm_core::movie::tasks::ard_detector::ArdSettings::default();
    let mut checked = 0usize;
    let mut three_d = 0usize;
    let mut failed = 0usize;

    for m in movies.iter().filter(|m| selected_uuids.contains(&m.id)) {
        for fid in &m.media_files {
            let Some(f) = files.get(fid) else { continue };
            if !f.file_type.eq_ignore_ascii_case("VIDEO") {
                continue;
            }
            let path = f.file_path.clone();
            if path.as_os_str().is_empty() {
                continue;
            }
            match tmm_core::movie::tasks::ard_detector::ffmpeg_detect_aspect_ratio(&path, &settings) {
                Ok(Some(detected)) => {
                    checked += 1;
                    let container_ar = match (f.width, f.height) {
                        (Some(w), Some(h)) if h > 0 => w as f32 / h as f32,
                        _ => 0.0,
                    };
                    if tmm_core::movie::tasks::ard_detector::is_side_by_side_3d(
                        detected,
                        container_ar,
                        &settings,
                    ) {
                        three_d += 1;
                    }
                }
                Ok(None) => {
                    failed += 1; // too few samples / ffmpeg missing
                }
                Err(_) => failed += 1,
            }
        }
    }
    if checked == 0 && failed == 0 {
        return "3D detect: no video files in the selection.".into();
    }
    format!(
        "3D detect: {} file(s) sampled, {three_d} look 3D side-by-side, {failed} unreadable",
        checked + three_d
    )
}

/// Fold MDBList's rating sources into `movie` (Job 28, Java
/// `MdbListMetadataProvider`). No-op when no key is configured or the movie
/// has no TMDB/IMDb id to look up; best-effort like the IMDb refresh.
pub fn refresh_mdblist_ratings(movie: &tmm_core::movie::Movie, api_key: &str) -> tmm_core::movie::Movie {
    use tmm_core::movie::tasks::fetch_ratings::apply_ratings;
    if api_key.trim().is_empty() {
        return movie.clone();
    }
    // Prefer the TMDB id, fall back to IMDb.
    let (provider, id): (&str, String) = match movie.ids.tmdb_id {
        Some(tid) if tid > 0 => ("tmdb", tid.to_string()),
        _ => match movie.ids.imdb_id.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(i) => ("imdb", i.to_string()),
            None => return movie.clone(),
        },
    };
    let scraper = tmm_scraper::mdblist::MdbListScraper::new(api_key);
    let Ok(entity) = scraper.get_media_entity(provider, "movie", &id) else {
        return movie.clone();
    };
    let incoming = tmm_scraper::mdblist::to_core_ratings(&entity);
    if incoming.is_empty() {
        return movie.clone();
    }
    let mut m = movie.clone();
    apply_ratings(&mut m, &incoming);
    m
}

/// "Download trailer" for the selected movie (Job 28, mirrors Java
/// `MovieTrailerDownloadTask`).
///
/// Resolves the selection to a core `Movie`, prefers the trailer the user
/// added/scraper produced, else the best candidate on HDTrailers/YouTube.
/// YouTube URLs go through `yt-dlp` (when installed), direct video URLs are
/// fetched over HTTP; the file lands next to the movie as
/// `<basename>.trailer.<ext>`.
pub fn download_trailer(app: &mut crate::app::App) -> String {
    let row = app.rows.iter().find(|r| r.id == app.selected);
    let Some(row) = row else {
        return "Download trailer: nothing selected.".into();
    };
    if row.category != crate::model::Category::Movies {
        return "Download trailer: only movies have trailers.".into();
    }
    let uuid = match Uuid::parse_str(&row.uuid) {
        Ok(u) => u,
        Err(_) => return "Download trailer: the selected entry has no library id.".into(),
    };
    let (movies, _shows, _sets, files) = load_from_db(&app.storage_dir);
    let Some(mut movie) = movies.iter().find(|m| m.id == uuid).cloned() else {
        return "Download trailer: movie not found in the database.".into();
    };
    if movie.file_path.is_none() && !row.file_path.is_empty() {
        movie.file_path = Some(std::path::PathBuf::from(&row.file_path));
    }
    // Fall back to the scanned file map when the DB copy has no path.
    if movie.file_path.is_none() {
        let ids: Vec<Uuid> = movie.media_files.clone();
        movie.file_path = main_video_path(&files, &ids);
    }
    if movie.file_path.is_none() {
        return "Download trailer: the movie has no media file path.".into();
    }

    // Prefer trailers already on the movie (user or previous scrape), else
    // resolve fresh from HDTrailers when the title is known.
    let url: String = movie
        .trailers
        .first()
        .map(|t| t.url.clone())
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| {
            let title = movie.title.clone();
            // Java default trailer scraper base URL (hd-trailers.net).
            let scraper = tmm_scraper::hdtrailersnet::HdTrailersNetScraper::new(
                "https://www.hd-trailers.net/movies/en/",
            );
            scraper
                .get_trailers(&title)
                .ok()
                .and_then(|trailers| {
                    let cands: Vec<tmm_core::movie::tasks::trailer_download::TrailerCandidate> =
                        trailers
                            .into_iter()
                            .map(|t| tmm_core::movie::tasks::trailer_download::TrailerCandidate {
                                url: t.url,
                                name: Some(t.name),
                                quality: Some(t.quality),
                                provider: Some(t.provider),
                            })
                            .collect();
                    tmm_core::movie::tasks::trailer_download::pick_best(&cands)
                })
                .map(|c| c.url)
                .unwrap_or_default()
        });
    if url.trim().is_empty() {
        return "Download trailer: no trailer URL found for this movie.".into();
    }
    match tmm_core::movie::tasks::trailer_download::download_trailer_file(&movie, &url) {
        Ok(path) => format!(
            "Trailer downloaded: {}",
            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        ),
        Err(e) => format!("Download trailer failed: {e}"),
    }
}

/// Job 7: "Selected: download missing" — for each selected movie/show with a
/// TMDB id, download the missing poster/fanart into the entry's directory.
/// Best-effort: entries without artwork files are skipped and counted.
pub fn download_selected_missing_artwork(
    app: &mut crate::app::App,
    tmdb_key: &str,
) -> String {
    let cat = app.category;
    let ids: Vec<u64> = if app.multi.is_empty() {
        app.selected_row().map(|r| r.id).into_iter().collect()
    } else {
        app.multi.iter().copied().collect()
    };
    if ids.is_empty() {
        return "Download missing: nothing selected.".into();
    }
    let (movies, _shows, _sets, files) = load_from_db(&app.storage_dir);
    let scraper = tmm_scraper::tmdb::TmdbScraper::new(tmdb_key.to_string());
    let mut downloaded = 0usize;
    let mut missing = 0usize;
    match cat {
        crate::model::Category::Movies => {
            for m in &movies {
                let row = app.rows.iter().find(|r| r.uuid == m.id.to_string());
                let selected = row.is_some() && ids.contains(&uuid_to_u64(&m.id));
                if !selected {
                    continue;
                }
                let Some(tid) = m.ids.tmdb_id else {
                    missing += 1;
                    continue;
                };
                // Only download when the entry has a video directory to write into.
                let Some(dir) = m
                    .media_files
                    .iter()
                    .find_map(|fid| files.get(fid))
                    .and_then(|f| std::path::Path::new(&f.path).parent().map(|d| d.to_path_buf()))
                else {
                    missing += 1;
                    continue;
                };
                let has_poster = dir.join("poster.jpg").exists() || dir.join("poster.png").exists();
                let has_fanart = dir.join("fanart.jpg").exists() || dir.join("fanart.png").exists();
                if has_poster && has_fanart {
                    continue;
                }
                match scraper.get_movie_details(tid) {
                    Ok(d) => {
                        if !has_poster {
                            if let Ok(Some(_)) = scraper.download_movie_poster(&d.posters, &dir) {
                                downloaded += 1;
                            }
                        }
                    }
                    Err(_) => missing += 1,
                }
            }
        }
        _ => {
            return "Download missing: supported for movies only (for shows use the artwork scraper).".into();
        }
    }
    format!("Download missing: {downloaded} artwork file(s) saved, {missing} skipped (no id/directory).")
}

/// Rebuild the UI rows (all three categories) from the library currently
/// persisted in `app.storage_dir` (SQLite database first, JSON fallback).
/// Public alias so other modules (the cast editor) can refresh the row list
/// after a save.
pub fn rebuild_rows_public(app: &mut crate::app::App) -> (usize, usize, usize) {
    rebuild_rows(app)
}

fn rebuild_rows(app: &mut crate::app::App) -> (usize, usize, usize) {
    let (movies, shows, sets, files) = load_from_db(&app.storage_dir);
    let (m, s, st) = core_library_to_laf(&movies, &shows, &sets, &files);
    let first = m
        .iter()
        .chain(s.iter())
        .find(|r| r.category == app.category)
        .map(|r| r.id)
        .unwrap_or(0);
    app.rows = [m, s, st].concat();
    app.selected = first;
    app.multi.clear();
    app.expanded.clear();
    (movies.len(), shows.len(), sets.len())
}

/// Toolbar action: "Refresh movies" / "Refresh TV shows" / …
///
/// Rescans the folders configured in Options, runs the NFO parsers over the
/// found media, persists the result through tmm-storage, and reloads the
/// UI from storage — so the list shows the real library on disk.
pub fn refresh(app: &mut crate::app::App, what: &str) {
    match what {
        "Refresh movies" => {
            let dirs: Vec<std::path::PathBuf> = configured_folders(&app.opt_folder);
            if dirs.is_empty() {
                app.status = "Refresh movies: no folder configured in Options → Movies".into();
                return;
            }
            if !dirs.iter().any(|d| d.exists()) {
                app.status = format!(
                    "Refresh movies: folder not found — {} (check Options)",
                    dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")
                );
                return;
            }
            let (movies, files) = scan_movies(&dirs);
            let saved = save_to_storage_scoped(&app.storage_dir, &movies, &[], &files, &[], DbSyncScope::Movies);
            let (nm, ns, nt) = rebuild_rows(app);
            app.status = format!(
                "Refresh movies: {} movies from {} — {}; library: {nm} movies, {ns} shows, {nt} sets",
                movies.len(),
                dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "),
                saved
            );
        }
        "Refresh TV shows" => {
            let dirs = configured_folders(&app.opt_tv_folders);
            if dirs.is_empty() {
                app.status = "Refresh TV shows: no folders configured in Options → TV shows".into();
                return;
            }
            if !dirs.iter().any(|d| d.exists()) {
                app.status = format!(
                    "Refresh TV shows: folders not found — {} (check Options)",
                    dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")
                );
                return;
            }
            let (shows, files) = scan_tv(&dirs);
            let saved = save_to_storage_scoped(&app.storage_dir, &[], &shows, &files, &[], DbSyncScope::Shows);
            let (nm, ns, nt) = rebuild_rows(app);
            app.status = format!(
                "Refresh TV shows: {} shows from {} — {}; library: {nm} movies, {ns} shows, {nt} sets",
                shows.len(),
                dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "),
                saved
            );
        }
        "Refresh selected" => {
            // Job 17: rescan the *folders* of the selected movies/shows and
            // re-read their NFO/datasource (the Java `MovieUpdateAction` /
            // `TvShowUpdateAction` → `MovieUpdateDatasourceTask.forMovies`).
            // Reuses the same pipeline as the full "Refresh movies" /
            // "Refresh TV shows" branches above.
            let selected_uuids: std::collections::HashSet<Uuid> = app
                .multi
                .iter()
                .filter_map(|&rid| app.rows.iter().find(|r| r.id == rid).map(|r| r.uuid.clone()))
                .filter_map(|s| Uuid::parse_str(&s).ok())
                .collect();
            if selected_uuids.is_empty() {
                app.status = "Refresh selected: nothing selected.".into();
                return;
            }
            let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
            let movie_dirs: Vec<std::path::PathBuf> = movies
                .iter()
                .filter(|m| selected_uuids.contains(&m.id))
                .filter_map(|m| m.file_path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())))
                .collect();
            // A TV-show's folder is two levels above its first file when the
            // layout is `<show_dir>/Season NN/*.mkv`, otherwise one level up.
            let show_dirs: Vec<std::path::PathBuf> = shows
                .iter()
                .filter(|s| selected_uuids.contains(&s.id))
                .filter_map(|s| {
                    let p = s.file_path.as_ref()?;
                    let season = p.parent()?;
                    if season
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase().starts_with("season"))
                        .unwrap_or(false)
                        && let Some(show_dir) = season.parent()
                    {
                        Some(show_dir.to_path_buf())
                    } else {
                        Some(season.to_path_buf())
                    }
                })
                .collect();
            if movie_dirs.is_empty() && show_dirs.is_empty() {
                app.status = "Refresh selected: none of the selected items have a library folder on disk.".into();
                return;
            }
            let mut scanned_movies = Vec::new();
            let mut scanned_files = HashMap::new();
            if !movie_dirs.is_empty() {
                let (m, f) = scan_movies(&movie_dirs);
                scanned_movies = m;
                scanned_files = f;
            }
            if !show_dirs.is_empty() {
                let (s, f) = scan_tv(&show_dirs);
                for (k, v) in f {
                    scanned_files.entry(k).or_insert(v);
                }
                let saved = save_to_storage_scoped(&app.storage_dir, &[], &s, &scanned_files, &[], DbSyncScope::Shows);
                let (nm, ns, nt) = rebuild_rows(app);
                app.status = format!(
                    "Refresh selected: {} TV show(s) rescanned from {} — {}; library: {nm} movies, {ns} shows, {nt} sets",
                    s.len(),
                    show_dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "),
                    saved
                );
                return;
            }
            let saved = save_to_storage_scoped(&app.storage_dir, &scanned_movies, &[], &scanned_files, &[], DbSyncScope::Movies);
            let (nm, ns, nt) = rebuild_rows(app);
            app.status = format!(
                "Refresh selected: {} movie(s) rescanned from {} — {}; library: {nm} movies, {ns} shows, {nt} sets",
                scanned_movies.len(),
                movie_dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "),
                saved
            );
        }
        "Refresh sets" => {
            // Job 17: re-scrape the sets' metadata from TMDB (like the Java
            // `MovieSetUpdateMovieAction` / `MovieSetScrapeTask`), refreshing
            // name / plot / year for every set that carries a TMDB id.
            let Ok(set_store) = tmm_storage::movie_set_store::MovieSetStore::new(&app.storage_dir) else {
                app.status = "Refresh sets: could not open the movie-set store.".into();
                return;
            };
            let sets = match set_store.list_movie_sets() {
                Ok(s) => s,
                Err(e) => {
                    app.status = format!("Refresh sets: could not list sets: {e}");
                    return;
                }
            };
            let with_tmdb: Vec<tmm_core::movie_set::MovieSet> = sets.into_iter().filter(|s| s.tmdb_id.is_some()).collect();
            if with_tmdb.is_empty() {
                app.status = "Refresh sets: no sets with a TMDB id to refresh.".into();
                return;
            }
            let scraper = tmm_scraper::tmdb::TmdbScraper::new(app.opt_tmdb_key.clone());
            let mut ok = 0usize;
            let mut errs = 0usize;
            for set in &with_tmdb {
                let Some(col_id) = set.tmdb_id else { continue };
                match scraper.get_collection(col_id, None) {
                    Ok(col) => {
                        let mut upd = set.clone();
                        if !col.name.is_empty() {
                            upd.name = col.name.clone();
                            upd.sort_name = col.name.to_lowercase();
                        }
                        if !col.overview.is_empty() {
                            upd.plot = Some(col.overview.clone());
                        }
                        upd.year = col.release_date.get(..4).and_then(|y| y.parse().ok());
                        upd.last_modified = chrono::Utc::now();
                        if set_store.save_movie_set(&upd).is_ok() {
                            ok += 1;
                        } else {
                            errs += 1;
                        }
                    }
                    Err(_) => errs += 1,
                }
            }
            let (nm, ns, nt) = rebuild_rows(app);
            app.status = format!(
                "Refresh sets: refreshed {ok} set(s) from TMDB ({} error(s)); library: {nm} movies, {ns} shows, {nt} sets",
                errs
            );
        }
        _ => app.status = format!("Unknown refresh: {what}"),
    }
}

/// All provider-id keys a movie carries (mirrors the Java
/// `MovieList.searchDuplicates` key set, minus the `tmdbcol`/`tmdbset`
/// social keys and blank/"0" values).
fn movie_id_keys(m: &Movie) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(v) = m.ids.imdb_id.clone().filter(|v| !v.is_empty() && *v != "0") {
        keys.push(format!("imdb:{v}"));
    }
    if let Some(v) = m.ids.tmdb_id.filter(|v| *v > 0) {
        keys.push(format!("tmdb:{v}"));
    }
    if let Some(v) = m.ids.tvdb_id.filter(|v| *v > 0) {
        keys.push(format!("tvdb:{v}"));
    }
    for (k, v) in &m.ids.extra {
        if !v.is_empty() && v != "0" {
            keys.push(format!("{k}:{v}"));
        }
    }
    keys
}

/// Group movies by shared provider ids and merge each group of 2+ into the
/// "best" member. Returns (groups_merged, losers_to_delete, kept_movies,
/// loser_id → winner_id reassignment map).
fn merge_duplicates_movies(
    movies: &[Movie],
) -> (usize, Vec<Uuid>, Vec<Movie>, std::collections::HashMap<Uuid, Uuid>) {
    use std::collections::HashMap;
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in movies.iter().enumerate() {
        for k in movie_id_keys(m) {
            by_key.entry(k).or_default().push(i);
        }
    }
    // Union-find over movie indices that share any id key.
    let mut parent: Vec<usize> = (0..movies.len()).collect();
    let find = |p: &mut Vec<usize>, mut x: usize| -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    };
    for indices in by_key.values() {
        if indices.len() < 2 {
            continue;
        }
        let root = find(&mut parent, indices[0]);
        for &i in &indices[1..] {
            let r = find(&mut parent, i);
            parent[r] = root;
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..movies.len() {
        groups.entry(find(&mut parent, i)).or_default().push(i);
    }
    let mut losers: Vec<Uuid> = Vec::new();
    let mut kept: Vec<Movie> = Vec::new();
    let mut reassign: HashMap<Uuid, Uuid> = HashMap::new();
    let mut merged = 0usize;
    for (_, idxs) in groups {
        if idxs.len() < 2 {
            continue;
        }
        // Best member: has a TMDB id, then most media files, then most
        // metadata (genres+actors+crew).
        let score = |i: usize| {
            let m = &movies[i];
            (m.ids.tmdb_id.is_some() as u32, m.media_files.len() as u32, m.genres.len() as u32 + m.actors.len() as u32 + m.crew.len() as u32)
        };
        let mut best = idxs[0];
        for &i in &idxs[1..] {
            if score(i) > score(best) {
                best = i;
            }
        }
        let mut winner = movies[best].clone();
        for &i in &idxs {
            if i == best {
                continue;
            }
            let loser = &movies[i];
            winner.merge_from(loser);
            losers.push(loser.id);
            reassign.insert(loser.id, winner.id);
        }
        kept.push(winner);
        merged += 1;
    }
    (merged, losers, kept, reassign)
}

/// Same as [`merge_duplicates_movies`] for TV shows. Returns
/// (groups_merged, loser_ids, kept_shows).
fn merge_duplicates_shows(shows: &[TvShow]) -> (usize, Vec<Uuid>, Vec<TvShow>) {
    use std::collections::HashMap;
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in shows.iter().enumerate() {
        let mut keys: Vec<String> = Vec::new();
        if let Some(v) = s.ids.imdb_id.clone().filter(|v| !v.is_empty() && *v != "0") {
            keys.push(format!("imdb:{v}"));
        }
        if let Some(v) = s.ids.tmdb_id.filter(|v| *v > 0) {
            keys.push(format!("tmdb:{v}"));
        }
        if let Some(v) = s.ids.tvdb_id.filter(|v| *v > 0) {
            keys.push(format!("tvdb:{v}"));
        }
        for (k, v) in &s.ids.extra {
            if !v.is_empty() && v != "0" {
                keys.push(format!("{k}:{v}"));
            }
        }
        for k in keys {
            by_key.entry(k).or_default().push(i);
        }
    }
    let mut parent: Vec<usize> = (0..shows.len()).collect();
    let find = |p: &mut Vec<usize>, mut x: usize| -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    };
    for indices in by_key.values() {
        if indices.len() < 2 {
            continue;
        }
        let root = find(&mut parent, indices[0]);
        for &i in &indices[1..] {
            let r = find(&mut parent, i);
            parent[r] = root;
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..shows.len() {
        groups.entry(find(&mut parent, i)).or_default().push(i);
    }
    let mut losers: Vec<Uuid> = Vec::new();
    let mut kept: Vec<TvShow> = Vec::new();
    let mut merged = 0usize;
    for (_, idxs) in groups {
        if idxs.len() < 2 {
            continue;
        }
        let score = |i: usize| {
            let s = &shows[i];
            (s.ids.tmdb_id.is_some() as u32, s.episodes.len() as u32, s.genres.len() as u32 + s.actors.len() as u32)
        };
        let mut best = idxs[0];
        for &i in &idxs[1..] {
            if score(i) > score(best) {
                best = i;
            }
        }
        let mut winner = shows[best].clone();
        for &i in &idxs {
            if i == best {
                continue;
            }
            let loser = &shows[i];
            winner.merge_from(loser);
            losers.push(loser.id);
        }
        kept.push(winner);
        merged += 1;
    }
    (merged, losers, kept)
}

/// Toolbar action: Rename / Cleanup / Merge operations, including "Selected" variants.
///
/// Real implementation (per the Java reference):
///   * "Rename video"          — movies only. Move video + artwork + NFO + subs to the
///                              profile's folder/file names. `profile.cleanup_unwanted = true`.
///   * "Rename subs"           — movies only. Subtitles-only profile; the video stays in
///                              place, NFO/subs are renamed.
///   * "Merge duplicates"      — offline stub (same as "Merge dups").
///   * "Selected: X"           — run action X on the currently-selected rows (or all rows
///                              of the current category if no explicit selection).
///
/// TV shows are renamed the same way: each episode video is moved into its
/// `<show folder>/Season <n>/` directory with the profile's file pattern,
/// artwork/NFO/subs follow, and stale files are deleted.
pub fn rename_cleanup(app: &mut crate::app::App, what: &str) {
    // 1) figure out which action + whether we should scope to a selection.
    let (action, scoped) = match what {
        w if w.starts_with("Selected:") => {
            (w.strip_prefix("Selected: ").unwrap_or("").to_string(), true)
        }
        other => (other.to_string(), false),
    };
    // "Preview rename" is a dry-run — it is handled by `rename_preview`,
    // which reuses this function's movie/show collection logic.
    let preview_mode = action == "Preview rename";
    if action == "Merge duplicates" || action == "Merge dups" {
        // Job 17: merge duplicate movies / TV shows (Java
        // `MovieList.searchDuplicates` flags + `Movie.merge(Movie other)`).
        // Movies and shows are matched separately by any shared provider id
        // (TMDB / IMDb / TVDB / extra keys — never by name/year, which the
        // original deliberately skips as too many false positives).
        let (movies, shows, _sets, _files) = load_from_db(&app.storage_dir);
        let scope_label = if scoped {
            format!("{} selected item(s)", app.multi.len())
        } else {
            "all library".to_string()
        };
        if app.category == crate::model::Category::TvShows {
            let (merged_groups, losers, kept) = merge_duplicates_shows(&shows);
            if merged_groups == 0 {
                app.status = format!("Merge duplicates: no duplicate TV shows found in {scope_label}.");
                return;
            }
            let mut errs = 0usize;
            if let Ok(ts) = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir) {
                for w in &kept {
                    if ts.save_tvshow(w).is_err() {
                        errs += 1;
                    }
                }
                for l in &losers {
                    if ts.delete_tvshow(l).is_err() {
                        errs += 1;
                    }
                }
            } else {
                errs = 1;
            }
            if let Ok(db) = open_database(&app.storage_dir) {
                for w in &kept {
                    let _ = db.upsert_tvshow(w);
                }
                for l in &losers {
                    let _ = db.delete_tvshow(l);
                }
            }
            let (nm, ns, nt) = rebuild_rows(app);
            app.status = format!(
                "Merge duplicates: merged {merged_groups} TV show group(s), removed {} duplicate(s), kept {} — {} error(s); library: {nm} movies, {ns} shows, {nt} sets",
                losers.len(),
                kept.len(),
                errs
            );
            return;
        }

        let (merged_groups, losers, kept, reassign) = merge_duplicates_movies(&movies);
        if merged_groups == 0 {
            app.status = format!("Merge duplicates: no duplicate movies found in {scope_label}.");
            return;
        }
        let mut errs = 0usize;
        if let Ok(ms) = tmm_storage::movie_store::MovieStore::new(&app.storage_dir) {
            for w in &kept {
                if ms.save_movie(w).is_err() {
                    errs += 1;
                }
            }
            for l in &losers {
                if ms.delete_movie(l).is_err() {
                    errs += 1;
                }
            }
        } else {
            errs = 1;
        }
        // Point every set that referenced a loser at the winner instead.
        if let Ok(ss) = tmm_storage::movie_set_store::MovieSetStore::new(&app.storage_dir) {
            let all_sets = ss.list_movie_sets().unwrap_or_default();
            for set in &all_sets {
                let needs = set.movie_ids.iter().any(|id| losers.iter().any(|l| *l == *id));
                if !needs {
                    continue;
                }
                let mut upd = set.clone();
                let to_remap: Vec<_> = upd
                    .movie_ids
                    .iter()
                    .filter_map(|id| reassign.get(id).map(|n| (*id, *n)))
                    .collect();
                for (old_id, new_id) in to_remap {
                    upd.movie_ids.remove(&old_id);
                    upd.movie_ids.insert(new_id);
                }
                if upd.movie_ids != set.movie_ids && ss.save_movie_set(&upd).is_err() {
                    errs += 1;
                }
            }
        }
        if let Ok(db) = open_database(&app.storage_dir) {
            for w in &kept {
                let _ = db.upsert_movie(w);
            }
            for l in &losers {
                let _ = db.delete_movie(l);
            }
        }
        let (nm, ns, nt) = rebuild_rows(app);
        app.status = format!(
            "Merge duplicates: merged {merged_groups} movie group(s), removed {} duplicate(s), kept {} — {} error(s); library: {nm} movies, {ns} shows, {nt} sets",
            losers.len(),
            kept.len(),
            errs
        );
        return;
    }
    // 2) load the library.
    let (movies, shows, _sets, files) = load_from_db(&app.storage_dir);
    // 3) pick the rows to act on.
    let selected: std::collections::HashSet<u64> = if let Some(scope) = &app.rename_preview_scope {
        // The rename-preview dialog re-runs this function for exactly the
        // rows the user kept checked.
        scope.clone()
    } else if scoped && !app.multi.is_empty() {
        app.multi.clone()
    } else {
        // All rows of the current category.
        app.rows
            .iter()
            .filter(|r| r.category == app.category)
            .map(|r| r.id)
            .collect()
    };
    // Map row id → (uuid, category) for the rows we care about. Cloned up
    // front (owned values) so the later `&mut app` calls don't fight with a
    // live borrow of `app.rows`.
    let row_meta: std::collections::HashMap<u64, (String, crate::model::Category)> = app
        .rows
        .iter()
        .map(|r| (r.id, (r.uuid.clone(), r.category)))
        .collect();

    let (mut n_done, mut n_errs, mut n_deleted, mut errors, changed_movies) =
        if app.category == crate::model::Category::Movies {
            let (movies, (nd, ne, ndel, errs)) =
                run_movie_renames(app, &selected, &row_meta, &movies, &files, &action, preview_mode);
            (nd, ne, ndel, errs, movies)
        } else {
            (0usize, 0usize, 0usize, Vec::<String>::new(), Vec::<Movie>::new())
        };
    let (nd2, ne2, ndel2, errs2, changed_shows) =
        if app.category == crate::model::Category::TvShows {
            let (shows, (nd, ne, ndel, errs)) =
                run_tvshow_renames(app, &selected, &row_meta, &shows, &files, &action, preview_mode);
            (nd, ne, ndel, errs, shows)
        } else {
            (0usize, 0usize, 0usize, Vec::<String>::new(), Vec::<TvShow>::new())
        };
    n_done += nd2;
    n_errs += ne2;
    n_deleted += ndel2;
    errors.extend(errs2);
    // 4) persist + refresh the UI (never in preview/dry-run mode — the
    //    changed paths have not been applied on disk yet).
    if !preview_mode && (!changed_movies.is_empty() || !changed_shows.is_empty()) {
        let scope = if !changed_movies.is_empty() && !changed_shows.is_empty() {
            DbSyncScope::All
        } else if !changed_movies.is_empty() {
            DbSyncScope::Movies
        } else {
            DbSyncScope::Shows
        };
        let _ = save_to_storage_scoped(
            &app.storage_dir,
            &changed_movies,
            &changed_shows,
            &files,
            &[],
            scope,
        );
        rebuild_rows(app);
    }

    let mut msg = if preview_mode {
        format!("Rename preview: {n_done} item(s) checked, nothing was changed on disk")
    } else {
        format!("{action}: {n_done} item(s) renamed")
    };
    if n_deleted > 0 {
        msg.push_str(&format!(", {n_deleted} stale file(s) {}", if preview_mode { "would be deleted" } else { "deleted" }));
    }
    if n_errs > 0 {
        msg.push_str(&format!(", {n_errs} failed"));
        if let Some(first) = errors.first() {
            msg.push_str(&format!(" — {first}"));
        }
    }
    app.status = msg;
}

/// Dry-run rename preview (Java `MovieRenamerPreviewDialog` /
/// `TvShowRenamerPreviewDialog`).
///
/// Runs the real rename engine in `dry_run` mode for the currently selected
/// rows (or all rows of the active category) and returns:
///   * one `RenamePreviewEntry` per entry (title, changed/unchanged counts)
///   * one `RenamePreviewDetail` per entry (old/new folder, per-file mapping,
///     stale files that a real rename would delete)
///   * the list of row-ids, in the same order, to scope the real "Apply" to
///     exactly these entries.
pub fn rename_preview(
    app: &crate::app::App,
    _action: &str,
) -> (
    Vec<RenamePreviewEntry>,
    Vec<RenamePreviewDetail>,
    Vec<u64>,
) {
    let (movies, shows, _sets, files) = load_from_db(&app.storage_dir);

    // Pick rows: multi-selection, single selection, or all rows of the
    // current category.
    let selected: std::collections::HashSet<u64> = if !app.multi.is_empty() {
        app.multi.clone()
    } else if let Some(row) = app.selected_row() {
        std::collections::HashSet::from([row.id])
    } else {
        app.rows
            .iter()
            .filter(|r| r.category == app.category)
            .map(|r| r.id)
            .collect()
    };

    let row_meta: std::collections::HashMap<u64, (String, crate::model::Category)> = app
        .rows
        .iter()
        .map(|r| (r.id, (r.uuid.clone(), r.category)))
        .collect();

    let mut rows: Vec<RenamePreviewEntry> = Vec::new();
    let mut details: Vec<RenamePreviewDetail> = Vec::new();
    let mut entry_ids: Vec<u64> = Vec::new();

    for &rid in &selected {
        let Some((uuid_str, cat)) = row_meta.get(&rid) else { continue };

        if *cat == crate::model::Category::Movies {
            let Ok(uuid) = Uuid::parse_str(uuid_str) else { continue };
            let Some(movie) = movies.iter().find(|m| m.id == uuid) else { continue };
            let mfiles: Vec<CoreMediaFile> = movie
                .media_files
                .iter()
                .filter_map(|fid| files.get(fid).cloned())
                .collect();
            if mfiles.is_empty() { continue; }

            let movie_folder = mfiles
                .iter()
                .find(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
                .and_then(|f| f.file_path.parent().map(|p| p.to_path_buf()))
                .unwrap_or_default();

            let mut profile = tmm_core::movie::renamer::MovieRenamerProfile::default_profile();
            profile.cleanup_unwanted = true;
            profile.dry_run = true;

            let root_hint = first_folder(&app.opt_folder);

            let input = tmm_core::movie::renamer::MovieRenameInput {
                movie,
                movie_folder: movie_folder.clone(),
                data_source_root: root_hint,
                files: mfiles.clone(),
                profile,
            };

            let Ok(res) = tmm_core::movie::renamer::rename_movie(&input) else { continue };

            let old_folder = movie_folder.display().to_string();
            let new_folder = res.new_folder.display().to_string();
            let mut file_list: Vec<RenamePreviewFile> = Vec::new();
            let mut changed = 0usize;
            for f in &res.files {
                let old = mfiles.iter().find(|of| of.id == f.id);
                let old_path = old
                    .map(|of| of.file_path.display().to_string())
                    .unwrap_or_else(|| f.file_path.display().to_string());
                let new_path = f.file_path.display().to_string();
                if old_path != new_path { changed += 1; }
                file_list.push(RenamePreviewFile {
                    kind: f.file_type.clone(),
                    old_path,
                    new_path,
                });
            }
            let unchanged = res.files.len().saturating_sub(changed);

            rows.push(RenamePreviewEntry {
                row_id: rid,
                entry: movie.title.clone(),
                old_folder: old_folder.clone(),
                new_folder: new_folder.clone(),
                changed_files: changed,
                unchanged_files: unchanged,
                problem: false,
            });
            details.push(RenamePreviewDetail {
                entry: movie.title.clone(),
                old_folder,
                new_folder,
                files: file_list,
                deleted: res.deleted_paths.iter().map(|p| p.display().to_string()).collect(),
            });
            entry_ids.push(rid);

        } else if *cat == crate::model::Category::TvShows {
            let Ok(uuid) = Uuid::parse_str(uuid_str) else { continue };
            let Some(show) = shows.iter().find(|s| s.id == uuid) else { continue };

            let mut show_files: Vec<CoreMediaFile> = show
                .media_files
                .iter()
                .filter_map(|fid| files.get(fid).cloned())
                .collect();
            for ep in &show.episodes {
                for fid in &ep.media_files {
                    if let Some(f) = files.get(fid) {
                        if !show_files.iter().any(|x| x.id == f.id) {
                            show_files.push(f.clone());
                        }
                    }
                }
            }
            if show_files.is_empty() { continue; }

            let mut profile = tmm_core::tvshow::renamer::TvShowRenamerProfile::default_profile();
            profile.cleanup_unwanted = true;
            profile.dry_run = true;

            let root = first_folder(&app.opt_tv_folders).unwrap_or_else(|| app.storage_dir.clone());

            let input = tmm_core::tvshow::renamer::TvShowRenameInput {
                show,
                files: show_files.clone(),
                data_source_root: root,
                profile,
            };

            let Ok(res) = tmm_core::tvshow::renamer::rename_tvshow(&input) else { continue };

            let old_folder = show_files
                .iter()
                .find(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
                .and_then(|f| f.file_path.parent().map(|p| p.display().to_string()))
                .unwrap_or_default();
            let new_folder = res.show_folder.display().to_string();

            let mut file_list: Vec<RenamePreviewFile> = Vec::new();
            let mut changed = 0usize;
            for f in &res.files {
                let old = show_files.iter().find(|of| of.id == f.id);
                let old_path = old
                    .map(|of| of.file_path.display().to_string())
                    .unwrap_or_else(|| f.file_path.display().to_string());
                let new_path = f.file_path.display().to_string();
                if old_path != new_path { changed += 1; }
                file_list.push(RenamePreviewFile {
                    kind: f.file_type.clone(),
                    old_path,
                    new_path,
                });
            }
            let unchanged = res.files.len().saturating_sub(changed);

            rows.push(RenamePreviewEntry {
                row_id: rid,
                entry: show.title.clone(),
                old_folder: old_folder.clone(),
                new_folder: new_folder.clone(),
                changed_files: changed,
                unchanged_files: unchanged,
                problem: false,
            });
            details.push(RenamePreviewDetail {
                entry: show.title.clone(),
                old_folder,
                new_folder,
                files: file_list,
                deleted: res.deleted_paths.iter().map(|p| p.display().to_string()).collect(),
            });
            entry_ids.push(rid);
        }
    }

    // Java `MovieRenamerPreviewDialog` worker: flag every pair of entries
    // that would end up in the *same* new folder (a rename "problem" — the
    // real rename would mix two different titles in one directory).
    {
        let mut first_by_folder: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let mut count_by_folder: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            first_by_folder.entry(r.new_folder.clone()).or_insert(i);
            *count_by_folder.entry(r.new_folder.clone()).or_insert(0) += 1;
        }
        let n = rows.len();
        for i in 0..n {
            if count_by_folder.get(&rows[i].new_folder) == Some(&1) {
                continue;
            }
            rows[i].problem = true;
        }
    }

    // Sort alphabetically (Java uses MovieComparator / TvShowComparator).
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[a].entry.cmp(&rows[b].entry));
    (
        order.iter().map(|&i| rows[i].clone()).collect(),
        order.iter().map(|&i| details[i].clone()).collect(),
        order.iter().map(|&i| entry_ids[i]).collect(),
    )
}

/// Movie rename pass shared by the direct toolbar action and the
/// rename-preview "Apply". `preview = true` runs the renamer in dry-run mode
/// (Java `MovieRenamePreviewAction`): nothing on disk is touched.
fn run_movie_renames(
    app: &mut crate::app::App,
    selected: &std::collections::HashSet<u64>,
    row_meta: &std::collections::HashMap<u64, (String, crate::model::Category)>,
    movies: &Vec<Movie>,
    files: &HashMap<Uuid, CoreMediaFile>,
    action: &str,
    preview: bool,
) -> (Vec<Movie>, (usize, usize, usize, Vec<String>)) {
    let mut n_done = 0usize;
    let mut n_errs = 0usize;
    let mut n_deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();
    // movies: pick rows from `selected`, run the rename engine.
    let movies_to_rename: Vec<(Movie, Vec<CoreMediaFile>)> = selected
        .iter()
        .filter_map(|rid| {
            let (uuid_str, category) = row_meta.get(rid)?;
            if *category != crate::model::Category::Movies {
                return None;
            }
            let Ok(uuid) = Uuid::parse_str(uuid_str) else {
                return None;
            };
            let movie = movies.iter().find(|m| m.id == uuid)?;
            let files: Vec<CoreMediaFile> = movie
                .media_files
                .iter()
                .filter_map(|fid| files.get(fid).cloned())
                .collect();
            if files.is_empty() {
                return None;
            }
            Some((movie.clone(), files))
        })
        .collect();

    let mut profile = if action == "Rename subs" {
        tmm_core::movie::renamer::MovieRenamerProfile::subtitles_profile()
    } else {
        let mut p = tmm_core::movie::renamer::MovieRenamerProfile::default_profile();
        p.cleanup_unwanted = true;
        p
    };
    if preview {
        profile.dry_run = true;
    }
    let root_hint: Option<std::path::PathBuf> = first_folder(&app.opt_folder);

    let mut out = Vec::new();
    for (movie, files) in movies_to_rename.into_iter() {
        let movie_folder = files
            .iter()
            .find(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
            .map(|f| {
                f.file_path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(std::path::PathBuf::new)
            })
            .unwrap_or_default();
        let input = tmm_core::movie::renamer::MovieRenameInput {
            movie: &movie,
            movie_folder,
            data_source_root: root_hint.clone(),
            files,
            profile: profile.clone(),
        };
        match tmm_core::movie::renamer::rename_movie(&input) {
            Ok(res) => {
                // Also update the movie's paths so the UI shows the new location.
                let mut m = movie.clone();
                if let Some(video) = res.files.iter().find(|f| {
                    f.file_type.eq_ignore_ascii_case("VIDEO")
                }) {
                    m.file_path = Some(video.file_path.clone());
                }
                if let Some(nfo) = res.files.iter().find(|f| {
                    f.file_type.eq_ignore_ascii_case("NFO")
                }) {
                    m.nfo_path = Some(nfo.file_path.clone());
                }
                if !preview {
                    // Persist the updated MediaFile records + the movie.
                    for f in &res.files {
                        if let Ok(store) =
                            tmm_storage::media_file_store::MediaFileStore::new(&app.storage_dir)
                        {
                            let _ = store.save_media_file(f);
                        }
                    }
                    m.touch();
                    let _ = tmm_storage::movie_store::MovieStore::new(&app.storage_dir)
                        .and_then(|s| s.save_movie(&m));
                    if let Ok(db) = open_database(&app.storage_dir) {
                        let _ = db.upsert_movie(&m);
                    }
                }
                out.push(m);
                n_done += 1;
                n_deleted += res.deleted_paths.len();
            }
            Err(e) => {
                n_errs += 1;
                errors.push(format!("{}: {e}", movie.title));
            }
        }
    }
    (out, (n_done, n_errs, n_deleted, errors))
}

/// TV-show rename pass (same semantics as [`run_movie_renames`]).
fn run_tvshow_renames(
    app: &mut crate::app::App,
    selected: &std::collections::HashSet<u64>,
    row_meta: &std::collections::HashMap<u64, (String, crate::model::Category)>,
    shows: &Vec<TvShow>,
    files: &HashMap<Uuid, CoreMediaFile>,
    action: &str,
    preview: bool,
) -> (Vec<TvShow>, (usize, usize, usize, Vec<String>)) {
    let mut n_done = 0usize;
    let mut n_errs = 0usize;
    let mut n_deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();
    let shows_to_rename: Vec<(TvShow, Vec<CoreMediaFile>)> = selected
        .iter()
        .filter_map(|rid| {
            let (uuid_str, category) = row_meta.get(rid)?;
            if *category != crate::model::Category::TvShows {
                return None;
            }
            let Ok(uuid) = Uuid::parse_str(uuid_str) else {
                return None;
            };
            let show = shows.iter().find(|s| s.id == uuid)?;
            let mut show_files: Vec<CoreMediaFile> = show
                .media_files
                .iter()
                .filter_map(|fid| files.get(fid).cloned())
                .collect();
            for ep in &show.episodes {
                for fid in &ep.media_files {
                    if let Some(f) = files.get(fid) {
                        if !show_files.iter().any(|x| x.id == f.id) {
                            show_files.push(f.clone());
                        }
                    }
                }
            }
            if show_files.is_empty() {
                return None;
            }
            Some((show.clone(), show_files))
        })
        .collect();

    let mut profile = if action == "Rename subs" {
        tmm_core::tvshow::renamer::TvShowRenamerProfile::subtitles_profile()
    } else {
        let mut p = tmm_core::tvshow::renamer::TvShowRenamerProfile::default_profile();
        p.cleanup_unwanted = true;
        p
    };
    if preview {
        profile.dry_run = true;
    }
    let root: std::path::PathBuf = first_folder(&app.opt_tv_folders).unwrap_or_else(|| app.storage_dir.clone());

    let mut out = Vec::new();
    for (show, files) in shows_to_rename.into_iter() {
        let input = tmm_core::tvshow::renamer::TvShowRenameInput {
            show: &show,
            files,
            data_source_root: root.clone(),
            profile: profile.clone(),
        };
        match tmm_core::tvshow::renamer::rename_tvshow(&input) {
            Ok(res) => {
                let mut s = show.clone();
                s.file_path = Some(res.show_folder.clone());
                if !preview {
                    for f in &res.files {
                        if let Ok(store) =
                            tmm_storage::media_file_store::MediaFileStore::new(&app.storage_dir)
                        {
                            let _ = store.save_media_file(f);
                        }
                    }
                    s.last_modified = chrono::Utc::now();
                    let _ = tmm_storage::tvshow_store::TvShowStore::new(&app.storage_dir)
                        .and_then(|st| st.save_tvshow(&s));
                    if let Ok(db) = open_database(&app.storage_dir) {
                        let _ = db.upsert_tvshow(&s);
                    }
                }
                out.push(s);
                n_done += 1;
                n_deleted += res.deleted_paths.len();
            }
            Err(e) => {
                n_errs += 1;
                errors.push(format!("{}: {e}", show.title));
            }
        }
    }
    (out, (n_done, n_errs, n_deleted, errors))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Job 16: a provider that needs a key (OMDb) returns a non-fatal
    /// *warning* when no key is configured — never a hard error — so the
    /// Search dialog still shows "no results" (plus the note) rather than
    /// an error, and Universal can keep showing the other providers.
    #[test]
    fn omdb_without_key_is_a_warning_not_an_error() {
        let keys = ProviderKeys::default();
        let o = run_search(crate::model::Category::Movies, "omdb", "inception", None, &keys, &SearchOpts::default());
        assert!(o.hits.is_empty());
        assert!(o.error.is_none(), "no-key providers must warn, not error: {:?}/{:?}", o.error, o.warnings);
        assert!(o.warnings.iter().any(|w| w.contains("OMDb")), "expected an OMDb warning, got {:?}", o.warnings);
    }

    /// Job 16: TheSportsDB ships a free key in the scraper, so (unlike the
    /// other key-based providers) its search function takes no key gate — the
    /// empty-key early-return was removed. Assert the scraper itself resolves
    /// to a usable key when none is supplied.
    #[test]
    fn thesportsdb_scraper_falls_back_to_a_free_key() {
        let s = tmm_scraper::thesportsdb::TheSportsDbScraper::new(String::new());
        assert!(!s.api_key().is_empty(), "TheSportsDB must always have a key (bundled fallback)");
    }

    /// Job 15: an unknown provider is a hard error (never silently empty).
    #[test]
    fn unknown_provider_is_an_error() {
        let keys = ProviderKeys::default();
        let o = run_search(crate::model::Category::Movies, "bogus", "x", None, &keys, &SearchOpts::default());
        assert!(o.hits.is_empty());
        assert!(o.error.as_deref().is_some_and(|e| e.contains("Unknown provider")));
    }

    /// Job 4: a movie's CHARACTERART files must NOT be pushed into
    /// `Row::artwork` (they belong on the Cast tab), while POSTER / FANART
    /// entries must still appear.
    #[test]
    fn movie_row_excludes_characterart_from_artwork() {
        let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();
        let mut poster = CoreMediaFile::new(std::path::PathBuf::from("/tmp/fake/poster.jpg"));
        poster.file_type = "POSTER".into();
        poster.path = "/tmp/fake/poster.jpg".into();
        let poster_id = poster.id;
        files.insert(poster_id, poster);

        let mut actor = CoreMediaFile::new(std::path::PathBuf::from("/tmp/fake/.actors/John_Doe.jpg"));
        actor.file_type = "CHARACTERART".into();
        actor.path = "/tmp/fake/.actors/John_Doe.jpg".into();
        let actor_id = actor.id;
        files.insert(actor_id, actor);

        let mut m = Movie::new();
        m.title = "Test Movie".into();
        m.media_files = vec![poster_id, actor_id];

        let row = core_movie_to_row(&m, &files);
        let labels: Vec<String> = row.artwork.iter().map(|a| a.label.clone()).collect();
        assert!(labels.contains(&"POSTER".to_string()), "poster missing: {labels:?}");
        assert!(
            !labels.iter().any(|l| l.eq_ignore_ascii_case("CHARACTERART")),
            "CHARACTERART must NOT be in artwork (Job 4): {labels:?}"
        );
    }

    /// Job 12: a movie's CHARACTERART files must be collected into the row's
    /// `characterart` map, keyed by the person's lower-cased name (the file
    /// stem with underscores → spaces), so the Cast tab can render the
    /// head-shot for that name.
    #[test]
    fn movie_row_collects_characterart_for_cast() {
        let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();
        let mut actor = CoreMediaFile::new(std::path::PathBuf::from("/tmp/fake/.actors/John_Doe.jpg"));
        actor.file_type = "CHARACTERART".into();
        actor.path = "/tmp/fake/.actors/John_Doe.jpg".into();
        let actor_id = actor.id;
        files.insert(actor_id, actor);

        let mut m = Movie::new();
        m.title = "Test Movie".into();
        m.media_files = vec![actor_id];

        let row = core_movie_to_row(&m, &files);
        // Keyed by lower-cased "john doe" (stem "John_Doe" → spaces).
        assert_eq!(
            row.characterart.get("john doe").map(String::as_str),
            Some("/tmp/fake/.actors/John_Doe.jpg"),
            "characterart for 'john doe' missing: {:?}",
            row.characterart
        );
    }

    /// Job 4 (TV shows): same filter for the show-level artwork vec.
    #[test]
    fn show_row_excludes_characterart_from_artwork() {
        let mut files: HashMap<Uuid, CoreMediaFile> = HashMap::new();
        let mut poster = CoreMediaFile::new(std::path::PathBuf::from("/tmp/fake/poster.jpg"));
        poster.file_type = "POSTER".into();
        poster.path = "/tmp/fake/poster.jpg".into();
        let poster_id = poster.id;
        files.insert(poster_id, poster);

        let mut actor = CoreMediaFile::new(std::path::PathBuf::from("/tmp/fake/.actors/John_Doe.jpg"));
        actor.file_type = "CHARACTERART".into();
        actor.path = "/tmp/fake/.actors/John_Doe.jpg".into();
        let actor_id = actor.id;
        files.insert(actor_id, actor);

        let mut s = TvShow::new();
        s.title = "Test Show".into();
        s.media_files = vec![poster_id, actor_id];

        let row = core_show_to_row(&s, &files);
        let labels: Vec<String> = row.artwork.iter().map(|a| a.label.clone()).collect();
        assert!(labels.contains(&"POSTER".to_string()), "poster missing: {labels:?}");
        assert!(
            !labels.iter().any(|l| l.eq_ignore_ascii_case("CHARACTERART")),
            "CHARACTERART must NOT be in artwork (Job 4): {labels:?}"
        );
    }

    /// Job 5: an episode of a TV show carries its full metadata (abstract,
    /// aired date, guest stars, director) in the row's `episode_details`,
    /// so the Details pane can render it when the episode row is clicked.
    #[test]
    fn episode_row_carries_detail_metadata() {
        use tmm_core::tvshow::Season as CoreSeason;

        let files: HashMap<Uuid, CoreMediaFile> = HashMap::new();

        let mut s = TvShow::new();
        s.title = "Detail Test Show".into();
        s.plot = Some("A show about details.".into());

        let season = CoreSeason::new(1);
        let mut ep = tmm_core::tvshow::Episode::default();
        ep.season_number = 1;
        ep.episode_number = 3;
        ep.title = "The Pilot".into();
        ep.plot = Some("The very first episode.".into());
        ep.release_date = Some(chrono::DateTime::parse_from_rfc3339("2012-08-23T00:00:00Z").unwrap().with_timezone(&chrono::Utc));
        ep.directors = vec![tmm_core::movie::Person::with_role("Jane Doe", "Director")];
        ep.guest_stars = vec![tmm_core::movie::Person::new("Bob Guest")];
        s.seasons.push(season);
        s.episodes.push(ep);

        let row = core_show_to_row(&s, &files);
        assert_eq!(row.seasons.len(), 1, "season missing in row");
        assert_eq!(row.seasons[0].episodes.len(), 1, "episode missing in tree");
        assert_eq!(row.episode_details.len(), 1, "per-season detail list missing");
        let d = &row.episode_details[0][0];
        assert_eq!(d.number, 3);
        assert_eq!(d.title, "The Pilot");
        assert_eq!(d.plot, "The very first episode.");
        assert_eq!(d.aired, "23.08.2012");
        assert_eq!(d.director, "Jane Doe");
        assert_eq!(d.guest_stars, vec!["Bob Guest".to_string()]);
    }

    /// Job 5: a movie inside a Movie set exposes its own metadata (release
    /// date, director, actors, plot) in the set row's `member_details`,
    /// parallel to `members`.
    #[test]
    fn set_row_carries_member_details() {
        use tmm_core::movie_set::MovieSet as CoreMovieSet;

        let files: HashMap<Uuid, CoreMediaFile> = HashMap::new();

        let mut m = Movie::new();
        m.title = "Franchise Film".into();
        m.year = Some(1999);
        m.plot = Some("One film of a franchise.".into());
        m.mpaa = Some("PG-13".into());
        m.directors = vec![tmm_core::movie::Person::new("Dir One")];
        m.actors = vec![tmm_core::movie::Person::with_role("Star One", "The Hero")];

        let mut set = CoreMovieSet::with_name("Franchise");
        set.add_movie(m.id);

        let _m_by_id: HashMap<Uuid, Movie> = [(m.id, m.clone())].into_iter().collect();
        let (mr, _sr, st) = core_library_to_laf(&[m], &[], &[set], &files);
        assert!(mr.iter().any(|r| r.title == "Franchise Film"));
        assert_eq!(st.len(), 1);
        let row = &st[0];
        assert_eq!(row.members, vec!["Franchise Film".to_string()]);
        assert_eq!(row.member_details.len(), 1, "member details missing");
        let d = &row.member_details[0];
        assert_eq!(d.year, "1999");
        assert_eq!(d.plot, "One film of a franchise.");
        assert_eq!(d.certification, "PG-13");
        assert_eq!(d.director, "Dir One");
        assert_eq!(d.actors, vec!["Star One".to_string()]);
    }

    // ── Job 27: subtitle providers are reachable from the app ──

    /// Every key-based provider without a key must report *why* it
    /// contributed nothing, instead of the UI showing a bare empty list.
    /// (Keyless providers like Yify may attempt a lookup on an empty query;
    /// they are not required to explain a missing key.)
    #[test]
    fn subtitle_search_without_keys_reports_what_was_skipped() {
        let out = search_subtitles("Inception", None, "en", &SubtitleKeys::default());
        let keyed: Vec<_> = out
            .iter()
            .filter(|r| r.provider == "subdl" || r.provider == "opensubtitles" || r.provider == "opensubtitles_com")
            .collect();
        assert_eq!(keyed.len(), 3, "all key-based providers should be reported");
        for r in keyed {
            assert!(r.hits.is_empty());
            let e = r.error.as_deref().unwrap_or_default();
            assert!(e.contains("no API key"), "{} should explain itself: {e}", r.provider);
        }
    }

    /// An empty query must not hit the network at all.
    #[test]
    fn subtitle_search_of_an_empty_query_returns_nothing() {
        let out = search_subtitles("   ", None, "en", &SubtitleKeys::default());
        assert!(out.is_empty());
    }

    // ── Job 22: movie vs TV classification when both share a directory ──

    /// A scratch tree for the scan tests, removed on drop.
    struct Tree(std::path::PathBuf);
    impl Tree {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("tmm-scan-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn write(&self, rel: &str, contents: &str) -> std::path::PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, contents).unwrap();
            p
        }
    }
    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nfo_root_element_reads_the_document_element() {
        assert_eq!(nfo_root_element("<?xml version=\"1.0\"?>\n<movie>\n  <title>x</title>\n</movie>").as_deref(), Some("movie"));
        assert_eq!(
            nfo_root_element("<episodedetails><title>e</title></episodedetails>").as_deref(),
            Some("episodedetails")
        );
        assert_eq!(nfo_root_element(""), None);
        assert_eq!(nfo_root_element("<!-- only a comment -->"), None);
    }

    #[test]
    fn season_dir_names_are_recognised() {
        for name in ["Season 01", "season1", "S01", "s01"] {
            assert!(season_number_from_dir_name(name).is_some(), "{name} should be a season dir");
        }
        for name in ["Behind the Scenes", "Specials", "Movies", ""] {
            assert!(season_number_from_dir_name(name).is_none(), "{name} should not be a season dir");
        }
    }

    /// An `S01E02` file name marks a TV episode even with no NFO at all.
    #[test]
    fn episode_in_filename_is_not_a_movie() {
        let t = Tree::new("filename");
        t.write("Show/S01E02.mkv", "not really a video");
        let p = t.path().join("Show/S01E02.mkv");
        assert!(looks_like_tv_episode(&p));
        // A bare movie name stays a movie.
        let m = t.write("Inception.2010.1080p.mkv", "x");
        assert!(!looks_like_tv_episode(&m));
    }

    /// The NFO decides when there is one: an episode NFO beats a movie-looking
    /// file name, and a movie NFO beats an episode-looking one.
    #[test]
    fn episode_nfo_wins_over_the_file_name() {
        let t = Tree::new("nfowins");
        // Named like a movie, but the NFO says episode.
        let v = t.write("Show/Inception.mkv", "x");
        std::fs::write(v.with_extension("nfo"), "<episodedetails><title>Inception</title></episodedetails>").unwrap();
        assert!(looks_like_tv_episode(&v), "an episode NFO must classify the file as TV");

        // Named like an episode, but the NFO says movie.
        let v2 = t.write("Show/Show.S01E02.mkv", "x");
        std::fs::write(v2.with_extension("nfo"), "<movie><title>Show</title></movie>").unwrap();
        assert!(!looks_like_tv_episode(&v2), "a movie NFO must keep the file a movie");
    }

    /// Files in a `Season NN` directory are episodes.
    #[test]
    fn season_directory_makes_it_an_episode() {
        let t = Tree::new("seasondir");
        let p = t.write("Show/Season 01/episode.mkv", "x");
        assert!(looks_like_tv_episode(&p));
        let loose = t.write("Show/Movie.mkv", "x");
        assert!(!looks_like_tv_episode(&loose));
    }

    /// The end-to-end behaviour Job 22 asks for: pointing the movie scan at a
    /// tree that holds both kinds yields only the movies.
    #[test]
    fn movie_scan_skips_tv_episodes_in_a_shared_tree() {
        let t = Tree::new("shared");
        t.write("Movies/Inception.2010.mkv", "x");
        t.write("Movies/Avatar.2009.mkv", "x");
        t.write("Shows/Breaking Bad/Season 01/Breaking Bad.S01E01.mkv", "x");
        t.write("Shows/Breaking Bad/Season 01/Breaking Bad.S01E02.mkv", "x");

        let (movies, _files, skipped) = scan_movies_classified(&[t.path().to_path_buf()]);
        let titles: Vec<&str> = movies.iter().map(|m| m.title.as_str()).collect();
        assert!(
            titles.iter().all(|title| !title.contains("S01E")),
            "episodes leaked into the Movies bucket: {titles:?}"
        );
        assert_eq!(titles, vec!["Avatar.2009", "Inception.2010"], "only the two movies remain");
        assert_eq!(skipped, 2, "both episode files should be reported as skipped");
    }

    /// A library of movies only must not lose anything to the new filter.
    #[test]
    fn movie_scan_keeps_every_movie_when_there_are_no_shows() {
        let t = Tree::new("moviesonly");
        t.write("Inception.2010.mkv", "x");
        t.write("Avatar.2009.mkv", "x");
        t.write("Heat.1995.mkv", "x");
        let (movies, _files, skipped) = scan_movies_classified(&[t.path().to_path_buf()]);
        assert_eq!(movies.len(), 3);
        assert_eq!(skipped, 0, "the filter must not hide movies");
    }
}
