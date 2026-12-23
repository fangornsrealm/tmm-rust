//! TMDB scraper - search and movie details via the TMDB REST API v3.
//!
//! Mirrors the `TmdbMovieMetadataProvider` flow of tinyMediaManager:
//! search by title/year, then fetch details with credits, videos, and images
//! appended, mapping the result onto a `tmm_core::movie::Movie`.
//!
//! Parsing is split out into pure functions over JSON strings so it can be
//! unit-tested without network access.

use chrono::Datelike;
use tmm_core::movie::{Movie, Person, Rating, Trailer};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum TmdbError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("no TMDB match found for '{0}'")]
    NotFound(String),

    #[error("TMDB error: {0}")]
    Api(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type TmdbResult<T> = std::result::Result<T, TmdbError>;

mod entities;
pub use entities::*;

/// Poster size used when building image URLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosterSize {
    W185,
    W342,
    W500,
    W780,
    Original,
}

impl PosterSize {
    fn path_segment(self) -> &'static str {
        match self {
            PosterSize::W185 => "w185",
            PosterSize::W342 => "w342",
            PosterSize::W500 => "w500",
            PosterSize::W780 => "w780",
            PosterSize::Original => "original",
        }
    }
}

/// TMDB Scraper
pub struct TmdbScraper {
    api_key: String,
    base_url: String,
    image_base_url: String,
}

/// Built-in TMDB API key, used when the user has not configured one.
///
/// The original tinyMediaManager works the same way: `TmdbMetadataProvider`
/// falls back to the provider's built-in key when no user key is set
/// (`StringUtils.isNotBlank(userApiKey) ? userApiKey : getApiKey()`), so the
/// TMDB scraper is usable out of the box.
pub const DEFAULT_API_KEY: &str = "f090bb54758cabf231fb605d3e3e0468";

impl TmdbScraper {
    /// Create a new TmdbScraper with the live TMDB endpoints.
    ///
    /// The key is normalised (a pasted full example URL is reduced to its
    /// `api_key` parameter) and, if no usable key remains, the built-in
    /// [`DEFAULT_API_KEY`] is used — like the original tinyMediaManager.
    pub fn new(api_key: String) -> Self {
        let api_key = crate::shared::sanitize_api_key(&api_key);
        let api_key = if api_key.is_empty() { DEFAULT_API_KEY.to_string() } else { api_key };
        Self {
            api_key,
            base_url: "https://api.themoviedb.org/3".to_string(),
            image_base_url: "https://image.tmdb.org/t/p".to_string(),
        }
    }

    /// Create a scraper against custom endpoints (testing).
    pub fn with_endpoints(api_key: String, base_url: String, image_base_url: String) -> Self {
        Self { api_key, base_url, image_base_url }
    }

    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// Search movies by title (and optional year).
    pub fn search_movies(&self, query: &str, year: Option<i32>) -> TmdbResult<Vec<TmdbMovieSearchResult>> {
        self.search_movies_with_adult(query, year, false)
    }

    /// Like [`Self::search_movies`] but lets the caller decide whether adult
    /// titles are included in the TMDB `/search/movie` results (the
    /// "Allow adult metadata (TMDB)" option).
    pub fn search_movies_with_adult(
        &self,
        query: &str,
        year: Option<i32>,
        include_adult: bool,
    ) -> TmdbResult<Vec<TmdbMovieSearchResult>> {
        self.search_movies_with_adult_language(query, year, include_adult, None)
    }

    /// Like [`Self::search_movies_with_adult`] with an explicit TMDB
    /// `language` filter (e.g. `"en"`, `"de"`), as chosen in the Search
    /// & Identify dialog.
    pub fn search_movies_with_adult_language(
        &self,
        query: &str,
        year: Option<i32>,
        include_adult: bool,
        language: Option<&str>,
    ) -> TmdbResult<Vec<TmdbMovieSearchResult>> {
        let mut url = format!(
            "{}/search/movie?api_key={}&include_adult={include_adult}&query={}",
            self.base_url,
            self.api_key,
            urlencoding::encode(query)
        );
        if let Some(y) = year {
            url.push_str(&format!("&year={y}"));
        }
        if let Some(l) = language.map(str::trim).filter(|l| !l.is_empty()) {
            url.push_str(&format!("&language={}", urlencoding::encode(l)));
        }
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        check_tmdb_success(&json)?;
        parse_search(&json)
    }

    /// Fetch full movie details (credits, videos, images).
    pub fn get_movie_details(&self, tmdb_id: i64) -> TmdbResult<TmdbMovieDetails> {
        let url = format!(
            "{}/movie/{tmdb_id}?api_key={}&append_to_response=credits,videos,images",
            self.base_url, self.api_key
        );
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        check_tmdb_success(&json)?;
        parse_details(&json)
    }

