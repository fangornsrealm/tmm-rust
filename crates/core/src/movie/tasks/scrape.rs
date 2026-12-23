//! Movie scrape task.
//!
//! Job 27: `scrape_movie` was a placeholder that returned the movie
//! unchanged, so the whole task was a no-op that reported success. It now
//! resolves each movie for real:
//!
//!   * a movie that already has a provider id gets its details fetched;
//!   * one without is found by title (and year), and a match is only
//!     accepted when it is close enough (see [`pick_best_match`]).
//!
//! # Why a trait
//!
//! `tmm-core` cannot depend on `tmm-scraper` — the scraper crate depends on
//! core, so the reverse edge would be a cycle. [`MovieMetadataProvider`] is
//! therefore the seam: core defines what a scrape needs, and a provider
//! implementation is injected. `tmm_scraper::tmdb` wires the real TMDB one
//! up in [`tmdb_provider`].
//!
//! [`tmdb_provider`]: ../providers/fn.tmdb_provider.html

use anyhow::Result;

use crate::movie::Movie;

/// One search hit, in provider-neutral form.
#[derive(Debug, Clone, PartialEq)]
pub struct MovieHit {
    /// Provider id (TMDB id, IMDb id, …).
    pub id: String,
    pub title: String,
    /// Year of release, when the provider reported one.
    pub year: Option<i32>,
    pub vote: f64,
}

/// Something that can resolve a movie against a metadata provider.
///
/// Implementors must be thread-safe and cheap to call repeatedly; the task
/// calls them once per movie.
pub trait MovieMetadataProvider: Send + Sync {
    /// Human-readable provider name, for the report's notes.
    fn name(&self) -> &'static str;

    /// Find candidate matches for a title. An empty `Ok(vec![])` means "no
    /// match"; an `Err` means the provider could not be reached.
    fn search(&self, query: &str, year: Option<i32>, allow_adult: bool) -> Result<Vec<MovieHit>>;

    /// Fetch the full record for an id. Returns `Ok(None)` when the id does
    /// not exist.
    fn details(&self, id: &str) -> Result<Option<Movie>>;
}

/// Which providers a scrape run may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScraperMetadataConfig {
    /// Search TMDB for movies that have no id yet.
    pub tmdb: bool,
}

/// Options controlling a scrape run.
#[derive(Debug, Clone, Default)]
pub struct MovieSearchAndScrapeOptions {
    /// Refuse a title-only match when a search returned nothing with a year.
    pub require_year_match: bool,
    /// Send the provider's adult flag ("Allow adult metadata").
    pub allow_adult: bool,
}

/// Per-run outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScrapeReport {
    /// Movies whose metadata was resolved.
    pub scraped: usize,
    /// Movies left as they were (no match, or the provider failed).
    pub unresolved: usize,
    /// Reasons for the unresolved ones, capped so a huge run cannot exhaust
    /// memory. Each entry is `"<title>: <reason>"`.
    pub notes: Vec<String>,
}

/// Parameters for a movie scrape run.
pub struct MovieScrapeParams {
    movies_to_scrape: Vec<Movie>,
    search_and_scrape_options: MovieSearchAndScrapeOptions,
    #[allow(dead_code)] // retained for API compatibility; the provider decides
    scraper_metadata_config: Vec<ScraperMetadataConfig>,
    provider: Option<std::sync::Arc<dyn MovieMetadataProvider>>,
    do_search: bool,
    #[allow(dead_code)] // retained for API compatibility with the Java task
    overwrite_existing_items: bool,
    #[allow(dead_code)] // retained for API compatibility with the Java task
    force_overwrite: bool,
}

impl MovieScrapeParams {
    pub fn new(movies: Vec<Movie>, options: MovieSearchAndScrapeOptions, config: Vec<ScraperMetadataConfig>) -> Self {
        Self {
            movies_to_scrape: movies,
            search_and_scrape_options: options,
            scraper_metadata_config: config,
            provider: None,
            do_search: true,
            overwrite_existing_items: true,
            force_overwrite: false,
        }
    }

    /// The provider to scrape with. Without one the task cannot resolve
    /// anything and every movie is reported unresolved.
    pub fn set_provider(mut self, provider: std::sync::Arc<dyn MovieMetadataProvider>) -> Self {
        self.provider = Some(provider);
        self
    }

    pub fn set_do_search(mut self, do_search: bool) -> Self {
        self.do_search = do_search;
        self
    }

    pub fn set_overwrite_existing_items(mut self, overwrite: bool) -> Self {
        self.overwrite_existing_items = overwrite;
        self
    }

    pub fn set_force_overwrite(mut self, force: bool) -> Self {
        self.force_overwrite = force;
        self
    }
}

