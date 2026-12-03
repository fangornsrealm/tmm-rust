//! Movie subtitle search and download task.
//!
//! The provider lookup + download is the scraper crate's job (it produces a
//! normalized `SubtitleHit`). This task owns the pure half shared with the
//! Java `MovieSubtitleSearchAndDownloadTask`: pick the best subtitle for a
//! movie from the candidates, preferring the requested language, then the
//! highest vote count, and finally the highest rating.

use std::path::PathBuf;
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
    /// Returns a `SubtitleResult` per movie; `success` is false when the
    /// movie had no candidates.
    pub fn best_per_movie(&self) -> Vec<SubtitleResult> {
        self.movies
            .iter()
            .enumerate()
            .map(|(i, movie)| {
                let cands = self.candidates.get(i).cloned().unwrap_or_default();
                match best_subtitle(&cands, &self.language) {
                    Some(c) => SubtitleResult {
                        movie_id: movie.id,
                        subtitle_path: movie.get_basename().unwrap_or_default().into(),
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
        let mut m = Movie::new();
        m.file_path = Some(std::path::PathBuf::from("/x/Inception.mkv"));
        let task = MovieSubtitleSearchAndDownloadTask::new(
            vec![m.clone(), Movie::new()],
            "en",
            vec![vec![c("en", 1, 5.0, false)], vec![]],
        );
        let res = task.best_per_movie();
        assert!(res[0].success);
        assert!(!res[1].success);
    }
}
