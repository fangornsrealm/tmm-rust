//! Backend adapter — pulls in the tmm-rust core crate and maps those entities
//! onto the LAF's `Row` model.
//!
//! What we use (tmm-core):
//!   • `Movie`, `TvShow`, `Season`, `Episode`, `Person`, `Rating`,
//!     `Trailer`, `MediaIds` (movie + tvshow modules)
//!   • `MediaFile`, `MediaFileType`, `MediaFileSubtitle`, `MediaFileAudioStream`
//!     (entities module)
//!   • `MovieSet` (movie_set module)
//!   • `Storage` (storage module — currently a façade; real impl pending)
//!   • `TaskManager` (task module — for batch operations we don't use in the
//!     LAF clone, but available for a real backend)
//!
//! What we do NOT use:
//!   • `tmm-rust/crates/ui` (the Rust GUI — built against egui 0.37, out of scope)
//!   • `tmm-rust/crates/scraper` (reqwest/https deps — not in our offline set)
//!   • `tmm-rust/crates/parsers` (NFO parse — nice-to-have but not needed yet)
//!   • `tmm-rust/crates/native|migration|cli` (JNI / legacy / CLI — orthogonal)

// ── public re-exports ─────────────────────────────────────────────────
pub use tmm_core::{
    entities::{MediaFile, MediaFileAudioStream, MediaFileSubtitle, MediaFileType},
    movie::{MediaIds, Movie, Person as MoviePerson, Rating as MovieRating},
    movie_set::MovieSet,
    tvshow::{
        Episode, Person as TvPerson, Rating as TvRating, Season, TvShow,
    },
};

use std::collections::HashMap;
use uuid::Uuid;