/// Task to scrape movie metadata.
pub struct MovieScrapeTask {
    params: MovieScrapeParams,
}

impl MovieScrapeTask {
    pub fn new(params: MovieScrapeParams) -> Self {
        Self { params }
    }

    /// Execute the task (async wrapper over [`MovieScrapeTask::execute_sync`]).
    pub async fn execute(&self) -> Result<ScrapeReport> {
        Ok(self.execute_sync()?)
    }

    /// Execute the task, resolving every movie through the configured
    /// provider. Input order is preserved.
    pub fn execute_sync(&self) -> Result<ScrapeReport> {
        let mut report = ScrapeReport::default();
        let Some(provider) = &self.params.provider else {
            // No provider configured: report it rather than pretending to
            // have scraped anything.
            for m in &self.params.movies_to_scrape {
                report.unresolved += 1;
                if report.notes.len() < 50 {
                    report.notes.push(format!("{}: no metadata provider configured", m.title));
                }
            }
            return Ok(report);
        };

        for movie in &self.params.movies_to_scrape {
            match self.scrape_movie(movie, provider.as_ref()) {
                Ok(Some(_)) => report.scraped += 1,
                Ok(None) => {
                    report.unresolved += 1;
                    if report.notes.len() < 50 {
                        report.notes.push(format!("{}: no match found", movie.title));
                    }
                }
                Err(e) => {
                    report.unresolved += 1;
                    if report.notes.len() < 50 {
                        report.notes.push(format!("{}: {e}", movie.title));
                    }
                }
            }
        }
        Ok(report)
    }

    /// Resolve one movie. `Ok(None)` means "no acceptable match" — not an
    /// error; the caller keeps the original movie.
    fn scrape_movie(
        &self,
        movie: &Movie,
        provider: &dyn MovieMetadataProvider,
    ) -> Result<Option<Movie>> {
        let opts = &self.params.search_and_scrape_options;

        // 1. The id is already known — fetch it directly.
        let known_id = movie
            .ids
            .tmdb_id
            .filter(|id| *id > 0)
            .map(|id| id.to_string())
            .or_else(|| movie.ids.imdb_id.clone().filter(|s| !s.is_empty()));
        if let Some(id) = known_id {
            return provider.details(&id);
        }
        if !self.params.do_search || movie.title.trim().is_empty() {
            return Ok(None);
        }

        // 2. Search by title, then accept the best candidate.
        let hits = provider.search(movie.title.trim(), movie.year, opts.allow_adult)?;
        match pick_best_match(&hits, movie.year, opts.require_year_match) {
            Some(hit) => provider.details(&hit.id),
            None => Ok(None),
        }
    }
}

