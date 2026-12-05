//! TV show rename & cleanup engine (mirrors Java `TvShowRenamer.renameTvShow`).
//!
//! For each show:
//!   * create (or reuse) the show folder  → `{data_source}/{show_title} ({show_year})`
//!   * create (or reuse) each season folder → `{show folder}/Season {n}`
//!   * move each episode video into its season folder with the pattern
//!     `{show_title} - S{ss}E{ee} - {episode_title}`
//!   * copy season/show artwork to the standard names (`poster.jpg`,
//!     `fanart.jpg`, `banner.jpg`, …),
//!   * rename NFO and subtitles,
//!   * relocate actor images 1:1,
//!   * delete stale files (optional, `profile.cleanup_unwanted`).
//!
//! Episode files are grouped by their parent directory. For each group we
//! try, in order:
//!   1. match an episode whose referenced video file lives in that directory,
//!   2. parse `S(\d+)E(\d+)` from the file name,
//!   3. fall back to season 01 / episode 01.
//!
//! All non-video operations are best-effort; a failed video move aborts the
//! show (the error is returned).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::media_file::MediaFile;
use crate::tvshow::TvShow;

// ── profile ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TvShowRenamerProfile {
    pub name: String,
    /// Show folder pattern. Default: `${showTitle} (${showYear})`.
    pub show_folder_pattern: String,
    /// Season folder pattern. Default: `Season ${seasonNr}`.
    pub season_folder_pattern: String,
    /// Episode file pattern. Default: `${showTitle} - S${seasonNr2}E${episodeNr2} - ${title}`.
    pub file_pattern: String,
    /// NFO file base name (without `.nfo`). Empty = `{video-base}.nfo`.
    pub nfo_filename: String,
    /// Subtitle language tag suffix: `""`, `"lang"`, or `"lang_forced"`.
    pub subtitle_style: String,
    /// Also rename trailers.
    pub rename_trailer: bool,
    /// Only touch subtitles/NFO (do not move video or artwork).
    pub subtitles_only: bool,
    /// Replace spaces in names.
    pub space_substitution: bool,
    pub space_replacement: String,
    /// Replace `:` with this string.
    pub colon_replacement: String,
    /// After the rename, delete stale files from the old folders.
    pub cleanup_unwanted: bool,
    /// Preview mode (Java `TvShowRenamePreviewAction`): compute the new
    /// paths without touching any file on disk.
    pub dry_run: bool,
}

impl Default for TvShowRenamerProfile {
    fn default() -> Self {
        Self::default_profile()
    }
}

impl TvShowRenamerProfile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default_profile()
        }
    }

    /// tinyMediaManager's "Default" profile.
    pub fn default_profile() -> Self {
        Self {
            name: "Default".to_string(),
            show_folder_pattern: "${showTitle} (${showYear})".to_string(),
            season_folder_pattern: "Season ${seasonNr}".to_string(),
            file_pattern: "${showTitle} - S${seasonNr2}E${episodeNr2} - ${title}".to_string(),
            nfo_filename: "episode".to_string(),
            subtitle_style: "lang".to_string(),
            rename_trailer: false,
            subtitles_only: false,
            space_substitution: false,
            space_replacement: "_".to_string(),
            colon_replacement: "-".to_string(),
            cleanup_unwanted: false,
            dry_run: false,
        }
    }

    /// Profile that only touches subtitles / NFO.
    pub fn subtitles_profile() -> Self {
        let mut p = Self::default_profile();
        p.name = "Subtitles".into();
        p.subtitles_only = true;
        p
    }

    /// A profile with `dry_run = true` (preview mode, Java
    /// `TvShowRenamePreviewAction`).
    pub fn preview_profile() -> Self {
        let mut p = Self::default_profile();
        p.dry_run = true;
        p
    }
}

// ── pattern rendering ───────────────────────────────────────────────────