    /// Fetch a TMDB collection (movie set) by id: name, overview, release
    /// date and poster/backdrop paths. Mirrors the original's
    /// `CollectionsService.summary` (`/collection/{collection_id}`).
    pub fn get_collection(&self, collection_id: i64, language: Option<&str>) -> TmdbResult<TmdbCollection> {
        let mut url = format!("{}/collection/{collection_id}?api_key={}", self.base_url, self.api_key);
        if let Some(l) = language.map(str::trim).filter(|l| !l.is_empty()) {
            url.push_str(&format!("&language={}", urlencoding::encode(l)));
        }
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        check_tmdb_success(&json)?;
        parse_collection(&json)
    }

    /// Build a full poster image URL.
    pub fn poster_url(&self, file_path: &str, size: PosterSize) -> Option<String> {
        let path = file_path.trim_start_matches('/');
        if path.is_empty() {
            return None;
        }
        Some(format!("{}/{}/{}", self.image_base_url, size.path_segment(), path))
    }

    /// Scrape a movie: search by its title/year, take the best match, fetch
    /// details, and apply them.
    pub fn scrape_movie(&self, movie: &Movie) -> TmdbResult<Movie> {
        let year = movie.year;
        let results = self.search_movies(&movie.title, year)?;
        let best = results
            .iter()
            .min_by_key(|r| {
                let title_matches = r.title.eq_ignore_ascii_case(&movie.title);
                let year_matches = year.is_some_and(|y| r.year() == Some(y));
                (!title_matches, !year_matches, -(r.vote_count as i64))
            })
            .ok_or_else(|| TmdbError::NotFound(movie.title.clone()))?;

        let details = self.get_movie_details(best.tmdb_id)?;
        Ok(apply_details_to_movie(details, movie))
    }

    // ------------------------------------------------------------ TV shows

    /// Search TV shows by name (and optional year).
    pub fn search_shows(&self, query: &str, year: Option<i32>) -> TmdbResult<Vec<TmdbShowSearchResult>> {
        self.search_shows_with_adult(query, year, false)
    }

    /// Like [`Self::search_shows`] with an explicit `include_adult` flag.
    pub fn search_shows_with_adult(
        &self,
        query: &str,
        year: Option<i32>,
        include_adult: bool,
    ) -> TmdbResult<Vec<TmdbShowSearchResult>> {
        self.search_shows_with_adult_language(query, year, include_adult, None)
    }

    /// Like [`Self::search_shows_with_adult`] with an explicit TMDB `language`
    /// filter (e.g. `"en"`, `"de"`), as chosen in the Search & Identify dialog.
    pub fn search_shows_with_adult_language(
        &self,
        query: &str,
        year: Option<i32>,
        include_adult: bool,
        language: Option<&str>,
    ) -> TmdbResult<Vec<TmdbShowSearchResult>> {
        let mut url = format!(
            "{}/search/tv?api_key={}&include_adult={include_adult}&query={}",
            self.base_url,
            self.api_key,
            urlencoding::encode(query)
        );
        if let Some(y) = year {
            url.push_str(&format!("&first_air_date_year={y}"));
        }
        if let Some(l) = language.map(str::trim).filter(|l| !l.is_empty()) {
            url.push_str(&format!("&language={}", urlencoding::encode(l)));
        }
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        parse_show_search(&json)
    }

    /// Fetch full TV-show details (external_ids, credits, videos, images).
    pub fn get_show_details(&self, tmdb_id: i64) -> TmdbResult<TmdbShowDetails> {
        let url = format!(
            "{}/tv/{tmdb_id}?api_key={}&append_to_response=external_ids,credits,videos,images",
            self.base_url, self.api_key
        );
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        parse_show_details(&json)
    }

    /// Fetch one season with its episodes.
    pub fn get_show_season(&self, tmdb_id: i64, season_number: u32) -> TmdbResult<TmdbSeason> {
        let url = format!(
            "{}/tv/{tmdb_id}/season/{season_number}?api_key={}",
            self.base_url, self.api_key
        );
        let json = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .text()
            .map_err(TmdbError::Http)?;
        parse_show_season(&json)
    }

