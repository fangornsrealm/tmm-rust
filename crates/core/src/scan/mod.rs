//! Media-file discovery and data-provider search prefill.
//!
//! This module recursively walks a directory tree to find media files and turns
//! them into a search prefill for identifying the media at an external data
//! provider (TMDB, Trakt, ...):
//!
//! * **Movies** — one media file is one movie. The prefill is the embedded
//!   title when available, otherwise a cleaned file name.
//! * **TV shows** — media files are grouped into a show. A show is the
//!   directory that contains its files; a "Season 1" / "S01" style directory is
//!   promoted to its parent. The prefill is the show directory name, or a
//!   common prefix of the file names / embedded titles when the directory name
//!   is not useful.
//!
//! The embedded title is *not* extracted here (that lives in the scraper's
//! mediainfo parser); callers pass a resolver closure so this stays free of
//! any media-probe dependency.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::entities::MediaFileType;

/// File extensions we treat as media (the walk keeps these, drops the rest).
const VIDEO_EXT: &[&str] = &["mkv", "mp4", "avi", "mov", "wmv", "flv", "m2ts", "m2v", "ts", "mpg", "mpeg", "webm"];
const AUDIO_EXT: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "wma", "wav", "opus"];
const SUBTITLE_EXT: &[&str] = &["srt", "ass", "ssa", "sub", "idx"];
const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// A single media file discovered while walking a tree.
#[derive(Debug, Clone)]
pub struct MediaFileEntry {
    pub path: PathBuf,
    pub file_type: MediaFileType,
}

/// Where a search prefill string came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefillSource {
    /// Movie: the (cleaned) file name.
    FileName,
    /// Movie: an embedded title read from the file.
    EmbeddedTitle,
    /// TV show: the show directory name.
    DirectoryName,
    /// TV show: a common prefix of the file names / embedded titles.
    CommonPrefix,
}

/// A movie identified from a single media file, ready to prefill a search box.
#[derive(Debug, Clone)]
pub struct MoviePrefill {
    /// The media file that represents this movie.
    pub path: PathBuf,
    /// Text to prefill the data-provider search box with.
    pub search_prefill: String,
    /// How `search_prefill` was derived.
    pub prefill_source: PrefillSource,
}

/// A TV show identified from the media files grouped under one show directory.
#[derive(Debug, Clone)]
pub struct TvShowGroup {
    /// The directory that groups this show (after any season-dir promotion).
    pub directory: PathBuf,
    /// The media files that belong to this show.
    pub files: Vec<PathBuf>,
    /// Text to prefill the data-provider search box with.
    pub search_prefill: String,
    /// How `search_prefill` was derived.
    pub prefill_source: PrefillSource,
}

/// Classify a path into a [`MediaFileType`] from its extension.
pub fn file_type_from_path(path: &Path) -> MediaFileType {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return MediaFileType::UNKNOWN;
    };
    let ext = ext.to_lowercase();
    if VIDEO_EXT.contains(&ext.as_str()) {
        MediaFileType::VIDEO
    } else if AUDIO_EXT.contains(&ext.as_str()) {
        MediaFileType::AUDIO
    } else if SUBTITLE_EXT.contains(&ext.as_str()) {
        MediaFileType::SUBTITLE
    } else if IMAGE_EXT.contains(&ext.as_str()) {
        MediaFileType::POSTER
    } else {
        MediaFileType::UNKNOWN
    }
}

/// Whether `path` points at a media file (video / audio / subtitle / image).
pub fn is_media_file(path: &Path) -> bool {
    !matches!(file_type_from_path(path), MediaFileType::UNKNOWN)
}

