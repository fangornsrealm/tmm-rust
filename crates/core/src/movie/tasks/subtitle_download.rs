//! Movie subtitle search and download task.
//!
//! The provider lookup + download is the scraper crate's job (it produces a
//! normalized `SubtitleHit`). This task owns the pure half shared with the
//! Java `MovieSubtitleSearchAndDownloadTask`: pick the best subtitle for a
//! movie from the candidates, preferring the requested language, then the
//! highest vote count, and finally the highest rating.
//!
//! The Java task also *downloads* the chosen subtitle file into the movie's
//! folder (unzipping `.zip` packages, gunzipping `.gz`, renaming to
//! `<basename>[.<lang>].srt`). `download_best` below mirrors that: it picks
//! the best candidate per movie, fetches it, extracts any archive and writes
//! it next to the video file.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::movie::Movie;

/// A subtitle candidate (mirrors the scraper's normalized `SubtitleHit`).
#[derive(Debug, Clone)]
pub struct SubtitleCandidate {
    pub id: String,
    pub title: String,
    /// ISO 639-1 language code (e.g. "en"), empty if unknown.
    pub language: String,
    pub rating: f32,
    pub votes: u32,
    /// Hearing-impaired / AI-translated / machine-translated flags.
    pub hearing_impaired: bool,
    pub ai_translated: bool,
    pub machine_translated: bool,
    pub url: String,
}

/// Result of subtitle search/download operation.
#[derive(Debug, Clone)]
pub struct SubtitleResult {
    pub movie_id: Uuid,
    /// Path of the downloaded subtitle file (empty when `success` is false).
    pub subtitle_path: PathBuf,
    pub language: String,
    pub success: bool,
}

/// Task to search and download subtitles for movies.
pub struct MovieSubtitleSearchAndDownloadTask {
    movies: Vec<Movie>,
    language: String,
    /// Per-movie candidate subtitles (same order as `movies`).
    candidates: Vec<Vec<SubtitleCandidate>>,
}

impl MovieSubtitleSearchAndDownloadTask {
    pub fn new(movies: Vec<Movie>, language: &str, candidates: Vec<Vec<SubtitleCandidate>>) -> Self {
        Self { movies, language: language.to_string(), candidates }
    }

    /// Choose the best candidate for each movie (no download performed).
    /// `SubtitleResult.subtitle_path` is the path the file *would* get on
    /// disk (`<basename>.<lang>.srt` next to the video); `success` is false
    /// when the movie had no candidates.
    pub fn best_per_movie(&self) -> Vec<SubtitleResult> {
        self.movies
            .iter()
            .enumerate()
            .map(|(i, movie)| {
                let cands = self.candidates.get(i).cloned().unwrap_or_default();
                match best_subtitle(&cands, &self.language) {
                    Some(c) => SubtitleResult {
                        movie_id: movie.id,
                        subtitle_path: target_subtitle_path(movie, &c),
                        language: c.language.clone(),
                        success: true,
                    },
                    None => SubtitleResult {
                        movie_id: movie.id,
                        subtitle_path: PathBuf::new(),
                        language: self.language.clone(),
                        success: false,
                    },
                }
            })
            .collect()
    }

    /// Search-and-download half of the Java task: for every movie, fetch the
    /// best candidate (see `best_subtitle`), extract archives and write the
    /// subtitle next to the video file. Best-effort per movie: failures are
    /// reported as `success: false`, they never abort the whole batch.
    pub fn download_best(self) -> Vec<SubtitleResult> {
        self.movies
            .iter()
            .enumerate()
            .map(|(i, movie)| {
                let cands = self.candidates.get(i).cloned().unwrap_or_default();
                let c = match best_subtitle(&cands, &self.language) {
                    Some(c) => c,
                    None => {
                        return SubtitleResult {
                            movie_id: movie.id,
                            subtitle_path: PathBuf::new(),
                            language: self.language.clone(),
                            success: false,
                        }
                    }
                };
                match download_subtitle(movie, &c) {
                    Ok(path) => SubtitleResult {
                        movie_id: movie.id,
                        subtitle_path: path,
                        language: c.language.clone(),
                        success: true,
                    },
                    Err(_) => SubtitleResult {
                        movie_id: movie.id,
                        subtitle_path: PathBuf::new(),
                        language: c.language.clone(),
                        success: false,
                    },
                }
            })
            .collect()
    }
}