    /// Scrape a TV show: search by title/year, fetch details and every season,
    /// and apply them (keeping local data such as file paths).
    pub fn scrape_show(&self, show: &tmm_core::tvshow::TvShow) -> TmdbResult<tmm_core::tvshow::TvShow> {
        let year = show
            .year
            .or_else(|| show.release_date.map(|d| d.year() as i32));
        let results = self.search_shows(&show.title, year)?;
        let best = results
            .iter()
            .min_by_key(|r| {
                let title_matches = r.title.eq_ignore_ascii_case(&show.title);
                let year_matches = year.is_some_and(|y| r.year() == Some(y));
                (!title_matches, !year_matches, -(r.vote_count as i64))
            })
            .ok_or_else(|| TmdbError::NotFound(show.title.clone()))?;

        let details = self.get_show_details(best.tmdb_id)?;
        let season_count = details.season_count;
        let mut s = apply_details_to_show(details, show);

        // Fetch seasons/episodes (skip season 0 = specials unless it is the
        // only season, like tinyMediaManager's default behaviour).
        let count = (s.seasons.len() as u32).max(season_count).max(1);
        for n in 1..=count {
            if s.seasons.iter().any(|se| se.season_number == n) {
                continue;
            }
            if let Ok(season) = self.get_show_season(best.tmdb_id, n) {
                if season.episodes.is_empty() {
                    continue;
                }
                let mut ep_count = 0u32;
                for e in &season.episodes {
                    let ep = tmm_core::tvshow::Episode {
                        episode_number: e.episode_number,
                        season_number: n,
                        title: e.title.clone(),
                        plot: if e.overview.is_empty() { None } else { Some(e.overview.clone()) },
                        release_date: parse_iso_date(&e.air_date),
                        ..Default::default()
                    };
                    ep_count += 1;
                    s.episodes.push(ep);
                }
                let existing = s.seasons.iter().position(|se| se.season_number == n);
                let mut entry = tmm_core::tvshow::Season::new(n);
                entry.episode_count = ep_count;
                match existing {
                    Some(i) => s.seasons[i] = entry,
                    None => s.seasons.push(entry),
                }
            }
        }
        s.episodes.sort_by_key(|e| (e.season_number, e.episode_number));
        Ok(s)
    }

    // ---------------------------------------------------------- artwork

    /// Download a single TMDB image (poster/backdrop/logo) to `target`.
    ///
    /// `target`'s extension is not required to match — the caller decides the
    /// file name (e.g. `poster.jpg`). Returns `Ok(path)` on success.
    pub fn download_image(
        &self,
        file_path: &str,
        size: PosterSize,
        target: &std::path::Path,
    ) -> TmdbResult<std::path::PathBuf> {
        let Some(url) = self.poster_url(file_path, size) else {
            return Err(TmdbError::Api(format!("no image for '{file_path}'")));
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = reqwest::blocking::get(&url)
            .map_err(TmdbError::Http)?
            .bytes()
            .map_err(TmdbError::Http)?;
        if bytes.is_empty() {
            return Err(TmdbError::Api("empty image response".to_string()));
        }
        std::fs::write(target, &bytes)?;
        Ok(target.to_path_buf())
    }

    /// Download a movie's poster to `dir/poster.jpg` (largest poster wins).
    /// Returns the saved path, or `Ok(None)` if there is no poster.
    pub fn download_movie_poster(
        &self,
        posters: &[TmdbPoster],
        dir: &std::path::Path,
    ) -> TmdbResult<Option<std::path::PathBuf>> {
        let Some(best) = best_by_width(posters) else {
            return Ok(None);
        };
        let target = dir.join("poster.jpg");
        if target.exists() {
            return Ok(Some(target));
        }
        Ok(Some(self.download_image(&best.file_path, PosterSize::W500, &target)?))
    }

    /// Download a show's artwork set into `dir`:
    /// `poster.jpg` (best poster), `fanart.jpg` (best backdrop), `banner.jpg`
    /// (best logo). Missing kinds are skipped. Returns the files saved this run.
    pub fn download_show_artwork(
        &self,
        posters: &[TmdbPoster],
        backdrops: &[TmdbPoster],
        logos: &[TmdbPoster],
        dir: &std::path::Path,
    ) -> TmdbResult<Vec<std::path::PathBuf>> {
        std::fs::create_dir_all(dir)?;
        let mut saved = Vec::new();
        for (cands, name, size) in [
            (posters, "poster.jpg", PosterSize::W500),
            (backdrops, "fanart.jpg", PosterSize::Original),
            (logos, "banner.jpg", PosterSize::W500),
        ] {
            if let Some(best) = best_by_width(cands) {
                let target = dir.join(name);
                if target.exists() {
                    saved.push(target);
                } else if let Ok(p) = self.download_image(&best.file_path, size, &target) {
                    saved.push(p);
                }
            }
        }
        Ok(saved)
    }
}

/// TMDB answers HTTP 200 with a `{"success":false,...}` body for bad keys,
/// rate limits and other server errors. Surface that as a `TmdbError::Api`
/// instead of letting the parser fail opaquely (or silently return no hits).
fn check_tmdb_success(json: &str) -> TmdbResult<()> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
        if v.get("success").and_then(|s| s.as_bool()) == Some(false) {
            let msg = v
                .get("status_message")
                .and_then(|m| m.as_str())
                .unwrap_or("unknown TMDB error");
            return Err(TmdbError::Api(msg.to_string()));
        }
    }
    Ok(())
}

/// The poster with the largest width (best quality), or `None`.
pub fn best_by_width<'a>(posters: &'a [TmdbPoster]) -> Option<&'a TmdbPoster> {
    posters.iter().max_by_key(|p| p.width)
}