/// Recursively walk `root` and collect every media file, in path order.
///
/// Non-media files (e.g. `nfo`, `txt`, `.nomedia`) and media folders we don't
/// understand are simply skipped. Read errors on a single entry are ignored so
/// one unreadable subtree does not abort the whole scan.
pub fn walk_media_files(root: &Path) -> Vec<MediaFileEntry> {
    let mut out = Vec::new();
    walk_into(root, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn walk_into(dir: &Path, out: &mut Vec<MediaFileEntry>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk_into(&path, out);
        } else if file_type.is_file() {
            let Some(kind) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let kind = kind.to_lowercase();
            let Some(mapped) = media_type(&kind) else {
                continue;
            };
            out.push(MediaFileEntry { path, file_type: mapped });
        }
    }
}

fn media_type(ext: &str) -> Option<MediaFileType> {
    if VIDEO_EXT.contains(&ext) {
        Some(MediaFileType::VIDEO)
    } else if AUDIO_EXT.contains(&ext) {
        Some(MediaFileType::AUDIO)
    } else if SUBTITLE_EXT.contains(&ext) {
        Some(MediaFileType::SUBTITLE)
    } else if IMAGE_EXT.contains(&ext) {
        Some(MediaFileType::POSTER)
    } else {
        None
    }
}

/// Build a movie prefill: embedded title if present, else a cleaned file name.
pub fn movie_prefill(path: &Path, embedded_title: Option<&str>) -> MoviePrefill {
    if let Some(title) = embedded_title.map(str::trim).filter(|t| !t.is_empty()) {
        return MoviePrefill {
            path: path.to_path_buf(),
            search_prefill: title.to_string(),
            prefill_source: PrefillSource::EmbeddedTitle,
        };
    }
    MoviePrefill {
        path: path.to_path_buf(),
        search_prefill: cleaned_stem(path),
        prefill_source: PrefillSource::FileName,
    }
}

/// One movie per video file found under `root`.
pub fn movies_prefill<F: Fn(&Path) -> Option<String>>(
    entries: &[MediaFileEntry],
    embedded_title: F,
) -> Vec<MoviePrefill> {
    entries
        .iter()
        .filter(|e| e.file_type == MediaFileType::VIDEO)
        .map(|e| movie_prefill(&e.path, embedded_title(&e.path).as_deref()))
        .collect()
}

/// Group the media files under `root` into TV shows and derive a prefill each.
pub fn tv_shows_prefill<F: Fn(&Path) -> Option<String>>(
    entries: &[MediaFileEntry],
    embedded_title: F,
) -> Vec<TvShowGroup> {
    // Group video files by their resolved show directory.
    let mut groups: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.file_type == MediaFileType::VIDEO) {
        let dir = show_directory(&e.path);
        groups.entry(dir).or_default().push(e.path.clone());
    }

    groups
        .into_iter()
        .map(|(directory, mut files)| {
            files.sort();
            let (prefill, source) = show_search_prefill(&directory, &files, &embedded_title);
            TvShowGroup {
                directory,
                files,
                search_prefill: prefill,
                prefill_source: source,
            }
        })
        .collect()
}

/// Resolve the show directory for a media file: the immediate parent, promoted
/// to its parent when the parent looks like a season directory.
fn show_directory(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let name = parent
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if is_season_directory(&name) {
        parent
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or(parent)
    } else {
        parent
    }
}

/// Heuristic: does a directory name look like a "season" folder?
fn is_season_directory(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return false;
    }
    if n.starts_with("season") {
        return true;
    }
    // "s01", "s1", "s011"
    if let Some(rest) = n.strip_prefix('s') {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    // bare season number: "1", "01", "12"
    n.chars().all(|c| c.is_ascii_digit())
}

/// Parse a `(season, episode)` pair from a file name or episode title.
///
/// Recognised (case-insensitive, searched anywhere in the string):
///   `S01E02` / `s1e2` / `S1 E2`   -> `(1, 2)`
///   `1x02` / `1x2`                -> `(1, 2)`
///   `Season 1 Episode 2`          -> `(1, 2)`
///   `E02` / `Episode 2`           -> `(0, 2)`   (season unknown -> 0)
///
/// Returns `None` when no season/episode can be determined. Bare 3-digit
/// numbers ("102") are intentionally not matched to avoid false positives on
/// years, part numbers, etc.
pub fn parse_season_episode(s: &str) -> Option<(u32, u32)> {
    let t = s.to_lowercase();
    lazy_static_patterns(t)
}

