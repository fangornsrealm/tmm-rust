//! Movie trailer download task.
//!
//! The network half (HDTrailers.net / YouTube lookup) lives in the scraper
//! crate. This task owns the pure part shared with the Java
//! `MovieTrailerDownloadTask`: pick the *best* trailer of a set, and dedupe
//! trailers into the movie by URL so re-scrapes don't stack duplicates.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::movie::{Movie, Trailer};

/// A candidate trailer (mirrors the scraper's `HdTrailersTrailer` shape).
#[derive(Debug, Clone)]
pub struct TrailerCandidate {
    pub url: String,
    pub name: Option<String>,
    pub quality: Option<String>,
    pub provider: Option<String>,
}

/// Task to choose and register the best trailer(s) for a movie.
pub struct MovieTrailerDownloadTask {
    movie: Movie,
    /// Candidate trailers resolved by the scraper for this movie.
    candidates: Vec<TrailerCandidate>,
}

impl MovieTrailerDownloadTask {
    pub fn new(movie: Movie, candidates: Vec<TrailerCandidate>) -> Self {
        Self { movie, candidates }
    }

    /// Choose the best trailer and merge it (plus any other candidates) into
    /// the movie's trailer list without duplicating by URL.
    pub async fn execute(&self) -> Vec<Trailer> {
        let mut movie = self.movie.clone();
        merge_trailers(&mut movie, &self.candidates);
        movie.trailers
    }
}

/// The single best trailer: highest quality label, then most provider
/// detail, then first-seen. Returns `None` when there are no candidates.
fn quality_rank(q: &str) -> u32 {
    match q.trim().to_ascii_lowercase().as_str() {
        "4k" | "2160p" => 4,
        "1080p" | "1080" => 3,
        "720p" | "720" => 2,
        "480p" | "480" => 1,
        _ => 0,
    }
}

pub fn pick_best(candidates: &[TrailerCandidate]) -> Option<TrailerCandidate> {
    fn rank(c: &TrailerCandidate) -> u32 {
        let q = c.quality.as_deref().map(quality_rank).unwrap_or(0);
        let has_name = c
            .name
            .as_deref()
            .map(|n| if n.is_empty() { 0 } else { 1 })
            .unwrap_or(0);
        q * 2 + has_name
    }
    candidates.iter().enumerate().fold(None::<usize>, |best, (i, c)| match best {
        None => Some(i),
        Some(bi) if rank(c) > rank(&candidates[bi]) => Some(i),
        best => best,
    }).map(|i| candidates[i].clone())
}

/// Download a trailer file next to the movie, mirroring Java's
/// `MovieTrailerDownloadTask`: YouTube URLs are converted with `yt-dlp`
/// (when installed), direct video URLs are fetched over HTTP.
///
/// Returns the path written, or an error string describing why nothing was
/// downloaded. Never panics; callers report the string.
pub fn download_trailer_file(movie: &Movie, url: &str) -> Result<PathBuf, String> {
    let folder = movie
        .get_folder()
        .ok_or_else(|| "movie has no file path — cannot place the trailer".to_string())?;
    let base = movie.get_basename().unwrap_or_else(|| "movie".to_string());
    let url = url.trim();
    if url.is_empty() {
        return Err("trailer URL is empty".into());
    }
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("create {}: {e}", folder.display()))?;

    if is_youtube_url(url) {
        // Java shells out to the same external tool for YouTube trailers.
        let out = format!("{}/{base}.trailer.%(ext)s", folder.display());
        let status = Command::new("yt-dlp")
            .args(["-f", "best[height<=1080]/best", "-o", &out, url])
            .status()
            .map_err(|e| {
                format!("yt-dlp not available (needed for YouTube trailers): {e}")
            })?;
        if !status.success() {
            return Err(format!("yt-dlp failed for {url}"));
        }
        // yt-dlp appends the extension; prefer .mp4 then .mkv then .webm.
        for ext in ["mp4", "mkv", "webm"] {
            let p = PathBuf::from(format!("{}/{base}.trailer.{ext}", folder.display()));
            if p.exists() {
                return Ok(p);
            }
        }
        return Err(format!("yt-dlp finished but produced no trailer file in {}", folder.display()));
    }

    // Direct video URL: blocking HTTP fetch.
    let client = reqwest::blocking::Client::builder()
        .user_agent("tinyMediaManager-Rust (trailer download)")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("GET {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GET {url}: HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| format!("read {url}: {e}"))?;
    let ext = Path::new(url)
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .filter(|e| !e.is_empty() && e.len() <= 5)
        .unwrap_or_else(|| "mp4".to_string());
    let target = PathBuf::from(format!("{}/{base}.trailer.{ext}", folder.display()));
    std::fs::write(&target, &bytes)
        .map_err(|e| format!("write {}: {e}", target.display()))?;
    Ok(target)
}