/// Parse a TMDB `/search/movie` response.
pub fn parse_search(json: &str) -> TmdbResult<Vec<TmdbMovieSearchResult>> {
    let v: SearchResponse = serde_json::from_str(json)?;
    Ok(v.results.into_iter().map(Into::into).collect())
}

/// Parse a TMDB `/movie/{id}` response (with credits/videos/images appended).
pub fn parse_details(json: &str) -> TmdbResult<TmdbMovieDetails> {
    let v: DetailsResponse = serde_json::from_str(json)?;
    let credits = v.credits.clone();
    let videos = v.videos.clone();
    let images = v.images.clone();
    let mut d: TmdbMovieDetails = v.into();
    if let Some(credits) = credits {
        d.cast = credits
            .cast
            .into_iter()
            .map(|c| TmdbCastMember { name: c.name, character: c.character })
            .collect();
        d.crew = credits
            .crew
            .into_iter()
            .map(|c| TmdbCastMember { name: c.name, character: c.job })
            .collect();
    }
    if let Some(videos) = videos {
        d.trailers = videos.results.into_iter().map(Into::into).collect();
    }
    if let Some(images) = images {
        d.posters = images
            .posters
            .into_iter()
            .map(|p| TmdbPoster { file_path: p.file_path, width: p.width, height: p.height })
            .collect();
    }
    Ok(d)
}

/// Parse a TMDB `/collection/{id}` response into a [`TmdbCollection`].
pub fn parse_collection(json: &str) -> TmdbResult<TmdbCollection> {
    let v: CollectionResponse = serde_json::from_str(json)?;
    Ok(v.into())
}