/// The best subtitle for the requested `language`: prefer an exact language
/// match, then the most votes, then the highest rating, then skip
/// AI/machine-translated when a non-auto one is available.
pub fn best_subtitle(candidates: &[SubtitleCandidate], language: &str) -> Option<SubtitleCandidate> {
    let lang = language.trim().to_ascii_lowercase();
    let want_auto_free = |c: &SubtitleCandidate| -> bool { !c.ai_translated && !c.machine_translated };

    let rank = |c: &SubtitleCandidate| -> (u32, u32, u32, f32) {
        let lang_match = (c.language.to_ascii_lowercase() == lang) as u32;
        let auto_free = want_auto_free(c) as u32;
        (lang_match, auto_free, c.votes, c.rating)
    };
    // `max_by` keeps the *last* maximal element; fold so the first wins ties.
    candidates
        .iter()
        .enumerate()
        .fold(None::<usize>, |best, (i, c)| match best {
            None => Some(i),
            Some(bi) if rank(c) > rank(&candidates[bi]) => Some(i),
            best => best,
        })
        .map(|i| candidates[i].clone())
}

/// Path a downloaded subtitle for `movie` gets on disk:
/// `<folder>/<basename>[.<lang>].srt` (Java `MovieRenameUtils`-style naming).
pub fn target_subtitle_path(movie: &Movie, candidate: &SubtitleCandidate) -> PathBuf {
    let base = movie.get_basename().unwrap_or_else(|| "movie".to_string());
    let lang = candidate.language.trim();
    let name = if lang.is_empty() {
        format!("{base}.srt")
    } else {
        format!("{base}.{lang}.srt")
    };
    movie
        .get_folder()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(name)
}

/// Download a single subtitle: fetch `candidate.url`, decompress if it is a
/// `.zip`/`.gz` package and write it to `target_subtitle_path`.
///
/// Returns the path written, or an error string. Movies without a file path
/// or without a download URL are errors.
pub fn download_subtitle(movie: &Movie, candidate: &SubtitleCandidate) -> Result<PathBuf, String> {
    let target = target_subtitle_path(movie, candidate);
    if movie.file_path.is_none() {
        return Err("movie has no file path — cannot place the subtitle".into());
    }
    if candidate.url.trim().is_empty() {
        return Err(format!("subtitle '{}' has no download URL", candidate.id));
    }
    let bytes = fetch_bytes(&candidate.url)?;
    let extracted = decompress_subtitle(&target, &bytes)?;
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut f = fs::File::create(&target)
        .map_err(|e| format!("create {}: {e}", target.display()))?;
    f.write_all(&extracted)
        .map_err(|e| format!("write {}: {e}", target.display()))?;
    Ok(target)
}

/// Blocking GET of `url` with a browser-ish User-Agent (some providers reject
/// the default reqwest UA).
pub fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("tinyMediaManager-Rust (subtitle download)")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("GET {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GET {url}: HTTP {}", resp.status()));
    }
    resp.bytes()
        .map(|b| b.to_vec())
        .map_err(|e| format!("read {url}: {e}"))
}

/// Decompress downloaded subtitle bytes based on the target file extension:
/// `.zip` → concatenated contents of its text entries (zip-slip safe: only
/// regular files, no path components), `.gz` → gunzip, anything else → as-is.
///
/// Exported for unit tests.
pub fn decompress_subtitle(target: &Path, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let ext = target
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "zip" => unzip_first_text(bytes),
        "gz" => gunzip_bytes(bytes).map_err(|e| format!("gunzip: {e}")),
        _ => Ok(bytes.to_vec()),
    }
}

/// Concatenate all *regular file* entries of a zip archive. Directory entries
/// and anything with a path separator are skipped, so a malicious archive
/// cannot write outside the movie folder (zip-slip).
fn unzip_first_text(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("open zip: {e}"))?;
    let mut out = Vec::new();
    for i in 0..reader.len() {
        let mut entry = reader.by_index(i).map_err(|e| format!("zip entry {i}: {e}"))?;
        if !entry.is_file() {
            continue;
        }
        let name = entry.name().to_string();
        // Skip path components entirely — extract file contents only.
        if name.contains('/') || name.contains('\\') || name.contains("..") {
            continue;
        }
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("read zip entry {name}: {e}"))?;
        if !buf.is_empty() {
            if !out.is_empty() {
                out.push(b'\n');
            }
            out.extend_from_slice(&buf);
        }
    }
    if out.is_empty() {
        return Err("zip archive contains no regular file entries".into());
    }
    Ok(out)
}