/// The compiled patterns for [`parse_season_episode`].
fn lazy_static_patterns(t: String) -> Option<(u32, u32)> {
    use std::sync::OnceLock;
    static SE: OnceLock<regex::Regex> = OnceLock::new();
    static SE_NO_SEP: OnceLock<regex::Regex> = OnceLock::new();
    static XSEP: OnceLock<regex::Regex> = OnceLock::new();
    static WORD: OnceLock<regex::Regex> = OnceLock::new();
    static EP: OnceLock<regex::Regex> = OnceLock::new();

    // A `Regex` clone is cheap (shared interior), so returning an owned value
    // avoids lifetime issues with the closure.
    let rx = |slot: &'static OnceLock<regex::Regex>, pat: &'static str| {
        slot.get_or_init(|| regex::Regex::new(pat).unwrap()).clone()
    };

    // s<season>e<episode>
    if let Some(caps) = rx(&SE, r"s(\d{1,2})\s*e(\d{1,3})").captures(&t) {
        return Some((caps[1].parse().unwrap(), caps[2].parse().unwrap()));
    }
    // s<season> <separator> <episode>  (e.g. "s01 02")
    if let Some(caps) = rx(&SE_NO_SEP, r"s(\d{1,2})[ ._-]+(\d{1,3})").captures(&t) {
        return Some((caps[1].parse().unwrap(), caps[2].parse().unwrap()));
    }
    // <season>x<episode>
    if let Some(caps) = rx(&XSEP, r"\b(\d{1,2})x(\d{1,3})\b").captures(&t) {
        return Some((caps[1].parse().unwrap(), caps[2].parse().unwrap()));
    }
    // "season N episode M"
    if let Some(caps) = rx(&WORD, r"season\s*(\d{1,2})\s*episode\s*(\d{1,3})").captures(&t) {
        return Some((caps[1].parse().unwrap(), caps[2].parse().unwrap()));
    }
    // Standalone "e<episode>" or "episode <n>" -> season unknown.
    if let Some(caps) = rx(&EP, r"(?:\be(\d{1,3})\b|episode\s*(\d{1,3})\b)").captures(&t) {
        let ep = caps.get(1).or(caps.get(2))?.as_str().parse().unwrap();
        return Some((0, ep));
    }
    None
}

/// Whether a candidate prefix looks like a usable show-name search term.
fn is_meaningful_show_prefix(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    s.chars().count() >= 3 && !first.is_ascii_digit()
}

/// Choose the best search prefill for a show and how it was derived.
///
/// Priority:
/// 1. Files sit directly in a (non-season) show directory  -> that directory name.
/// 2. Files sit in a season directory:
///    a. a meaningful common prefix of the file names, or
///    b. a meaningful common prefix of the embedded titles, or
///    c. the (season-promoted) show directory name.
fn show_search_prefill<F: Fn(&Path) -> Option<String>>(
    directory: &Path,
    files: &[PathBuf],
    embedded_title: F,
) -> (String, PrefillSource) {
    let in_season_dir = files
        .first()
        .and_then(|f| f.parent())
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .map(|n| is_season_directory(&n))
        .unwrap_or(false);

    // 1) Canonical "one directory per show": files live directly in the show dir.
    if !in_season_dir {
        if let Some(name) = directory.file_name().and_then(|s| s.to_str()) {
            let cleaned = clean_for_search(name);
            if !cleaned.is_empty() {
                return (cleaned, PrefillSource::DirectoryName);
            }
        }
    }

    // 2a) Common prefix of the (cleaned) file stems.
    let stems: Vec<String> = files
        .iter()
        .map(|f| cleaned_stem(f))
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(prefix) = common_prefix(&stems) {
        if is_meaningful_show_prefix(&prefix) {
            return (prefix, PrefillSource::CommonPrefix);
        }
    }

    // 2b) Common prefix of embedded titles, when present.
    let titles: Vec<String> = files
        .iter()
        .filter_map(|f| embedded_title(f))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if let Some(prefix) = common_prefix(&titles) {
        if is_meaningful_show_prefix(&prefix) {
            return (prefix, PrefillSource::CommonPrefix);
        }
    }

    // 2c) Fall back to the show directory name, then the first file stem.
    if let Some(name) = directory.file_name().and_then(|s| s.to_str()) {
        let cleaned = clean_for_search(name);
        if !cleaned.is_empty() {
            return (cleaned, PrefillSource::DirectoryName);
        }
    }
    (
        stems.first().cloned().unwrap_or_else(|| "tv show".to_string()),
        PrefillSource::CommonPrefix,
    )
}