/// Apply TMDB details to a movie, preserving the local file paths.
pub fn apply_details_to_movie(details: TmdbMovieDetails, movie: &Movie) -> Movie {
    let mut m = movie.clone();
    m.ids.tmdb_id = Some(details.tmdb_id);
    if !details.imdb_id.is_empty() {
        m.ids.imdb_id = Some(details.imdb_id.clone());
    }
    if !details.release_date.is_empty() {
        if let Some(dt) = parse_iso_date(&details.release_date) {
            m.release_date = Some(dt);
            m.year = Some(dt.year() as i32);
        }
    }
    if !details.title.is_empty() {
        m.title = details.title;
    }
    if !details.original_title.is_empty() {
        m.original_title = Some(details.original_title);
    }
    if let Some(c) = &details.collection {
        if c.collection_id > 0 {
            m.set_tmdb_id = Some(c.collection_id);
        }
        if !c.name.is_empty() {
            m.set = Some(c.name.clone());
        }
    }
    if !details.tagline.is_empty() {
        m.tagline = Some(details.tagline);
    }
    if !details.overview.is_empty() {
        m.plot = Some(details.overview);
    }
    if details.runtime > 0 {
        m.runtime = Some(details.runtime);
    }
    if !details.genres.is_empty() {
        m.genres = details.genres;
    }
    if let Some(company) = details.production_companies.into_iter().next() {
        m.studio = Some(company);
    }
    if let Some(lang) = details.spoken_languages.into_iter().next() {
        m.language = Some(lang);
    }
    if details.vote_average > 0.0 {
        m.ratings.push(Rating {
            source: "tmdb".to_string(),
            value: details.vote_average,
            votes: Some(details.vote_count),
            ..Default::default()
        });
    }
    m.actors = details
        .cast
        .into_iter()
        .map(|c| Person { name: c.name, role: Some(c.character), ..Default::default() })
        .collect();
    m.directors = details
        .crew
        .into_iter()
        .filter(|c| c.character.eq_ignore_ascii_case("Director"))
        .map(|c| Person { name: c.name, role: None, ..Default::default() })
        .collect();
    m.trailers = details
        .trailers
        .into_iter()
        .filter(|t| t.r#type == "Trailer" && t.site == "YouTube")
        .take(3)
        .map(|t| Trailer {
            url: format!("https://www.youtube.com/watch?v={}", t.key),
            quality: Some(t.name),
            ..Default::default()
        })
        .collect();
    if let Some(best) = details.posters.into_iter().max_by_key(|p| p.width) {
        m.poster_path = Some(std::path::PathBuf::from(best.file_path));
    }
    m
}

/// Parse a TMDB `/search/tv` response.
pub fn parse_show_search(json: &str) -> TmdbResult<Vec<TmdbShowSearchResult>> {
    let v: ShowSearchResponse = serde_json::from_str(json)?;
    Ok(v.results.into_iter().map(Into::into).collect())
}

/// Parse a TMDB `/tv/{id}` response (with external_ids/credits/videos/images).
pub fn parse_show_details(json: &str) -> TmdbResult<TmdbShowDetails> {
    let v: ShowDetailsResponse = serde_json::from_str(json)?;
    let credits = v.credits.clone();
    let images = v.images.clone();
    let mut d: TmdbShowDetails = v.into();
    if let Some(credits) = credits {
        d.cast = credits
            .cast
            .into_iter()
            .map(|c| TmdbCastMember { name: c.name, character: c.character })
            .collect();
        d.creators = credits
            .crew
            .into_iter()
            .filter(|c| c.job.eq_ignore_ascii_case("Creator"))
            .map(|c| c.name)
            .collect();
    }
    if let Some(images) = images {
        d.posters = images
            .posters
            .into_iter()
            .map(|p| TmdbPoster { file_path: p.file_path, width: p.width, height: p.height })
            .collect();
        d.backdrops = images
            .backdrops
            .into_iter()
            .map(|p| TmdbPoster { file_path: p.file_path, width: p.width, height: p.height })
            .collect();
        d.logos = images
            .logos
            .into_iter()
            .map(|p| TmdbPoster { file_path: p.file_path, width: p.width, height: p.height })
            .collect();
    }
    Ok(d)
}

/// Parse a TMDB `/tv/{id}/season/{n}` response.
pub fn parse_show_season(json: &str) -> TmdbResult<TmdbSeason> {
    let v: SeasonResponse = serde_json::from_str(json)?;
    Ok(v.into())
}

/// Apply TMDB show details to a `TvShow`, preserving local data (file paths,
/// already-known episodes).
pub fn apply_details_to_show(
    details: TmdbShowDetails,
    show: &tmm_core::tvshow::TvShow,
) -> tmm_core::tvshow::TvShow {
    use tmm_core::tvshow::{Person, Rating};

    let mut s = show.clone();
    s.ids.tmdb_id = Some(details.tmdb_id);
    if !details.imdb_id.is_empty() {
        s.ids.imdb_id = Some(details.imdb_id.clone());
    }
    if let Some(dt) = parse_iso_date(&details.first_air_date) {
        s.release_date = Some(dt);
        s.year = Some(dt.year() as i32);
    }
    if !details.title.is_empty() {
        s.title = details.title;
        s.sort_title = s.title.clone();
    }
    if !details.original_title.is_empty() {
        s.original_title = Some(details.original_title);
    }
    if !details.tagline.is_empty() {
        s.tagline = Some(details.tagline);
    }
    if !details.overview.is_empty() {
        s.plot = Some(details.overview);
    }
    if !details.genres.is_empty() {
        s.genres = details.genres;
    }
    if let Some(company) = details.production_companies.into_iter().next() {
        s.studio = Some(company);
    }
    if details.vote_average > 0.0 {
        s.rating = Some(Rating {
            value: details.vote_average,
            source: "tmdb".to_string(),
            ..Default::default()
        });
    }
    s.actors = details
        .cast
        .into_iter()
        .map(|c| Person { name: c.name, role: Some(c.character), ..Default::default() })
        .collect();
    s.creators = details
        .creators
        .into_iter()
        .map(|name| Person { name, role: None, ..Default::default() })
        .collect();
    // Remember the best poster image so artwork download can reuse it.
    if let Some(best) = details.posters.into_iter().max_by_key(|p| p.width) {
        s.artwork_path = Some(std::path::PathBuf::from(best.file_path));
    }
    s
}

/// Parse an ISO date or datetime from TMDB ("2010-06-16" or "2010-07-15T00:00:00.000Z").
pub fn parse_iso_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = s.parse::<chrono::DateTime<chrono::Utc>>() {
        return Some(dt);
    }
    if let Ok(d) = s.parse::<chrono::NaiveDateTime>() {
        return Some(d.and_utc());
    }
    if let Ok(d) = s.parse::<chrono::NaiveDate>() {
        if let Some(dt) = d.and_hms_opt(0, 0, 0) {
            return Some(dt.and_utc());
        }
    }
    None
}

/// The TMDB provider as a [`tmm_core::movie::tasks::MovieMetadataProvider`].
///
/// `tmm-core` defines the trait (it cannot depend on this crate — the edge
/// runs the other way), so this is where the seam is filled in. Implementing
/// it here rather than in the app keeps the app free of provider specifics
/// and lets any caller scrape movies through the shared task.
pub struct TmdbMovieProvider {
    scraper: TmdbScraper,
}

impl TmdbMovieProvider {
    /// Build a provider for `api_key`. An empty key is fine: the scraper
    /// falls back to its bundled key, exactly like the app's search path.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            scraper: TmdbScraper::new(api_key.into()),
        }
    }
}