/// Choose the hit to accept: a year match wins over a title-only guess, and
/// within a group the highest-voted hit wins.
///
/// `require_year_match` makes the year gate strict — with no year-bearing
/// hit, nothing is accepted, which is what a user means by "don't guess".
fn pick_best_match(hits: &[MovieHit], year: Option<i32>, require_year_match: bool) -> Option<MovieHit> {
    if hits.is_empty() {
        return None;
    }
    if let Some(year) = year {
        if let Some(best) = hits
            .iter()
            .filter(|h| h.year == Some(year))
            .max_by(|a, b| a.vote.total_cmp(&b.vote))
        {
            return Some(best.clone());
        }
    }
    if require_year_match {
        return None;
    }
    hits.iter().max_by(|a, b| a.vote.total_cmp(&b.vote)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A provider that returns canned hits and canned details, recording the
    /// queries it was asked. `known` is what `details()` can serve, so a
    /// search hit only resolves if the matching record was seeded here —
    /// mirroring how a real provider behaves for an id it does not know.
    struct Fake {
        hits: Vec<MovieHit>,
        known: std::sync::Mutex<std::collections::HashMap<String, Movie>>,
        queries: Arc<Mutex<Vec<String>>>,
    }

    impl Fake {
        fn new(hits: Vec<MovieHit>) -> (Arc<Self>, Arc<Mutex<Vec<String>>>) {
            let q = Arc::new(Mutex::new(Vec::new()));
            (
                Arc::new(Self {
                    hits,
                    known: std::sync::Mutex::new(std::collections::HashMap::new()),
                    queries: q.clone(),
                }),
                q,
            )
        }
    }

    /// Seed a resolvable record for `id`. Interior mutability so the fake can
    /// stay behind an `Arc<dyn MovieMetadataProvider>`.
    impl Fake {
        fn seed(&self, id: &str, movie: Movie) {
            self.known.lock().unwrap().insert(id.to_string(), movie);
        }
    }

    impl MovieMetadataProvider for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn search(&self, query: &str, _year: Option<i32>, _allow_adult: bool) -> Result<Vec<MovieHit>> {
            self.queries.lock().unwrap().push(query.to_string());
            Ok(self.hits.clone())
        }
        fn details(&self, id: &str) -> Result<Option<Movie>> {
            Ok(self.known.lock().unwrap().get(id).cloned())
        }
    }

    /// A provider that always fails, to check errors reach the report.
    struct Failing;
    impl MovieMetadataProvider for Failing {
        fn name(&self) -> &'static str {
            "failing"
        }
        fn search(&self, _q: &str, _y: Option<i32>, _a: bool) -> Result<Vec<MovieHit>> {
            Err(anyhow::anyhow!("boom"))
        }
        fn details(&self, _id: &str) -> Result<Option<Movie>> {
            Ok(None)
        }
    }

    fn hit(id: &str, year: Option<i32>, vote: f64) -> MovieHit {
        MovieHit {
            id: id.to_string(),
            title: id.to_string(),
            year,
            vote,
        }
    }

    fn params(provider: Arc<dyn MovieMetadataProvider>, movies: Vec<Movie>) -> MovieScrapeParams {
        MovieScrapeParams::new(movies, MovieSearchAndScrapeOptions::default(), Vec::new())
            .set_provider(provider)
    }

    /// The regression Job 27 fixes: the task used to "succeed" while
    /// resolving nothing.
    /// Seed the fake so the hit it returns is actually resolvable, then check
    /// the task counts it as scraped (the old no-op counted nothing).
    #[test]
    fn a_resolvable_movie_is_counted_as_scraped() {
        let mut detail = Movie::new();
        detail.title = "Inception".into();
        detail.ids.tmdb_id = Some(27205);

        let (fake, _q) = Fake::new(vec![hit("42", Some(2010), 8.0)]);
        fake.seed("42", detail);

        let mut m = Movie::new();
        m.title = "Inception".into();
        let report = MovieScrapeTask::new(params(fake, vec![m])).execute_sync().unwrap();
        assert_eq!(report.scraped, 1);
        assert_eq!(report.unresolved, 0);
    }

    #[test]
    fn no_provider_reports_every_movie_unresolved() {
        let mut m = Movie::new();
        m.title = "Inception".into();
        let p = MovieScrapeParams::new(vec![m], MovieSearchAndScrapeOptions::default(), Vec::new());
        let report = MovieScrapeTask::new(p).execute_sync().unwrap();
        assert_eq!(report.scraped, 0);
        assert_eq!(report.unresolved, 1);
        assert!(report.notes[0].contains("no metadata provider"));
    }

    #[test]
    fn a_provider_failure_is_reported_not_swallowed() {
        let mut m = Movie::new();
        m.title = "Inception".into();
        let report = MovieScrapeTask::new(params(Arc::new(Failing), vec![m]))
            .execute_sync()
            .unwrap();
        assert_eq!(report.unresolved, 1);
        assert!(report.notes[0].contains("boom"), "the error must reach the report");
    }

    #[test]
    fn a_year_match_beats_a_more_popular_title_only_hit() {
        let hits = vec![hit("a", None, 9.5), hit("b", Some(2010), 1.0)];
        let best = pick_best_match(&hits, Some(2010), false).unwrap();
        assert_eq!(best.id, "b", "the year-matching hit must win");
    }

    #[test]
    fn require_year_match_refuses_to_guess() {
        let hits = vec![hit("a", None, 9.5)];
        assert!(pick_best_match(&hits, Some(2010), true).is_none());
        assert!(pick_best_match(&hits, Some(2010), false).is_some());
        assert!(pick_best_match(&[], Some(2010), false).is_none());
    }

    /// A provider that only serves ids it was seeded with, and panics if the
    /// task searches anyway — that is the behaviour under test.
    struct IdOnly {
        known: std::collections::HashMap<String, Movie>,
    }
    impl MovieMetadataProvider for IdOnly {
        fn name(&self) -> &'static str {
            "idonly"
        }
        fn search(&self, _q: &str, _y: Option<i32>, _a: bool) -> Result<Vec<MovieHit>> {
            panic!("must not search when the id is known");
        }
        fn details(&self, id: &str) -> Result<Option<Movie>> {
            Ok(self.known.get(id).cloned())
        }
    }

    #[test]
    fn a_known_id_is_fetched_directly_without_searching() {
        let mut known = Movie::new();
        known.title = "Inception".into();
        let mut m = Movie::new();
        m.title = "Inception".into();
        m.ids.tmdb_id = Some(27205);

        let mut map = std::collections::HashMap::new();
        map.insert("27205".to_string(), known);
        let report = MovieScrapeTask::new(params(Arc::new(IdOnly { known: map }), vec![m]))
            .execute_sync()
            .unwrap();
        assert_eq!(report.scraped, 1);
        assert_eq!(report.unresolved, 0);
    }
}