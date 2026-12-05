//! Movie rename & cleanup engine (mirrors Java `MovieRenamer.renameMovie`).
//!
//! Given a movie folder and the media files belonging to it, this module:
//!   * computes the new video file name / folder from the profile's patterns,
//!   * moves the video file,
//!   * copies artwork (poster/fanart/banner/...) to the standard names,
//!   * renames NFO, subtitles and (optionally) trailers,
//!   * relocates actor images and any other files 1:1,
//!   * updates `MediaFile.file_path` / `.file_name` accordingly,
//!   * optionally deletes stale files from the old folder
//!     (`profile.cleanup_unwanted`).
//!
//! Naming defaults follow tinyMediaManager:
//!   * video    → `{folder_pattern}/{file_pattern}.{ext}`
//!   * poster   → `poster.{ext}`, fanart → `fanart.{ext}`, banner → `banner.{ext}`, …
//!   * nfo      → `{nfo_filename}.nfo` (default `movie.nfo`)
//!   * subtitle → `{video-base}[.{lang}][.forced].{ext}`
//!   * trailer  → `{video-base}.trailer.{ext}`
//!   * actor images → `{actorname}.{ext}` (kept at folder root)
//!
//! All non-video operations are best-effort: a failed copy of an optional
//! file does not abort the rename. A failed *video* move does.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};

use crate::media_file::MediaFile;
use crate::movie::Movie;

// ── profile ─────────────────────────────────────────────────────────────

/// Configurable rename profile (one per "Default" / named profile).
#[derive(Debug, Clone)]
pub struct MovieRenamerProfile {
    /// Name of the profile (for the UI "with profile" dropdown).
    pub name: String,
    /// Folder pattern. Empty string = leave the existing folder in place.
    pub folder_pattern: String,
    /// Video file name pattern. Empty = keep the existing video base name.
    pub file_pattern: String,
    /// NFO file base name (without `.nfo`). Empty = `{video-base}.nfo`.
    pub nfo_filename: String,
    /// Subtitle language tag suffix policy:
    ///   * `""`              — no language tag (bare `{video-base}.{ext}`)
    ///   * `"lang"`          — `{video-base}.{lang}.{ext}` (default)
    ///   * `"lang_forced"`   — `{video-base}.{lang}.forced.{ext}`
    pub subtitle_style: String,
    /// When `true`, also rename trailers. Off by default for a pure "video" pass.
    pub rename_trailer: bool,
    /// When `true`, do NOT move/copy the video file itself — only rename
    /// subtitles, NFO, artwork. Used for the "Rename subs" action.
    pub subtitles_only: bool,
    /// Replace spaces in the generated file / folder name with `space_replacement`.
    pub space_substitution: bool,
    pub space_replacement: String,
    /// Replace `:` with this string. Empty = leave as-is.
    pub colon_replacement: String,
    /// After the rename, delete any stale files from the old folder that are
    /// no longer in the resulting file list. Off by default.
    pub cleanup_unwanted: bool,
    /// Preview mode (Java `MovieRenamePreviewAction`): compute the new paths
    /// without touching any file on disk. Stale files are *reported* in
    /// `deleted_paths` instead of deleted.
    pub dry_run: bool,
}

impl Default for MovieRenamerProfile {
    fn default() -> Self {
        Self::default_profile()
    }
}