/// Render a show/season/episode rename pattern.
///
/// Tokens:
///   * show:    `showTitle`, `showtitle`, `originalTitle`, `showYear`, `showyear`,
///              `imdb`, `tmdb`, `tvdb`, `mpaa`, `genres`, `tags`, `studio`, `rating`
///   * season:  `seasonNr`, `seasonnr`
///   * episode: `title`, `seasonNr`, `seasonNr2`, `episodeNr`, `episodeNr2`,
///              `airedDate`, `directors`, `writers`, `guestStars`, `mpaa`, `rating`
///
/// The `${ - ,token,}` optional shorthand is supported (renders `" <v>"`
/// when the token is non-empty, `""` otherwise).
pub fn render_tvshow_pattern(
    pattern: &str,
    show: &TvShow,
    season_nr: u32,
    episode_title: &str,
    episode_nr: u32,
) -> String {
    let tokens = tvshow_token_map(show, season_nr, episode_title, episode_nr);
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(idx) = rest.find("${") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 2..];
        match after.find('}') {
            Some(end) => {
                let inner = after[..end].trim();
                out.push_str(&expand_tvshow_inner(inner, &tokens));
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("${");
                out.push_str(after);
                return cleanup_name(out);
            }
        }
    }
    out.push_str(rest);
    cleanup_name(out)
}

fn expand_tvshow_inner(inner: &str, tokens: &HashMap<String, String>) -> String {
    if let Some(body) = inner.strip_prefix('-').map(str::trim_start) {
        if let Some(with_comma) = body.strip_prefix(',') {
            let name = with_comma.split(',').next().unwrap_or("").trim().to_lowercase();
            return match tokens.get(&name) {
                Some(v) if !v.is_empty() => format!(" {v}"),
                _ => String::new(),
            };
        }
    }
    tokens.get(&inner.to_lowercase()).cloned().unwrap_or_default()
}

fn tvshow_token_map(
    show: &TvShow,
    season_nr: u32,
    episode_title: &str,
    episode_nr: u32,
) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("showtitle".into(), show.title.clone());
    m.insert("showtitle".into(), show.title.clone());
    m.insert("originaltitle".into(), show.original_title.clone().unwrap_or_default());
    m.insert(
        "showyear".into(),
        show.year.map(|y| y.to_string()).unwrap_or_default(),
    );
    m.insert("imdb".into(), show.ids.imdb_id.clone().unwrap_or_default());
    m.insert(
        "tmdb".into(),
        show.ids.tmdb_id.map(|v| v.to_string()).unwrap_or_default(),
    );
    m.insert(
        "tvdb".into(),
        show.ids.tvdb_id.map(|v| v.to_string()).unwrap_or_default(),
    );
    m.insert("mpaa".into(), show.mpaa.clone().unwrap_or_default());
    m.insert("certification".into(), show.mpaa.clone().unwrap_or_default());
    m.insert("genres".into(), show.genres.join(" / "));
    m.insert("tags".into(), show.tags.join(" / "));
    m.insert("studio".into(), show.studio.clone().unwrap_or_default());
    m.insert(
        "rating".into(),
        show
            .ratings
            .iter()
            .find(|r| !r.user)
            .or_else(|| show.ratings.first())
            .map(|r| r.value.to_string())
            .unwrap_or_default(),
    );
    // season
    m.insert("seasonnr".into(), season_nr.to_string());
    // episode
    m.insert("title".into(), episode_title.to_string());
    m.insert(
        "seasonnr2".into(),
        format!("{season_nr:02}"),
    );
    m.insert("episodenr".into(), episode_nr.to_string());
    m.insert("episodenr2".into(), format!("{episode_nr:02}"));
    m.insert("episod".into(), episode_nr.to_string());
    m
}

fn cleanup_name(mut s: String) -> String {
    loop {
        let next = s
            .replace("()", "")
            .replace("[]", "")
            .replace("{}", "")
            .replace(" ( )", " ");
        if next == s {
            break;
        }
        s = next;
    }
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c| c == ' ' || c == '-' || c == '.' || c == '_')
        .to_string()
}

fn apply_profile_rules(name: &str, profile: &TvShowRenamerProfile) -> String {
    let mut out = name.to_string();
    if !profile.colon_replacement.is_empty() {
        out = out.replace(':', &profile.colon_replacement);
    }
    if profile.space_substitution {
        out = out.replace(' ', &profile.space_replacement);
    }
    out
}

// ── public API ──────────────────────────────────────────────────────────

/// Input to a single-show rename pass.
#[derive(Debug, Clone)]
pub struct TvShowRenameInput<'a> {
    pub show: &'a TvShow,
    /// All media files belonging to the show (videos, NFO, artwork, subtitles, actor images).
    pub files: Vec<MediaFile>,
    pub data_source_root: PathBuf,
    pub profile: TvShowRenamerProfile,
}