/// The file stem with separators normalised for a readable search term.
pub fn cleaned_stem(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    clean_for_search(&stem)
}

/// Normalise a raw name/stem into a cleaner search term: separators to spaces,
/// collapse whitespace, trim. Case is preserved.
fn clean_for_search(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    // Collapse repeated whitespace and trim.
    let collapsed: Vec<&str> = out.split_whitespace().collect();
    collapsed.join(" ")
}

/// Case-insensitive common prefix of a set of strings, returned in the case of
/// the first item. Returns `None` if the input is empty or there is no common
/// prefix.
fn common_prefix(items: &[String]) -> Option<String> {
    let first = items.first()?;
    let first_chars: Vec<char> = first.chars().collect();
    let mut len = first_chars.len();
    for other in items.iter().skip(1) {
        let o: Vec<char> = other.chars().collect();
        let shared = first_chars
            .iter()
            .zip(o.iter())
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        len = len.min(shared);
        if len == 0 {
            return None;
        }
    }
    Some(first_chars[..len].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn classifies_extensions() {
        assert_eq!(file_type_from_path(Path::new("a.mkv")), MediaFileType::VIDEO);
        assert_eq!(file_type_from_path(Path::new("a.MP4")), MediaFileType::VIDEO);
        assert_eq!(file_type_from_path(Path::new("a.flac")), MediaFileType::AUDIO);
        assert_eq!(file_type_from_path(Path::new("a.srt")), MediaFileType::SUBTITLE);
        assert_eq!(file_type_from_path(Path::new("a.jpg")), MediaFileType::POSTER);
        assert_eq!(file_type_from_path(Path::new("a.txt")), MediaFileType::UNKNOWN);
        assert!(!is_media_file(Path::new("a.txt")));
        assert!(is_media_file(Path::new("a.mkv")));
    }

    #[test]
    fn movie_prefill_prefers_embedded_title() {
        let path = Path::new("/x/abc123.mkv");
        let with_title = movie_prefill(path, Some("Inception (2010)"));
        assert_eq!(with_title.search_prefill, "Inception (2010)");
        assert_eq!(with_title.prefill_source, PrefillSource::EmbeddedTitle);

        let from_name = movie_prefill(path, None);
        assert_eq!(from_name.search_prefill, "abc123");
        assert_eq!(from_name.prefill_source, PrefillSource::FileName);
    }

    #[test]
    fn cleaned_stem_normalises_separators() {
        assert_eq!(cleaned_stem(Path::new("/x/My_Show- S01E01.mkv")), "My Show S01E01");
        assert_eq!(cleaned_stem(Path::new("/x/a__b.mkv")), "a b");
    }

    #[test]
    fn common_prefix_is_case_insensitive() {
        let items = vec!["Inception 2010".into(), "Inception 2011".into()];
        assert_eq!(common_prefix(&items), Some("Inception 201".into()));
        assert_eq!(common_prefix(&["abc".into(), "xyz".into()]), None);
        assert_eq!(common_prefix(&[]), None);
    }

    #[test]
    fn season_directory_detection() {
        assert!(is_season_directory("Season 1"));
        assert!(is_season_directory("S01"));
        assert!(is_season_directory("s1"));
        assert!(is_season_directory("12"));
        assert!(!is_season_directory("Inception"));
        assert!(!is_season_directory(""));
    }

    #[test]
    fn season_episode_parsing() {
        assert_eq!(parse_season_episode("My.Show.S01E02.mkv"), Some((1, 2)));
        assert_eq!(parse_season_episode("my_show.s2e14.mkv"), Some((2, 14)));
        assert_eq!(parse_season_episode("Show 1x05 - Pilot.mkv"), Some((1, 5)));
        assert_eq!(parse_season_episode("Season 3 Episode 10.mkv"), Some((3, 10)));
        // Episode only -> season unknown (0).
        assert_eq!(parse_season_episode("My.Show.E07.mkv"), Some((0, 7)));
        assert_eq!(parse_season_episode("Episode 12"), Some((0, 12)));
        // No S/E -> None (and bare "102" is not misread as an episode).
        assert_eq!(parse_season_episode("Inception (2010) [1080p].mkv"), None);
        assert_eq!(parse_season_episode("The.Great.Movie.mkv"), None);
    }

    #[test]
    fn walks_tree_and_prefills_movies() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(p2(root, "movies/2020")).unwrap();
        fs::write(p2(root, "movies/Inception.mkv"), "x").unwrap();
        fs::write(p2(root, "movies/2020/Interstellar.mkv"), "x").unwrap();
        fs::write(p2(root, "movies/2020/Interstellar.srt"), "x").unwrap();
        fs::write(p2(root, "movies/readme.txt"), "x").unwrap();

        let entries = walk_media_files(root);
        let movies = movies_prefill(&entries, |_| None);

        assert_eq!(movies.len(), 2);
        let names: Vec<&str> = movies.iter().map(|m| m.search_prefill.as_str()).collect();
        assert!(names.contains(&"Inception"));
        assert!(names.contains(&"Interstellar"));
    }

    #[test]
    fn tv_show_groups_by_directory_and_prefills_from_name() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(p2(root, "ShowA/Season 1")).unwrap();
        fs::create_dir_all(p2(root, "ShowB")).unwrap();
        fs::write(p2(root, "ShowA/Season 1/1x01.mkv"), "x").unwrap();
        fs::write(p2(root, "ShowA/Season 1/1x02.mkv"), "x").unwrap();
        fs::write(p2(root, "ShowB/1x01.mkv"), "x").unwrap();

        let entries = walk_media_files(root);
        let shows = tv_shows_prefill(&entries, |_| None);

        assert_eq!(shows.len(), 2);
        let names: Vec<&str> = shows.iter().map(|s| s.search_prefill.as_str()).collect();
        // Both season-dir and plain-dir layouts resolve to the show name.
        assert!(names.contains(&"ShowA"));
        assert!(names.contains(&"ShowB"));
        // ShowA's two files were promoted from "Season 1" into one group.
        let show_a = shows.iter().find(|s| s.search_prefill == "ShowA").unwrap();
        assert_eq!(show_a.files.len(), 2);
    }

    #[test]
    fn tv_show_prefall_from_common_prefix() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        // Season dir with generic episode names -> directory is a season, so we
        // fall back to the common prefix of the file names.
        fs::create_dir_all(p2(root, "Media/Season 1")).unwrap();
        fs::write(p2(root, "Media/Season 1/My.Show.S01E01.mkv"), "x").unwrap();
        fs::write(p2(root, "Media/Season 1/My.Show.S01E02.mkv"), "x").unwrap();

        let entries = walk_media_files(root);
        let shows = tv_shows_prefill(&entries, |_| None);
        assert_eq!(shows.len(), 1);
        assert_eq!(shows[0].search_prefill, "My.Show.S01E0");
        assert_eq!(shows[0].prefill_source, PrefillSource::CommonPrefix);
    }

    fn p2(root: &std::path::Path, rel: &str) -> PathBuf {
        root.join(rel)
    }
}