impl tmm_core::movie::tasks::MovieMetadataProvider for TmdbMovieProvider {
    fn name(&self) -> &'static str {
        "tmdb"
    }

    fn search(
        &self,
        query: &str,
        year: Option<i32>,
        allow_adult: bool,
    ) -> anyhow::Result<Vec<tmm_core::movie::tasks::MovieHit>> {
        let hits = self
            .scraper
            .search_movies_with_adult_language(query, year, allow_adult, None)
            .map_err(|e| anyhow::anyhow!("TMDB search: {e}"))?;
        Ok(hits
            .into_iter()
            .map(|h| {
                let year = h.year();
                tmm_core::movie::tasks::MovieHit {
                    id: h.tmdb_id.to_string(),
                    title: h.title,
                    year,
                    vote: h.vote_average as f64,
                }
            })
            .collect())
    }

    fn details(&self, id: &str) -> anyhow::Result<Option<tmm_core::Movie>> {
        let tmdb_id: i64 = id
            .parse()
            .map_err(|_| anyhow::anyhow!("TMDB id {id:?} is not a number"))?;
        let details = self
            .scraper
            .get_movie_details(tmdb_id)
            .map_err(|e| anyhow::anyhow!("TMDB details for {id}: {e}"))?;
        // Merged onto an empty base: the task keeps the movie's local file
        // paths by merging this result into it.
        Ok(Some(apply_details_to_movie(details, &tmm_core::Movie::new())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_JSON: &str = r#"{
      "page": 1,
      "results": [
        {
          "id": 27205,
          "title": "Inception",
          "original_title": "Inception",
          "release_date": "2010-06-16",
          "vote_average": 8.36,
          "vote_count": 34000,
          "overview": "A thief who steals corporate secrets through dream-sharing.",
          "poster_path": "/9gk7adHYEjXJskLcKBzCwiYI0eO.jpg"
        },
        {
          "id": 68524,
          "title": "Inception",
          "original_title": "Inception 2",
          "release_date": "2021-01-01",
          "vote_average": 1.0,
          "vote_count": 5,
          "overview": "",
          "poster_path": ""
        }
      ]
    }"#;

    const DETAILS_JSON: &str = r#"{
      "id": 27205,
      "title": "Inception",
      "original_title": "Inception",
      "tagline": "Your mind is the scene of the crime.",
      "overview": "A thief who steals corporate secrets through dream-sharing technology.",
      "runtime": 148,
      "genres": [{"id": 28, "name": "Action"}, {"id": 878, "name": "Science Fiction"}],
      "production_companies": [{"id": 923, "name": "Legendary Pictures"}],
      "spoken_languages": [{"english_name": "English", "iso_639_1": "en"}],
      "imdb_id": "tt1375666",
      "release_date": "2010-07-15T00:00:00.000Z",
      "vote_average": 8.36,
      "vote_count": 34000,
      "credits": {
        "cast": [
          {"name": "Leonardo DiCaprio", "character": "Dom Cobb"},
          {"name": "Joseph Gordon-Levitt", "character": "Arthur"}
        ],
        "crew": [
          {"name": "Christopher Nolan", "job": "Director"},
          {"name": "Emma Thomas", "job": "Producer"}
        ]
      },
      "videos": {
        "results": [
          {"name": "Official Trailer", "key": "YoHD9XEInc0", "site": "YouTube", "type": "Trailer"},
          {"name": "Teaser", "key": "abc123", "site": "YouTube", "type": "Teaser"}
        ]
      },
      "images": {
        "posters": [
          {"file_path": "/small.jpg", "width": 350, "height": 524},
          {"file_path": "/large.jpg", "width": 780, "height": 1168}
        ]
      }
    }"#;

    #[test]
    fn parse_search_results() {
        let results = parse_search(SEARCH_JSON).unwrap();
        assert_eq!(results.len(), 2);
        let first = &results[0];
        assert_eq!(first.tmdb_id, 27205);
        assert_eq!(first.title, "Inception");
        assert_eq!(first.year(), Some(2010));
        assert!((first.vote_average - 8.36_f32).abs() < 0.001);
    }

    #[test]
    fn parse_details_full() {
        let d = parse_details(DETAILS_JSON).unwrap();
        assert_eq!(d.tmdb_id, 27205);
        assert_eq!(d.runtime, 148);
        assert_eq!(d.genres, vec!["Action".to_string(), "Science Fiction".to_string()]);
        assert_eq!(d.imdb_id, "tt1375666");
        assert_eq!(d.production_companies, vec!["Legendary Pictures".to_string()]);
        assert_eq!(d.spoken_languages, vec!["English".to_string()]);
        assert_eq!(d.cast.len(), 2);
        assert_eq!(d.cast[0].character, "Dom Cobb");
        assert_eq!(d.crew.len(), 2);
        assert_eq!(d.trailers.len(), 2);
        assert_eq!(d.posters.len(), 2);
    }

    #[test]
    fn apply_details_fills_movie_fields() {
        let d = parse_details(DETAILS_JSON).unwrap();
        let mut movie = Movie::new();
        movie.title = "inception".to_string();
        movie.file_path = Some(std::path::PathBuf::from("/movies/inception.mkv"));

        let m = apply_details_to_movie(d, &movie);
        assert_eq!(m.ids.tmdb_id, Some(27205));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt1375666"));
        assert_eq!(m.year, Some(2010));
        assert_eq!(m.runtime, Some(148));
        assert_eq!(m.genres, vec!["Action".to_string(), "Science Fiction".to_string()]);
        assert!(m.plot.is_some());
        assert!(m.studio.as_deref() == Some("Legendary Pictures"));
        assert!(m.ratings.iter().any(|r| r.source == "tmdb" && r.value > 8.0));
        assert_eq!(m.actors.len(), 2);
        assert_eq!(m.actors[0].role.as_deref(), Some("Dom Cobb"));
        // Only crew members who are directors.
        assert_eq!(m.directors.len(), 1);
        assert_eq!(m.directors[0].name, "Christopher Nolan");
        // Only YouTube trailers of type "Trailer".
        assert_eq!(m.trailers.len(), 1);
        assert_eq!(m.trailers[0].url, "https://www.youtube.com/watch?v=YoHD9XEInc0");
        // Largest poster wins.
        assert_eq!(m.poster_path.as_deref().map(std::path::Path::new), Some(std::path::Path::new("/large.jpg")));
        // Local file path preserved.
        assert_eq!(m.file_path, Some(std::path::PathBuf::from("/movies/inception.mkv")));
    }

    /// Job 6: a TMDB movie-details response carrying `belongs_to_collection`
    /// must expose the collection id + name, and `parse_collection` must map
    /// a `/collection/{id}` response onto a [`TmdbCollection`].
    #[test]
    fn movie_details_and_collection_parsing() {
        let movie_json = r#"{
            "id": 155,
            "title": "Inception",
            "original_title": "Inception",
            "overview": "A thief who steals corporate secrets.",
            "release_date": "2010-06-30",
            "vote_average": 8.4,
            "vote_count": 10000,
            "belongs_to_collection": { "id": 4952, "name": "Inception Collection" }
        }"#;
        let d = parse_details(movie_json).unwrap();
        let Some(col) = d.collection.as_ref() else { panic!("collection expected") };
        assert_eq!(col.collection_id, 4952);
        assert_eq!(col.name, "Inception Collection");

        let m = apply_details_to_movie(d, &Movie::new());
        assert_eq!(m.set_tmdb_id, Some(4952));
        assert_eq!(m.set.as_deref(), Some("Inception Collection"));

        let collection_json = r#"{
            "id": 4952,
            "name": "Inception Collection",
            "overview": "A collection of mind-bending films.",
            "release_date": "2010-07-15",
            "poster_path": "/poster.jpg",
            "backdrop_path": "/fanart.jpg"
        }"#;
        let c = parse_collection(collection_json).unwrap();
        assert_eq!(c.collection_id, 4952);
        assert_eq!(c.name, "Inception Collection");
        assert_eq!(c.overview, "A collection of mind-bending films.");
        assert_eq!(c.release_date, "2010-07-15");
        assert_eq!(c.poster_path, "/poster.jpg");
        assert_eq!(c.backdrop_path, "/fanart.jpg");
    }

    /// Job 7: a TMDB `{"success":false,...}` body (bad key / rate limit)
    /// must surface as a clear `TmdbError::Api` — not as a parse failure or
    /// a silent "no results".
    #[test]
    fn tmdb_error_body_is_rejected() {
        let bad = r#"{"success":false,"status_code":7,"status_message":"Invalid API key"}"#;
        assert!(matches!(
            check_tmdb_success(bad),
            Err(TmdbError::Api(m)) if m.contains("Invalid API key")
        ));
        let good = r#"{"page":1,"results":[]}"#;
        assert!(check_tmdb_success(good).is_ok());
        let non_json = "not json";
        assert!(check_tmdb_success(non_json).is_ok());
    }

    /// Job 16: an empty user key falls back to the built-in key (like the
    /// original tinyMediaManager), and a pasted full URL is reduced to its
    /// `api_key` parameter.
    #[test]
    fn api_key_defaults_and_sanitizes() {
        assert_eq!(TmdbScraper::new(String::new()).api_key(), DEFAULT_API_KEY);
        assert_eq!(TmdbScraper::new("   ".into()).api_key(), DEFAULT_API_KEY);
        assert_eq!(TmdbScraper::new("user-key-123".into()).api_key(), "user-key-123");
        assert_eq!(
            TmdbScraper::new("https://api.themoviedb.org/3/search/movie?api_key=url-key-99&query=x".into()).api_key(),
            "url-key-99"
        );
    }

    #[test]
    fn poster_url_built_from_path() {
        let s = TmdbScraper::new("key".into());
        let url = s.poster_url("/abc.jpg", PosterSize::W500).unwrap();
        assert_eq!(url, "https://image.tmdb.org/t/p/w500/abc.jpg");
        assert!(s.poster_url("", PosterSize::W500).is_none());
        assert!(s.poster_url("/x.jpg", PosterSize::Original).unwrap().ends_with("/original/x.jpg"));
    }

    #[test]
    fn best_by_width_picks_largest() {
        let posters = vec![
            TmdbPoster { file_path: "/s.jpg".into(), width: 350, height: 500 },
            TmdbPoster { file_path: "/l.jpg".into(), width: 780, height: 1168 },
            TmdbPoster { file_path: "/m.jpg".into(), width: 500, height: 750 },
        ];
        let best = best_by_width(&posters).unwrap();
        assert_eq!(best.file_path, "/l.jpg");
        assert!(best_by_width(&[]).is_none());
    }

    const SHOW_SEARCH_JSON: &str = r#"{
      "page": 1,
      "results": [
        {
          "id": 1399,
          "name": "Breaking Bad",
          "first_air_date": "2008-01-20",
          "vote_average": 8.9,
          "vote_count": 20000,
          "overview": "A chemistry teacher diagnosed with cancer turns to manufacturing meth.",
          "poster_path": "/ggFHVNu6YYI5L9pCfOacjizyUe.jpg"
        }
      ]
    }"#;

    const SHOW_DETAILS_JSON: &str = r#"{
      "id": 1399,
      "name": "Breaking Bad",
      "original_name": "Breaking Bad",
      "tagline": "All Hail the King",
      "overview": "A chemistry teacher diagnosed with cancer turns to manufacturing methamphetamine.",
      "first_air_date": "2008-01-20",
      "number_of_seasons": 5,
      "genres": [{"id": 18, "name": "Drama"}, {"id": 80, "name": "Crime"}],
      "production_companies": [{"id": 2, "name": "Sony Pictures Television"}],
      "spoken_languages": [{"english_name": "English", "iso_639_1": "en"}],
      "vote_average": 8.9,
      "vote_count": 20000,
      "external_ids": {"imdb_id": "tt0903747"},
      "credits": {
        "cast": [{"name": "Bryan Cranston", "character": "Walter White"}],
        "crew": [
          {"name": "Vince Gilligan", "job": "Creator"},
          {"name": "Someone", "job": "Director"}
        ]
      },
      "images": {
        "posters": [
          {"file_path": "/small.jpg", "width": 342, "height": 509},
          {"file_path": "/big.jpg", "width": 780, "height": 1168}
        ],
        "backdrops": [{"file_path": "/fanart.jpg", "width": 1280, "height": 720}],
        "logos": [{"file_path": "/logo.png", "width": 400, "height": 100}]
      }
    }"#;

    const SEASON_JSON: &str = r#"{
      "season_number": 1,
      "episodes": [
        {"episode_number": 1, "name": "Pilot", "overview": "A chemistry teacher is diagnosed with cancer.", "air_date": "2008-01-20", "runtime": 59},
        {"episode_number": 2, "name": "Cat's in the Bag...", "overview": "", "air_date": "2008-01-25", "runtime": 50}
      ]
    }"#;

    #[test]
    fn parse_tv_search_results() {
        let r = parse_show_search(SHOW_SEARCH_JSON).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].tmdb_id, 1399);
        assert_eq!(r[0].year(), Some(2008));
    }

    #[test]
    fn parse_show_details_full() {
        let d = parse_show_details(SHOW_DETAILS_JSON).unwrap();
        assert_eq!(d.tmdb_id, 1399);
        assert_eq!(d.imdb_id, "tt0903747");
        assert_eq!(d.genres, vec!["Drama".to_string(), "Crime".to_string()]);
        assert_eq!(d.creators, vec!["Vince Gilligan".to_string()]);
        assert_eq!(d.cast.len(), 1);
        assert_eq!(d.cast[0].character, "Walter White");
        assert_eq!(d.posters.len(), 2);
        assert_eq!(d.backdrops.len(), 1);
        assert_eq!(d.logos.len(), 1);
        assert_eq!(d.season_count, 5);
    }

    #[test]
    fn parse_tv_season() {
        let s = parse_show_season(SEASON_JSON).unwrap();
        assert_eq!(s.season_number, 1);
        assert_eq!(s.episodes.len(), 2);
        assert_eq!(s.episodes[0].title, "Pilot");
        assert_eq!(s.episodes[0].runtime, 59);
    }

    #[test]
    fn apply_details_fills_show_fields() {
        let d = parse_show_details(SHOW_DETAILS_JSON).unwrap();
        let mut show = tmm_core::tvshow::TvShow::new();
        show.title = "breaking bad".to_string();
        show.file_path = Some(std::path::PathBuf::from("/tv/Breaking Bad"));

        let s = apply_details_to_show(d, &show);
        assert_eq!(s.ids.tmdb_id, Some(1399));
        assert_eq!(s.ids.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(s.year, Some(2008));
        assert_eq!(s.title, "Breaking Bad");
        assert_eq!(s.creators.len(), 1);
        assert!(s.rating.as_ref().map(|r| r.source == "tmdb").unwrap());
        // Largest poster wins.
        assert_eq!(
            s.artwork_path.as_deref().map(std::path::Path::new),
            Some(std::path::Path::new("/big.jpg"))
        );
        // Local file path preserved.
        assert_eq!(s.file_path, Some(std::path::PathBuf::from("/tv/Breaking Bad")));
    }
}