/// Result of a rename pass.
#[derive(Debug, Clone)]
pub struct TvShowRenameResult {
    /// New show folder.
    pub show_folder: PathBuf,
    /// Updated media files.
    pub files: Vec<MediaFile>,
    /// Stale paths deleted (if `profile.cleanup_unwanted`).
    pub deleted_paths: Vec<PathBuf>,
}

#[allow(dead_code)] // helper for future SxxExx formatting
fn pad2(n: u32) -> String {
    format!("{n:02}")
}

/// Parse `S(\d+)E(\d+)` out of a filename (case-insensitive).
fn parse_se_from_name(name: &str) -> Option<(u32, u32)> {
    let lower = name.to_lowercase();
    let mut i = 0;
    while i < lower.len() {
        if lower.as_bytes()[i] == b's' {
            let rest = &lower[i + 1..];
            let digits: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                if let Some(eidx) = rest[digits.len()..].find('e') {
                    let after = &rest[digits.len() + eidx + 1..];
                    let edigits: String = after
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if !edigits.is_empty() {
                        if let (Ok(s), Ok(e)) = (
                            digits.parse::<u32>(),
                            edigits.parse::<u32>(),
                        ) {
                            return Some((s, e));
                        }
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// Rename & clean up one TV show on disk.
///
/// Synchronous (plain file I/O). Returns an error if any video file could
/// not be moved.
pub fn rename_tvshow(input: &TvShowRenameInput) -> Result<TvShowRenameResult> {
    let TvShowRenameInput {
        show,
        files,
        data_source_root,
        profile,
    } = input;

    // ── step 1: new show folder ──────────────────────────────────────────
    let show_folder = if profile.show_folder_pattern.is_empty() {
        PathBuf::from(".")
    } else {
        let name = render_tvshow_pattern(&profile.show_folder_pattern, show, 0, "", 0);
        let name = apply_profile_rules(&name, profile);
        if name.trim().is_empty() {
            PathBuf::from(".")
        } else {
            data_source_root.join(name)
        }
    };
    if show_folder != PathBuf::from(".") && !profile.dry_run {
        std::fs::create_dir_all(&show_folder)
            .with_context(|| format!("cannot create show folder {}", show_folder.display()))?;
    }

    // ── step 2: group files by parent directory ──────────────────────────
    // Each group represents one "episode location" (the folder that holds
    // the video + its siblings).
    let mut groups: HashMap<PathBuf, Vec<MediaFile>> = HashMap::new();
    for f in files.iter() {
        let p = PathBuf::from(&f.file_path);
        let dir = p.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        groups.entry(dir).or_default().push(f.clone());
    }

    // ── step 3: resolve (season, episode_title, episode_nr) for each group ─
    let mut kept: Vec<MediaFile> = Vec::new();
    let mut kept_paths: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut deleted: Vec<PathBuf> = Vec::new();
    // Map (season, episode) → season folder we created for it.
    let mut season_dirs: std::collections::HashMap<u32, PathBuf> = std::collections::HashMap::new();

    // Iterate groups in a stable order (sort by directory path).
    let mut dirs: Vec<PathBuf> = groups.keys().cloned().collect();
    dirs.sort();

    for dir in dirs {
        let group = &groups[&dir];

        // 3a: find the video file of this group.
        let video_idx = group
            .iter()
            .position(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
            .context("no VIDEO file in episode folder")?;
        let video = &group[video_idx];
        let old_video_path = PathBuf::from(&video.file_path);
        let video_ext = old_video_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "mkv".to_string());

        // 3b: figure out season/episode.
        //   - try to match an episode whose video file is in this dir.
        let ep_in_group = show
            .episodes
            .iter()
            .find(|ep| {
                ep.media_files.iter().any(|id| {
                    group.iter().any(|f| {
                        f.id == *id && f.file_type.eq_ignore_ascii_case("VIDEO")
                    })
                })
            })
            .cloned();
        let (season_nr, ep_nr, ep_title) = if let Some(ep) = ep_in_group {
            (ep.season_number, ep.episode_number, ep.title.clone())
        } else if let Some((s, e)) = parse_se_from_name(&old_video_path.to_string_lossy()) {
            // Second chance: match an episode by its (season, episode) numbers.
            match show
                .episodes
                .iter()
                .find(|ep| ep.season_number == s && ep.episode_number == e)
            {
                Some(ep) => (s, e, ep.title.clone()),
                None => (s, e, show.title.clone()),
            }
        } else {
            (1, 1, show.title.clone())
        };

        // 3c: compute target season folder + file name.
        let season_folder = if profile.season_folder_pattern.is_empty() {
            show_folder.clone()
        } else {
            let name = render_tvshow_pattern(&profile.season_folder_pattern, show, season_nr, &ep_title, ep_nr);
            let name = apply_profile_rules(&name, profile);
            let name = if name.trim().is_empty() {
                "Season {season_nr}".to_string()
            } else {
                name
            };
            match season_dirs.get(&season_nr) {
                Some(d) => d.clone(),
                None => {
                    let d = show_folder.join(name);
                    if !profile.dry_run {
                        std::fs::create_dir_all(&d)
                            .with_context(|| format!("cannot create season folder {}", d.display()))?;
                    }
                    season_dirs.insert(season_nr, d.clone());
                    d
                }
            }
        };

        let target_basename = if profile.file_pattern.is_empty() {
            old_video_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        } else {
            let name = render_tvshow_pattern(&profile.file_pattern, show, season_nr, &ep_title, ep_nr);
            let name = apply_profile_rules(&name, profile);
            if name.trim().is_empty() {
                old_video_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string()
            } else {
                name
            }
        };
        let target_video_path = season_folder.join(format!("{target_basename}.{video_ext}"));

        // 3d: move the video (abort on failure).
        if !profile.dry_run && !profile.subtitles_only && target_video_path != old_video_path {
            std::fs::rename(&old_video_path, &target_video_path).with_context(|| {
                format!(
                    "failed to move episode video {} -> {}",
                    old_video_path.display(),
                    target_video_path.display()
                )
            })?;
        }

        // 3e: update the video MediaFile record.
        {
            let mut nf = video.clone();
            if profile.subtitles_only {
                nf.file_path = old_video_path.clone();
            } else {
                nf.file_path = target_video_path.clone();
            }
            nf.file_name = nf
                .file_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            kept_paths.insert(nf.file_path.clone());
            kept.push(nf);
        }

        // 3f: NFO (newest one in the group).
        {
            let nfos: Vec<MediaFile> = group
                .iter()
                .filter(|f| f.file_type.eq_ignore_ascii_case("NFO"))
                .cloned()
                .collect();
            if let Some(src) = nfos.iter().max_by_key(|f| f.last_modified) {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let nfo_base = if profile.nfo_filename.is_empty() {
                    target_basename.clone()
                } else {
                    profile.nfo_filename.clone()
                };
                let target_name = format!("{nfo_base}.nfo");
                let target_path = season_folder.join(&target_name);
                if src_exists && target_path != src_path && !profile.dry_run {
                    if target_path.exists() {
                        std::fs::remove_file(&target_path).ok();
                    }
                    let _ = std::fs::copy(&src_path, &target_path);
                }
                let mut nf = src.clone();
                nf.file_path = if src_exists {
                    target_path.clone()
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }

        // 3g: subtitles.
        {
            let subs: Vec<MediaFile> = group
                .iter()
                .filter(|f| f.file_type.eq_ignore_ascii_case("SUBTITLE"))
                .cloned()
                .collect();
            for src in subs {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let ext = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("srt");
                let lang = src
                    .language
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let target_name = match profile.subtitle_style.as_str() {
                    "lang_forced" if !lang.is_empty() => {
                        format!("{target_basename}.{lang}.forced.{ext}")
                    }
                    "lang" if !lang.is_empty() => format!("{target_basename}.{lang}.{ext}"),
                    _ => format!("{target_basename}.{ext}"),
                };
                let target_path = season_folder.join(&target_name);
                if src_exists && target_path != src_path && !profile.dry_run {
                    if target_path.exists() {
                        std::fs::remove_file(&target_path).ok();
                    }
                    let _ = std::fs::copy(&src_path, &target_path);
                }
                let mut nf = src;
                nf.file_path = if src_exists {
                    target_path.clone()
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }

        // 3h: episode artwork (poster / fanart / banner / thumb / keyart /
        // squareart / clearart / clearlogo / logo / disc / characterart).
        // The show-level poster / fanart also live in the show folder —
        // we copy them into each season folder AND the show folder.
        let artwork_map: Vec<(&str, &str)> = vec![
            ("POSTER", "poster"),
            ("FANART", "fanart"),
            ("BANNER", "banner"),
            ("CLEARART", "clearart"),
            ("CLEARLOGO", "clearlogo"),
            ("LOGO", "logo"),
            ("DISC", "discart"),
            ("THUMB", "thumb"),
            ("KEYART", "keyart"),
            ("SQUAREART", "squareart"),
            ("SEASON_POSTER", "poster"),
            ("SEASON_FANART", "fanart"),
            ("SEASON_BANNER", "banner"),
            ("SEASON_THUMB", "thumb"),
        ];
        for (kind, standard_name) in artwork_map.iter() {
            let srcs: Vec<MediaFile> = group
                .iter()
                .filter(|f| f.file_type.eq_ignore_ascii_case(kind))
                .cloned()
                .collect();
            if let Some(src) = srcs.iter().max_by_key(|f| f.last_modified) {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let ext = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("jpg");
                let target_name = format!("{standard_name}.{ext}");
                // Season-level artwork goes in the season folder;
                // show-level goes in the show folder (only for POSTER / FANART / BANNER).
                let targets: Vec<PathBuf> = if kind.starts_with("SEASON_") {
                    vec![season_folder.join(&target_name)]
                } else {
                    let mut t = vec![season_folder.join(&target_name)];
                    if show_folder != season_folder {
                        t.push(show_folder.join(&target_name));
                    }
                    t
                };
                for target_path in &targets {
                    if src_exists && target_path != &src_path && !profile.dry_run {
                        if target_path.exists() {
                            std::fs::remove_file(target_path).ok();
                        }
                        let _ = std::fs::copy(&src_path, target_path);
                    }
                }
                // Record one MediaFile entry pointing at the season folder.
                let primary = targets.first().cloned().unwrap_or_else(|| src_path.clone());
                let mut nf = src.clone();
                nf.file_path = if src_exists {
                    primary
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }

        // 3i: actor images — relocate into the season folder, keep their name.
        {
            let actor_files: Vec<MediaFile> = group
                .iter()
                .filter(|f| {
                    f.file_type.eq_ignore_ascii_case("CHARACTERART")
                        || f.file_type.eq_ignore_ascii_case("ACTOR")
                })
                .cloned()
                .collect();
            for src in actor_files {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let target_name = src_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "actor.jpg".to_string());
                let target_path = season_folder.join(&target_name);
                if src_exists && target_path != src_path && !profile.dry_run {
                    if target_path.exists() {
                        std::fs::remove_file(&target_path).ok();
                    }
                    let _ = std::fs::copy(&src_path, &target_path);
                }
                let mut nf = src;
                nf.file_path = if src_exists {
                    target_path.clone()
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }

        // 3j: trailers (optional).
        if profile.rename_trailer {
            let trailers: Vec<MediaFile> = group
                .iter()
                .filter(|f| f.file_type.eq_ignore_ascii_case("TRAILER"))
                .cloned()
                .collect();
            for src in trailers {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let ext = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("avi");
                let target_name = format!("{target_basename}.trailer.{ext}");
                let target_path = season_folder.join(&target_name);
                if src_exists && target_path != src_path && !profile.dry_run {
                    if target_path.exists() {
                        std::fs::remove_file(&target_path).ok();
                    }
                    let _ = std::fs::copy(&src_path, &target_path);
                }
                let mut nf = src;
                nf.file_path = if src_exists {
                    target_path.clone()
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }

        // 3k: anything else — move 1:1 into the season folder.
        {
            let known: std::collections::HashSet<String> = [
                "VIDEO",
                "NFO",
                "SUBTITLE",
                "TRAILER",
                "POSTER",
                "FANART",
                "BANNER",
                "CLEARART",
                "CLEARLOGO",
                "LOGO",
                "DISC",
                "THUMB",
                "KEYART",
                "SQUAREART",
                "SEASON_POSTER",
                "SEASON_FANART",
                "SEASON_BANNER",
                "SEASON_THUMB",
                "CHARACTERART",
                "ACTOR",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let others: Vec<MediaFile> = group
                .iter()
                .filter(|f| !known.contains(&f.file_type.to_uppercase()))
                .cloned()
                .collect();
            for src in others {
                let src_path = PathBuf::from(&src.file_path);
                let src_exists = src_path.is_file();
                let target_name = src_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if target_name.is_empty() {
                    continue;
                }
                let target_path = season_folder.join(&target_name);
                if src_exists && target_path != src_path && !profile.dry_run {
                    if target_path.exists() {
                        std::fs::remove_file(&target_path).ok();
                    }
                    let _ = std::fs::copy(&src_path, &target_path);
                }
                let mut nf = src;
                nf.file_path = if src_exists {
                    target_path.clone()
                } else {
                    src_path.clone()
                };
                nf.file_name = target_name;
                kept_paths.insert(nf.file_path.clone());
                kept.push(nf);
            }
        }
    }

    // ── step 4: cleanup ──────────────────────────────────────────────────
    if profile.cleanup_unwanted {
        for f in files.iter() {
            let old_path = PathBuf::from(&f.file_path);
            if old_path.exists() && !kept_paths.contains(&old_path) {
                if profile.dry_run {
                    // Preview: report the stale file, don't delete it.
                    deleted.push(old_path.clone());
                } else if std::fs::remove_file(&old_path).is_ok() {
                    deleted.push(old_path.clone());
                }
            }
        }
        // Remove any now-empty original episode folders (not the show folder
        // and not the season folders we just created).
        if !profile.dry_run {
            for dir in groups.keys() {
                if dir != &show_folder
                    && !season_dirs.values().any(|s| s == dir)
                    && dir.exists()
                    && dir.is_dir()
                {
                    let empty = std::fs::read_dir(dir)
                        .map(|mut d| d.next().is_none())
                        .unwrap_or(true);
                    if empty {
                        let _ = std::fs::remove_dir(dir);
                    }
                }
            }
        }
    }

    Ok(TvShowRenameResult {
        show_folder,
        files: kept,
        deleted_paths: deleted,
    })
}

/// Rename many shows (synchronous).
pub fn rename_tvshows(inputs: Vec<TvShowRenameInput<'_>>) -> Result<Vec<TvShowRenameResult>> {
    let mut out = Vec::with_capacity(inputs.len());
    for i in &inputs {
        out.push(rename_tvshow(i)?);
    }
    Ok(out)
}

// ── tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tvshow::{Episode, Season};

    fn show(title: &str, year: i32) -> TvShow {
        let mut s = TvShow::new();
        s.title = title.to_string();
        s.year = Some(year);
        s
    }

    fn media_file(path: &Path, ty: &str) -> MediaFile {
        MediaFile {
            file_path: path.to_path_buf(),
            file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
            file_type: ty.to_string(),
            ..MediaFile::default()
        }
    }

    #[test]
    fn render_show_folder() {
        let s = show("Riverstone", 2021);
        let p = "${showTitle} (${showYear})";
        assert_eq!(
            render_tvshow_pattern(p, &s, 0, "", 0),
            "Riverstone (2021)"
        );
    }

    #[test]
    fn render_season_folder() {
        let s = show("Riverstone", 2021);
        let p = "Season ${seasonNr}";
        assert_eq!(
            render_tvshow_pattern(p, &s, 2, "E02 title", 2),
            "Season 2"
        );
    }

    #[test]
    fn render_episode_filename() {
        let s = show("Riverstone", 2021);
        let p = "${showTitle} - S${seasonNr2}E${episodeNr2} - ${title}";
        assert_eq!(
            render_tvshow_pattern(p, &s, 2, "The Pilot", 3),
            "Riverstone - S02E03 - The Pilot"
        );
    }

    #[test]
    fn parse_se_helper() {
        assert_eq!(
            parse_se_from_name("Show - S01E02 - Foo.mkv"),
            Some((1, 2))
        );
        assert_eq!(parse_se_from_name("s01e02.mkv"), Some((1, 2)));
        assert_eq!(parse_se_from_name("no-se.mkv"), None);
    }

    #[test]
    fn rename_moves_episode_into_season_folder() {
        let base = std::env::temp_dir().join(format!("tmm_tv_ren_{}", std::process::id()));
        let old_ep_folder = base.join("old_episode");
        std::fs::create_dir_all(&old_ep_folder).unwrap();
        let video = old_ep_folder.join("S01E02.mkv");
        std::fs::write(&video, b"v").unwrap();
        let poster = old_ep_folder.join("poster.jpg");
        std::fs::write(&poster, b"p").unwrap();
        let nfo = old_ep_folder.join("episode.nfo");
        std::fs::write(&nfo, b"<nfo/>").unwrap();

        let mut s = show("Riverstone", 2021);
        let video_mf = media_file(&video, "VIDEO");
        let poster_mf = media_file(&poster, "POSTER");
        let nfo_mf = media_file(&nfo, "NFO");
        let mut ep = Episode {
            season_number: 1,
            episode_number: 2,
            title: "Pilot".to_string(),
            ..Default::default()
        };
        ep.media_files.push(video_mf.id);
        s.seasons.push(Season::new(1));
        s.episodes.push(ep);

        let files = vec![video_mf, poster_mf, nfo_mf];

        let profile = TvShowRenamerProfile::default_profile();
        let input = TvShowRenameInput {
            show: &s,
            files,
            data_source_root: base.clone(),
            profile,
        };
        let result = rename_tvshow(&input).unwrap();
        assert_eq!(result.show_folder, base.join("Riverstone (2021)"));
        let season_dir = base.join("Riverstone (2021)").join("Season 1");
        assert!(season_dir.is_dir(), "season folder missing");
        let expected_video = season_dir.join("Riverstone - S01E02 - Pilot.mkv");
        assert!(expected_video.is_file(), "episode video not moved");
        assert!(season_dir.join("poster.jpg").is_file());
        assert!(season_dir.join("episode.nfo").is_file());
        // show-level poster was also copied.
        assert!(result.show_folder.join("poster.jpg").is_file());
        assert!(!video.exists());

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn tv_dry_run_reports_paths_without_touching_disk() {
        let base = std::env::temp_dir().join(format!("tmm_tv_dry_{}", std::process::id()));
        let old_ep_folder = base.join("old_episode");
        std::fs::create_dir_all(&old_ep_folder).unwrap();
        let video = old_ep_folder.join("S01E02.mkv");
        std::fs::write(&video, b"v").unwrap();
        let poster = old_ep_folder.join("poster.jpg");
        std::fs::write(&poster, b"p").unwrap();

        let mut s = show("Riverstone", 2021);
        let video_mf = media_file(&video, "VIDEO");
        let poster_mf = media_file(&poster, "POSTER");
        let mut ep = Episode {
            season_number: 1,
            episode_number: 2,
            title: "Pilot".to_string(),
            ..Default::default()
        };
        ep.media_files.push(video_mf.id);
        s.seasons.push(Season::new(1));
        s.episodes.push(ep);
        let files = vec![video_mf, poster_mf];

        let profile = TvShowRenamerProfile {
            dry_run: true,
            ..TvShowRenamerProfile::default_profile()
        };
        let input = TvShowRenameInput {
            show: &s,
            files,
            data_source_root: base.clone(),
            profile,
        };
        let result = rename_tvshow(&input).unwrap();
        assert_eq!(result.show_folder, base.join("Riverstone (2021)"));
        let expected = result
            .show_folder
            .join("Season 1")
            .join("Riverstone - S01E02 - Pilot.mkv");
        assert!(
            result.files.iter().any(|f| f.file_path == expected),
            "dry-run did not report the expected episode path"
        );
        // The real files must remain untouched.
        assert!(video.exists(), "original episode video was modified");
        assert!(poster.exists(), "original poster was modified");
        assert!(!result.show_folder.exists(), "dry-run must not create the show folder");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn parse_se_fallback_when_no_episode_match() {
        // No episode records — fall back to parsing S##E## from the name.
        let base = std::env::temp_dir().join(format!("tmm_tv_ren_fb_{}", std::process::id()));
        let old = base.join("old_ep");
        std::fs::create_dir_all(&old).unwrap();
        let video = old.join("Show - S02E05.mkv");
        std::fs::write(&video, b"v").unwrap();

        let s = show("Show", 2020); // no episodes
        let files = vec![media_file(&video, "VIDEO")];
        let profile = TvShowRenamerProfile::default_profile();
        let input = TvShowRenameInput {
            show: &s,
            files,
            data_source_root: base.clone(),
            profile,
        };
        let _ = rename_tvshow(&input).unwrap();
        // The parsed (2, 5) should have produced the target name.
        let expected = base
            .join("Show (2020)")
            .join("Season 2")
            .join("Show - S02E05 - Show.mkv");
        assert!(expected.is_file(), "expected video at {expected:?}");
        std::fs::remove_dir_all(&base).ok();
    }
}