/// Gunzip a single gzip stream.
fn gunzip_bytes(bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    let mut decoder =
        flate2::read::GzDecoder::new(Cursor::new(bytes));
    let mut out = Vec::new();
    decoder.read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(lang: &str, votes: u32, rating: f32, auto: bool) -> SubtitleCandidate {
        SubtitleCandidate {
            id: format!("{lang}-{votes}"),
            title: String::new(),
            language: lang.to_string(),
            rating,
            votes,
            hearing_impaired: false,
            ai_translated: auto,
            machine_translated: auto,
            url: String::new(),
        }
    }

    fn movie_at(path: &str) -> Movie {
        let mut m = Movie::new();
        m.file_path = Some(PathBuf::from(path));
        m
    }

    #[test]
    fn prefers_requested_language() {
        let cands = vec![c("de", 500, 9.0, false), c("en", 10, 5.0, false)];
        let best = best_subtitle(&cands, "en").unwrap();
        assert_eq!(best.language, "en");
    }

    #[test]
    fn within_language_prefers_most_votes() {
        let cands = vec![c("en", 10, 9.0, false), c("en", 500, 5.0, false)];
        let best = best_subtitle(&cands, "en").unwrap();
        assert_eq!(best.votes, 500);
    }

    #[test]
    fn skips_auto_when_a_real_one_exists() {
        let cands = vec![c("en", 100, 9.0, true), c("en", 20, 4.0, false)];
        let best = best_subtitle(&cands, "en").unwrap();
        assert!(!best.ai_translated);
        assert_eq!(best.votes, 20);
    }

    #[test]
    fn empty_returns_none() {
        assert!(best_subtitle(&[], "en").is_none());
    }

    #[test]
    fn best_per_movie_reports_success_and_failure() {
        let task = MovieSubtitleSearchAndDownloadTask::new(
            vec![movie_at("/x/Inception.mkv"), Movie::new()],
            "en",
            vec![vec![c("en", 1, 5.0, false)], vec![]],
        );
        let res = task.best_per_movie();
        assert!(res[0].success);
        assert!(!res[1].success);
    }

    #[test]
    fn target_path_uses_folder_and_language() {
        let m = movie_at("/films/Inception.2010.mkv");
        let mut cand = c("de", 1, 0.0, false);
        cand.language = "de".into();
        assert_eq!(
            target_subtitle_path(&m, &cand),
            PathBuf::from("/films/Inception.2010.de.srt")
        );
        cand.language = String::new();
        assert_eq!(
            target_subtitle_path(&m, &cand),
            PathBuf::from("/films/Inception.2010.srt")
        );
    }

    #[test]
    fn decompress_passthrough_for_plain_files() {
        let out = decompress_subtitle(Path::new("/x/a.srt"), b"hello").unwrap();
        assert_eq!(out, b"hello");
    }

    #[test]
    fn decompress_gunzes_gz() {
        use flate2::write::GzEncoder;
        let mut enc = GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"subtitle text").unwrap();
        let gz = enc.finish().unwrap();
        let out = decompress_subtitle(Path::new("/x/a.gz"), &gz).unwrap();
        assert_eq!(out, b"subtitle text");
    }

    #[test]
    fn decompress_extracts_zip_entries_and_skips_paths() {
        // Build a small zip in memory: one plain file + one path-traversal entry.
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts: zip::write::FileOptions = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("Inception.srt", opts).unwrap();
        zip.write_all(b"line one").unwrap();
        zip.start_file("../../evil.srt", opts).unwrap();
        zip.write_all(b"evil").unwrap();
        let bytes = zip.finish().unwrap().into_inner();

        let out = decompress_subtitle(Path::new("/x/a.zip"), &bytes).unwrap();
        assert_eq!(out, b"line one"); // traversal entry skipped
    }
}