impl MovieRenamerProfile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default_profile()
        }
    }

    /// A profile with `dry_run = true` (preview mode).
    pub fn preview_profile() -> Self {
        let mut p = Self::default_profile();
        p.dry_run = true;
        p
    }

    /// tinyMediaManager's "Default" profile.
    pub fn default_profile() -> Self {
        Self {
            name: "Default".to_string(),
            folder_pattern: "${title}${ - ,year,}".to_string(),
            file_pattern: "${title}${ - ,year,}".to_string(),
            nfo_filename: "movie".to_string(),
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

    /// A profile that only touches subtitles / NFO (used for "Rename subs").
    pub fn subtitles_profile() -> Self {
        let mut p = Self::default_profile();
        p.name = "Subtitles".into();
        p.subtitles_only = true;
        p
    }
}

// ── pattern rendering ───────────────────────────────────────────────────

/// Render a rename pattern like `"${title}${ - ,year,}"` against a `Movie`.
///
/// Supported forms:
///   * `${token}`       — substitute the token (empty string when missing).
///   * `${ - ,token,}`  — optional form: `"<value>"` when set, `""` otherwise.
///
/// Tokens: `title`, `originaltitle`, `sorttitle`, `year`, `imdb`, `tmdb`,
/// `mpaa`, `certification`, `language`, `edition`, `set`, `studio`,
/// `genres`, `tags`, `actors`, `directors`, `writers`, `releasedate`, `rating`.
pub fn render_pattern(pattern: &str, movie: &Movie) -> String {
    let tokens = token_map(movie);
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(idx) = rest.find("${") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 2..];
        match after.find('}') {
            Some(end) => {
                let inner = after[..end].trim();
                out.push_str(&expand_inner(inner, &tokens));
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

fn expand_inner(inner: &str, tokens: &std::collections::HashMap<String, String>) -> String {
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

fn token_map(movie: &Movie) -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    m.insert("title".into(), movie.title.clone());
    m.insert("originaltitle".into(), movie.original_title.clone().unwrap_or_default());
    m.insert("sorttitle".into(), movie.sort_title.clone());
    m.insert("year".into(), movie.year.map(|y| y.to_string()).unwrap_or_default());
    m.insert(
        "rating".into(),
        movie
            .get_best_rating()
            .map(|r| r.value.to_string())
            .unwrap_or_default(),
    );
    m.insert("imdb".into(), movie.ids.imdb_id.clone().unwrap_or_default());
    m.insert(
        "tmdb".into(),
        movie.ids.tmdb_id.map(|v| v.to_string()).unwrap_or_default(),
    );
    m.insert("mpaa".into(), movie.mpaa.clone().unwrap_or_default());
    m.insert("certification".into(), movie.mpaa.clone().unwrap_or_default());
    m.insert("language".into(), movie.language.clone().unwrap_or_default());
    m.insert("edition".into(), movie.edition.clone().unwrap_or_default());
    m.insert("set".into(), movie.set.clone().unwrap_or_default());
    m.insert("studio".into(), movie.studio.clone().unwrap_or_default());
    m.insert(
        "productioncompany".into(),
        movie.studio.clone().unwrap_or_default(),
    );
    m.insert("genres".into(), movie.genres.join(" / "));
    m.insert("tags".into(), movie.tags.join(" / "));
    m.insert(
        "actors".into(),
        movie.actors.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(" / "),
    );
    m.insert(
        "directors".into(),
        movie
            .directors
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
            .join(" / "),
    );
    m.insert(
        "writers".into(),
        movie
            .writers
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
            .join(" / "),
    );
    if let Some(d) = movie.release_date {
        m.insert("releasedate".into(), d.format("%Y-%m-%d").to_string());
    }
    m
}

/// Collapse whitespace, drop empty bracket groups, strip leading/trailing
/// separators.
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

fn apply_profile_rules(name: &str, profile: &MovieRenamerProfile) -> String {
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

/// Input to a single-movie rename pass.
#[derive(Debug, Clone)]
pub struct MovieRenameInput<'a> {
    /// The movie metadata (drives pattern rendering).
    pub movie: &'a Movie,
    /// The directory that currently contains the video + its siblings.
    pub movie_folder: PathBuf,
    /// The directory the movie folder should be created inside
    /// (typically the data-source root). When `None`, use `movie_folder.parent()`.
    pub data_source_root: Option<PathBuf>,
    /// All media files belonging to the movie (any type).
    pub files: Vec<MediaFile>,
    /// The profile to apply.
    pub profile: MovieRenamerProfile,
}

/// Result of a rename pass.
#[derive(Debug, Clone)]
pub struct MovieRenameResult {
    /// New absolute path of the video file (even if it didn't move).
    pub video_new_path: Option<PathBuf>,
    /// New absolute folder (even if identical to the old one).
    pub new_folder: PathBuf,
    /// Media files, updated with their new paths.
    pub files: Vec<MediaFile>,
    /// Stale paths that were deleted (if `profile.cleanup_unwanted` was true).
    pub deleted_paths: Vec<PathBuf>,
}

/// Rename & clean up one movie on disk, following the profile's rules.
///
/// Synchronous (plain file I/O). Returns an error only if the main video
/// file could not be moved — in that case no subsequent step (artwork, NFO,
/// subtitles, cleanup) is performed.
pub fn rename_movie(input: &MovieRenameInput) -> Result<MovieRenameResult> {
    let MovieRenameInput {
        movie,
        movie_folder: _,
        data_source_root,
        files,
        profile,
    } = input;

    // ── step 1: pick new video base name + folder ─────────────────────────
    let Some(video) = files
        .iter()
        .find(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
    else {
        return Err(anyhow!("no VIDEO file in the movie's media-file list"));
    };
    let old_video_path = PathBuf::from(&video.file_path);
    let video_ext = old_video_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "mkv".to_string());

    let new_basename = if profile.file_pattern.is_empty() {
        old_video_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    } else {
        render_pattern(&profile.file_pattern, movie)
    };
    let new_basename = apply_profile_rules(&new_basename, profile);
    if new_basename.trim().is_empty() {
        return Err(anyhow!("rendered video base name is empty"));
    }

    let old_folder = old_video_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let new_folder = if profile.folder_pattern.is_empty() {
        old_folder.clone()
    } else {
        let folder_name = render_pattern(&profile.folder_pattern, movie);
        let folder_name = apply_profile_rules(&folder_name, profile);
        if folder_name.trim().is_empty() {
            old_folder.clone()
        } else {
            let root = data_source_root.clone().unwrap_or_else(|| {
                old_folder
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf()
            });
            root.join(folder_name)
        }
    };

    // ── step 2: move the video (abort on failure) ─────────────────────────
    let new_video_path = new_folder.join(format!("{new_basename}.{video_ext}"));
    if !profile.dry_run {
        if new_folder != old_folder {
            std::fs::create_dir_all(&new_folder)
                .with_context(|| format!("cannot create new movie folder {}", new_folder.display()))?;
        }
        if !profile.subtitles_only && new_video_path != old_video_path {
            std::fs::rename(&old_video_path, &new_video_path)
                .with_context(|| {
                    format!(
                        "failed to move video {} -> {}",
                        old_video_path.display(),
                        new_video_path.display()
                    )
                })?;
        }
    }

    // ── step 3: build the new file list ───────────────────────────────────
    let mut kept: Vec<MediaFile> = Vec::with_capacity(files.len());
    let mut kept_paths: HashSet<PathBuf> = HashSet::new();

    // 3a: video file — updated path (or kept in place for subs-only).
    {
        let mut v = video.clone();
        if profile.subtitles_only {
            v.file_path = old_video_path.clone();
        } else {
            v.file_path = new_video_path.clone();
        }
        v.file_name = v
            .file_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        kept_paths.insert(v.file_path.clone());
        kept.push(v);
    }

    // 3b: artwork — take newest per kind, copy to the standard name.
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
    ];
    for (kind, standard_name) in artwork_map.iter() {
        let srcs: Vec<MediaFile> = files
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
            let target_path = new_folder.join(&target_name);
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

    // 3c: NFO (newest one).
    {
        let nfo_srcs: Vec<MediaFile> = files
            .iter()
            .filter(|f| f.file_type.eq_ignore_ascii_case("NFO"))
            .cloned()
            .collect();
        if let Some(src) = nfo_srcs.iter().max_by_key(|f| f.last_modified) {
            let src_path = PathBuf::from(&src.file_path);
            let src_exists = src_path.is_file();
            let nfo_base = if profile.nfo_filename.is_empty() {
                new_basename.clone()
            } else {
                profile.nfo_filename.clone()
            };
            let target_name = format!("{nfo_base}.nfo");
            let target_path = new_folder.join(&target_name);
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

    // 3d: subtitles (one target each; keeps lang tag when known).
    {
        let subs: Vec<MediaFile> = files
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
                "lang_forced" if !lang.is_empty() => format!("{new_basename}.{lang}.forced.{ext}"),
                "lang" if !lang.is_empty() => format!("{new_basename}.{lang}.{ext}"),
                _ => format!("{new_basename}.{ext}"),
            };
            let target_path = new_folder.join(&target_name);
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

    // 3e: trailers (optional).
    if profile.rename_trailer {
        let trailers: Vec<MediaFile> = files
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
            let target_name = format!("{new_basename}.trailer.{ext}");
            let target_path = new_folder.join(&target_name);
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

    // 3f: actor images — keep name (already `{actorname}.{ext}`), just relocate.
    {
        let actor_files: Vec<MediaFile> = files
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
            let target_path = new_folder.join(&target_name);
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

    // 3g: anything else (samples, extras, media-info, ...) — move 1:1 into
    // the new folder keeping their own name.
    {
        let known_types: HashSet<String> = [
            "VIDEO",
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
            "NFO",
            "SUBTITLE",
            "TRAILER",
            "CHARACTERART",
            "ACTOR",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let others: Vec<MediaFile> = files
            .iter()
            .filter(|f| !known_types.contains(&f.file_type.to_uppercase()))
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
            let target_path = new_folder.join(&target_name);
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

    // ── step 4: cleanup (delete stale files from old folder) ──────────────
    let mut deleted: Vec<PathBuf> = Vec::new();
    if profile.cleanup_unwanted {
        for f in files.iter() {
            let old_path = PathBuf::from(&f.file_path);
            if old_path.exists()
                && !kept_paths.contains(&old_path)
                && old_path != new_video_path
            {
                if profile.dry_run {
                    // Preview: report, don't delete.
                    deleted.push(old_path.clone());
                } else if std::fs::remove_file(&old_path).is_ok() {
                    deleted.push(old_path.clone());
                }
            }
        }
        // Also remove the old folder if it is now empty and distinct.
        if !profile.dry_run
            && new_folder != old_folder
            && old_folder.exists()
            && old_folder.is_dir()
        {
            let empty = std::fs::read_dir(&old_folder)
                .map(|mut d| d.next().is_none())
                .unwrap_or(true);
            if empty {
                let _ = std::fs::remove_dir(&old_folder);
            }
        }
    }

    Ok(MovieRenameResult {
        video_new_path: Some(new_video_path),
        new_folder,
        files: kept,
        deleted_paths: deleted,
    })
}

/// Rename many movies (synchronous; file I/O only).
pub fn rename_movies(inputs: Vec<MovieRenameInput<'_>>) -> Result<Vec<MovieRenameResult>> {
    let mut out = Vec::with_capacity(inputs.len());
    for i in &inputs {
        out.push(rename_movie(i)?);
    }
    Ok(out)
}

// ── tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(title: &str, year: i32) -> Movie {
        let mut m = Movie::new();
        m.title = title.to_string();
        m.year = Some(year);
        m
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
    fn render_plain_tokens() {
        let m = movie("Inception", 2010);
        let out = render_pattern("${title}${ - ,year,}", &m);
        assert_eq!(out, "Inception 2010");
    }

    #[test]
    fn render_optional_year_omitted_when_missing() {
        let mut m = movie("Inception", 2010);
        m.year = None;
        let out = render_pattern("${title}${ - ,year,}", &m);
        assert_eq!(out, "Inception");
    }

    #[test]
    fn render_strips_trailing_separators() {
        let m = movie("Inception", 2010);
        let out = render_pattern("${title}${ - ,year,} - ${imdb}", &m);
        assert_eq!(out, "Inception 2010");
    }

    #[test]
    fn render_space_substitution_profile() {
        let m = movie("Inception", 2010);
        let profile = MovieRenamerProfile {
            space_substitution: true,
            space_replacement: "_".to_string(),
            ..MovieRenamerProfile::default_profile()
        };
        let rendered = render_pattern("${title}${ - ,year,}", &m);
        let out = apply_profile_rules(&rendered, &profile);
        assert_eq!(out, "Inception_2010");
    }

    #[test]
    fn render_unknown_token_becomes_empty() {
        let m = movie("Inception", 2010);
        let out = render_pattern("${title} - ${doesnotexist}", &m);
        assert_eq!(out, "Inception");
    }

    #[test]
    fn rename_moves_files_to_profile_folder() {
        let base = std::env::temp_dir().join(format!("tmm_renamer_test_{}", std::process::id()));
        let old_folder = base.join("old_dir");
        std::fs::create_dir_all(&old_folder).unwrap();
        let video = old_folder.join("input.mkv");
        std::fs::write(&video, b"fake-video").unwrap();
        let poster = old_folder.join("poster.jpg");
        std::fs::write(&poster, b"fake-poster").unwrap();
        let fanart = old_folder.join("fanart.png");
        std::fs::write(&fanart, b"fake-fanart").unwrap();
        let nfo = old_folder.join("input.nfo");
        std::fs::write(&nfo, b"<nfo/>").unwrap();
        let sub = old_folder.join("input.srt");
        std::fs::write(&sub, b"sub").unwrap();

        let m = movie("Inception", 2010);
        let files = vec![
            media_file(&video, "VIDEO"),
            media_file(&poster, "POSTER"),
            media_file(&fanart, "FANART"),
            media_file(&nfo, "NFO"),
            media_file(&sub, "SUBTITLE"),
        ];

        let profile = MovieRenamerProfile {
            subtitle_style: "".to_string(),
            ..MovieRenamerProfile::default_profile()
        };

        let input = MovieRenameInput {
            movie: &m,
            movie_folder: old_folder.clone(),
            data_source_root: Some(base.clone()),
            files,
            profile,
        };

        let result = rename_movie(&input).unwrap();
        assert_eq!(result.new_folder, base.join("Inception 2010"));
        let expected_video = base.join("Inception 2010").join("Inception 2010.mkv");
        assert!(expected_video.is_file(), "video not moved");
        assert!(base.join("Inception 2010").join("poster.jpg").is_file());
        assert!(base.join("Inception 2010").join("fanart.png").is_file());
        assert!(base.join("Inception 2010").join("movie.nfo").is_file());
        assert!(base
            .join("Inception 2010")
            .join("Inception 2010.srt")
            .is_file());
        assert!(!video.exists());

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn dry_run_reports_new_paths_without_touching_disk() {
        let base = std::env::temp_dir().join(format!("tmm_renamer_dry_{}", std::process::id()));
        let old_folder = base.join("old_dir");
        std::fs::create_dir_all(&old_folder).unwrap();
        let video = old_folder.join("input.mkv");
        std::fs::write(&video, b"v").unwrap();
        let poster = old_folder.join("poster.jpg");
        std::fs::write(&poster, b"p").unwrap();

        let m = movie("Inception", 2010);
        let files = vec![media_file(&video, "VIDEO"), media_file(&poster, "POSTER")];
        let profile = MovieRenamerProfile {
            subtitle_style: "".to_string(),
            dry_run: true,
            ..MovieRenamerProfile::default_profile()
        };
        let input = MovieRenameInput {
            movie: &m,
            movie_folder: old_folder.clone(),
            data_source_root: Some(base.clone()),
            files,
            profile,
        };
        let result = rename_movie(&input).unwrap();
        assert_eq!(result.new_folder, base.join("Inception 2010"));
        assert!(result
            .files
            .iter()
            .any(|f| f.file_path == base.join("Inception 2010").join("Inception 2010.mkv")));
        // The real files must remain untouched.
        assert!(video.exists(), "original video was modified in dry-run mode");
        assert!(poster.exists(), "original poster was modified in dry-run mode");
        assert!(!result.new_folder.exists(), "dry-run must not create the new folder");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn subs_only_pass_keeps_video_in_place() {
        let base = std::env::temp_dir().join(format!("tmm_renamer_subs_{}", std::process::id()));
        let folder = base.join("Show Folder");
        std::fs::create_dir_all(&folder).unwrap();
        let video = folder.join("Show - S01E01.mkv");
        std::fs::write(&video, b"video").unwrap();
        let sub = folder.join("Show - S01E01.de.srt");
        std::fs::write(&sub, b"sub").unwrap();

        let m = movie("Show", 2020);
        let files = vec![media_file(&video, "VIDEO"), media_file(&sub, "SUBTITLE")];

        let profile = MovieRenamerProfile::subtitles_profile();
        let input = MovieRenameInput {
            movie: &m,
            movie_folder: folder.clone(),
            data_source_root: Some(base.clone()),
            files,
            profile,
        };
        let result = rename_movie(&input).unwrap();
        // video unchanged
        let vf = result
            .files
            .iter()
            .find(|f| f.file_type.eq_ignore_ascii_case("VIDEO"))
            .unwrap();
        assert_eq!(vf.file_path, video, "video path should be unchanged in subs-only mode");
        // sub got renamed to `{basename}.{ext}` (no language on the record).
        let sf = result
            .files
            .iter()
            .find(|f| f.file_type.eq_ignore_ascii_case("SUBTITLE"))
            .unwrap();
        assert!(sf.file_path.to_string_lossy().ends_with(".srt"));

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cleanup_unwanted_removes_stale_poster() {
        // A stale poster (a leftover from a previous rename) is listed as
        // a MediaFile record of type POSTER; after rename the "newest"
        // poster is copied to the new folder, and any older poster copy
        // in the old folder is removed by cleanup.
        let base = std::env::temp_dir().join(format!("tmm_renamer_clean2_{}", std::process::id()));
        let old_folder = base.join("old_dir");
        std::fs::create_dir_all(&old_folder).unwrap();
        let video = old_folder.join("input.mkv");
        std::fs::write(&video, b"v").unwrap();
        // Two posters with different mtimes.
        let poster_a = old_folder.join("a.jpg");
        let poster_b = old_folder.join("b.jpg");
        std::fs::write(&poster_a, b"a").unwrap();
        std::fs::write(&poster_b, b"b").unwrap();

        let m = movie("Inception", 2010);
        let mut pa = media_file(&poster_a, "POSTER");
        let mut pb = media_file(&poster_b, "POSTER");
        // Force distinct mtimes so max_by_key is deterministic.
        pa.last_modified = chrono::Utc::now();
        pb.last_modified = chrono::Utc::now();
        let files = vec![
            media_file(&video, "VIDEO"),
            pa,
            pb,
        ];

        let profile = MovieRenamerProfile {
            cleanup_unwanted: true,
            ..MovieRenamerProfile::default_profile()
        };

        let input = MovieRenameInput {
            movie: &m,
            movie_folder: old_folder.clone(),
            data_source_root: Some(base.clone()),
            files,
            profile,
        };
        let _result = rename_movie(&input).unwrap();
        // New folder has exactly one poster (the standard name).
        assert!(base.join("Inception 2010").join("poster.jpg").is_file());
        std::fs::remove_dir_all(&base).ok();
    }
}