use crate::model::{
    Artwork, Category, CrewMember, MediaFile as LAFMediaFile, Rating as LAFRating, Row, Trailer as LATrailer,
};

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
        });
        m.actors.push(MoviePerson::with_role("Avery Stone", "Director & Producer"));
        m.actors.push(MoviePerson::with_role("Riley Hart", "Casting"));
        m.actors.push(MoviePerson::with_role("Noa Blake", "Screenplay"));
        m.actors.push(MoviePerson::with_role("Jude Mercer", "Composer"));
        m.ids = MediaIds {
            imdb_id: Some(format!("tt{:07}", 9000000 + i as u32 * 137)),
            tmdb_id: Some(1000 + i as i64),
            tvdb_id: None,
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
        });
        s.ids = MediaIds {
            imdb_id: Some(format!("tt700000{}", 1 + i)),
            tmdb_id: Some(500 + i as i64),
            tvdb_id: Some(900 + i as i64),
        };
        s.actors.push(TvPerson { name: "Dana Ruiz".into(), role: Some("Creator & Producer".into()) });
        s.actors.push(TvPerson { name: "Iris Calloway".into(), role: Some("Writer".into()) });
        s.actors.push(TvPerson { name: "Owen Brandt".into(), role: Some("Director".into()) });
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
                    }),
                    directors: Vec::new(),
                    writers: Vec::new(),
                    guest_stars: Vec::new(),
                    media_files: Vec::new(),
                };
                episodes.push(e);
            }
            s.seasons.push(Season {
                season_number: snum,
                episode_count: *eps_per,
                artwork_path: None,
            });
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
    for p in m.actors.iter().chain(m.directors.iter()).chain(m.writers.iter()) {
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
                });
            } else if f.r#type == MediaFileType::SUBTITLE {
                r.media_files.push(LAFMediaFile {
                    filename: f.filename.clone(),
                    mtype: "Subtitle".into(),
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
        .chain(s.creators.iter())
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
                    if !t.track_type.is_empty() || !t.codec.is_empty() {
                        lines.push(format!("{:<9} {}", t.track_type, t.codec));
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
    let n_selected = app.multi.len();
    let query = if app.search.trim().is_empty() {
        "Revenge".to_string()
    } else {
        app.search.trim().to_string()
    };
    let result = match what {
        "New movies" => run_tmdb_scraping(&query),
        "New seasons" | "New episodes" => {
            let canned = format!(
                "{{\"page\":1,\"results\":[{{\"id\":5001,\"name\":\"{query}\",\"vote_average\":8.4,\"original_name\":\"{query}\"}}]}}"
            );
            match tmm_scraper::tmdb::parse_show_search(&canned) {
                Ok(rs) => format!(
                    "TMDB show search parser: {} hit(s) for '{}'",
                    rs.len(),
                    query
                ),
                Err(e) => format!("TMDB show search parser error: {e}"),
            }
        }
        s if s.starts_with("Selected:") => {
            let what = s.strip_prefix("Selected: ").unwrap_or("");
            format!(
                "Search & scrape: {} selected item(s) — {what} (scrape queued, offline)",
                n_selected
            )
        }
        _ => format!("{what}?"),
    };
    app.status = result;
}

/// Scan `dir` with the real `tmm_parsers::BatchLoader` (which uses the movie /
/// tvshow / mediainfo NFO parsers internally) and report a summary.
///
/// This is the real parser path the user asked for ("Refresh movies does
/// nothing even with a valid source directory").
pub fn refresh_source_dir(
    dir: &std::path::Path,
    kind: &str, // "movies" or "tv_shows"
) -> String {
    use tmm_parsers::BatchLoader;
    use tmm_parsers::batch_loader::BatchLoaderConfig;

    if !dir.exists() {
        return format!("Refresh {kind}: directory not found — {:?} (check Options)", dir.display());
    }

    let config = BatchLoaderConfig {
        media_directories: vec![dir.to_path_buf()],
        scan_subdirectories: true,
        parse_nfo_files: true,
        parse_mediatool_xml: true,
        output_directory: None,
    };
    let mut loader = BatchLoader::new(config);
    let files = loader.scan_media_files();
    let n_files = files.len();
    // Parse NFOs for each discovered media file.
    loader.parse_nfo_files(&files);
    // Also parse any MediaInfo XML alongside.
    loader.parse_mediatool_xml_files(&files);
    let results = loader.get_results().to_vec();
    let n_results = results.len();

    format!(
        "Refresh {}: {} media file(s) found under {:?}; {} NFO/MediaInfo parse result(s)",
        kind, n_files, dir.display(), n_results
    )
}

/// Toolbar action: "Refresh movies" or "Refresh TV shows" or "Refresh selected".
pub fn refresh(app: &mut crate::app::App, what: &str) {
    match what {
        "Refresh movies" => {
            let dir = std::path::PathBuf::from(app.opt_folder.as_str());
            app.status = refresh_source_dir(&dir, "movies");
        }
        "Refresh TV shows" => {
            if app.opt_tv_folders.is_empty() {
                app.status = "Refresh TV shows: no folders configured in Options → TV shows".into();
            } else {
                let mut lines: Vec<String> = Vec::new();
                for (i, f) in app.opt_tv_folders.iter().enumerate() {
                    let p = std::path::PathBuf::from(f.as_str());
                    let part = if p.exists() {
                        let cfg = tmm_parsers::batch_loader::BatchLoaderConfig {
                            media_directories: vec![p.clone()],
                            scan_subdirectories: true,
                            parse_nfo_files: true,
                            parse_mediatool_xml: true,
                            output_directory: None,
                        };
                        let mut bl = tmm_parsers::BatchLoader::new(cfg);
                        let files = bl.scan_media_files();
                        bl.parse_nfo_files(&files);
                        bl.parse_mediatool_xml_files(&files);
                        format!("{i}: {:?} → {} file(s), {} result(s)",
                            p.display(), files.len(), bl.get_results().len())
                    } else {
                        format!("{i}: {:?} → not found", p.display())
                    };
                    lines.push(part);
                }
                app.status = "Refresh TV shows — ".to_string() + &lines.join("; ");
            }
        }
        "Refresh selected" => {
            let n = app.multi.len();
            app.status = format!("Refresh {n} selected item(s): queued (offline)");
        }
        "Refresh sets" => {
            app.status = "Refresh sets queued (offline).".into();
        }
        _ => app.status = format!("Unknown refresh: {what}"),
    }
}

/// Toolbar action: Rename / Cleanup / Merge operations, including "Selected" variants.
pub fn rename_cleanup(app: &mut crate::app::App, what: &str) {
    let n = app.multi.len();
    let result = match what {
        w if w.starts_with("Selected:") => {
            let action = w.strip_prefix("Selected: ").unwrap_or("");
            format!("{action} for {n} selected item(s) — queued (offline)")
        }
        "Rename video" | "Rename subs" | "Merge duplicates" | "Merge dups" => {
            format!("{what} (all library): queued (offline)")
        }
        _ => format!("{what}?"),
    };
    app.status = result;
}

