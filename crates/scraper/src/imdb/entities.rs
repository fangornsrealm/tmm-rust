//! IMDb response entities (search results + normalized details).
//!
//! IMDb serves its data as server-rendered HTML with an embedded
//! `__NEXT_DATA__` JSON blob (Next.js). We support two search shapes:
//! - `/find/?q=…`        → `props.pageProps.titleResults.results[]`
//! - `/search/title/?title=…` → `props.pageProps.searchResults.titleResults.titleListItems[]`
//!
//! The detail page is plain HTML; we pull fields with regexes mirroring the
//! Java `ImdbParser` (title/year/plot/rating/cast) so parsing is pure and
//! offline-testable.

/// One IMDb search hit (movie, TV show or episode).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImdbSearchResult {
    /// The IMDb id, `tt`-prefixed (e.g. `tt0111161`).
    pub id: String,
    pub title: String,
    /// Release year (0 if unknown).
    pub year: i32,
    /// `kind`: `movie`, `tvSeries`, `tvMiniSeries`, `video`, `episode`, `…`.
    pub kind: String,
    /// Average rating (0.0-10.0, 0 if unknown).
    pub rating: f32,
    /// Poster image URL (absolute), if any.
    pub poster_url: String,
    /// Short plot / line, if present.
    pub overview: String,
}

/// Normalized IMDb movie/show details, extracted from the detail page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImdbDetails {
    pub id: String,
    pub title: String,
    pub original_title: String,
    pub year: i32,
    pub release_date: String,
    pub plot: String,
    pub tagline: String,
    pub rating: f32,
    pub votes: u64,
    pub genres: Vec<String>,
    pub runtime: u32,
    pub mpaa: String,
    pub studio: String,
    pub actors: Vec<String>,
    pub directors: Vec<String>,
    pub writers: Vec<String>,
    pub country: Vec<String>,
    pub trailer_url: String,
    pub top250_rank: u32,
}