/// True for YouTube watch/short/youtu.be URLs (Java `Utils.YOUTUBE_PATTERN`).
pub fn is_youtube_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    (u.starts_with("http://") || u.starts_with("https://"))
        && (u.contains("youtube.com/") || u.contains("youtube-nocookie.com/") || u.contains("youtu.be/"))
}

/// Merge `candidates` into `movie.trailers`, dropping any whose URL is
/// already present.
pub fn merge_trailers(movie: &mut Movie, candidates: &[TrailerCandidate]) {
    for c in candidates {
        if c.url.is_empty() {
            continue;
        }
        if movie.trailers.iter().any(|t| t.url == c.url) {
            continue;
        }
        movie.trailers.push(Trailer {
            url: c.url.clone(),
            quality: c.quality.clone(),
            name: c.name.clone(),
            provider: c.provider.clone(),
            in_nfo: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(url: &str, quality: &str, name: &str) -> TrailerCandidate {
        TrailerCandidate {
            url: url.to_string(),
            quality: Some(quality.to_string()),
            name: Some(name.to_string()),
            provider: Some("hdtrailers".to_string()),
        }
    }

    #[test]
    fn detects_youtube_urls() {
        assert!(is_youtube_url("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube_url("https://youtu.be/abc"));
        assert!(!is_youtube_url("https://example.com/trailer.mp4"));
        assert!(!is_youtube_url("magnet:?xt=urn:abc"));
    }

    #[test]
    fn download_trailer_file_requires_a_folder() {
        let m = Movie::new();
        assert!(download_trailer_file(&m, "https://x/a.mp4").is_err());
    }

    #[test]
    fn download_trailer_file_rejects_empty_url() {
        let mut m = Movie::new();
        m.file_path = Some(std::path::PathBuf::from("/x/movie.mkv"));
        assert!(download_trailer_file(&m, "  ").is_err());
    }

    #[test]
    fn picks_highest_quality_trailer() {
        let cands = vec![
            c("http://x/480", "480p", "a"),
            c("http://x/1080", "1080p", "b"),
            c("http://x/720", "720p", "c"),
        ];
        let best = pick_best(&cands).unwrap();
        assert_eq!(best.url, "http://x/1080");
    }

    #[test]
    fn picks_first_when_qualities_equal() {
        let cands = vec![c("http://x/1", "720p", "a"), c("http://x/2", "720p", "b")];
        let best = pick_best(&cands).unwrap();
        assert_eq!(best.url, "http://x/1");
    }

    #[test]
    fn no_candidates_returns_none() {
        assert!(pick_best(&[]).is_none());
    }

    #[test]
    fn merge_dedupes_by_url() {
        let mut movie = Movie::new();
        movie.trailers.push(Trailer { url: "http://x/1".into(), ..Default::default() });
        merge_trailers(&mut movie, &[c("http://x/1", "720p", "dup"), c("http://x/2", "1080p", "new")]);
        // x/1 already present -> the duplicate candidate is skipped, x/2 added.
        assert_eq!(movie.trailers.len(), 2);
        assert_eq!(movie.trailers.iter().filter(|t| t.url == "http://x/1").count(), 1);
        assert!(movie.trailers.iter().any(|t| t.url == "http://x/2"));
    }
}
