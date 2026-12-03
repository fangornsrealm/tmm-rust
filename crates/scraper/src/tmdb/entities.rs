//! TMDB API response entities and the normalized result types.

use serde::Deserialize;

/// A search result from TMDB `/search/movie`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TmdbMovieSearchResult {
    pub tmdb_id: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub vote_average: f32,
    #[serde(default)]
    pub vote_count: u32,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub poster_path: String,
}

impl TmdbMovieSearchResult {
    /// The year extracted from the release date.
    pub fn year(&self) -> Option<i32> {
        self.release_date.get(..4).and_then(|y| y.parse().ok())
    }
}

/// A cast/crew member.
#[derive(Debug, Clone, PartialEq)]
pub struct TmdbCastMember {
    pub name: String,
    pub character: String,
}

/// A video/trailer entry.
#[derive(Debug, Clone, PartialEq)]
pub struct TmdbTrailer {
    pub name: String,
    pub key: String,
    pub site: String,
    pub r#type: String,
    /// TMDB's downloadable video file (e.g. `/videos/.../913.mp4`), if any.
    pub file: String,
}

/// A poster image entry.
#[derive(Debug, Clone, PartialEq)]
pub struct TmdbPoster {
    pub file_path: String,
    pub width: u32,
    pub height: u32,
}

/// Normalized movie details (search result + credits + videos + images).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmdbMovieDetails {
    pub tmdb_id: i64,
    pub title: String,
    pub original_title: String,
    pub tagline: String,
    pub overview: String,
    pub runtime: u32,
    pub genres: Vec<String>,
    pub production_companies: Vec<String>,
    pub spoken_languages: Vec<String>,
    pub imdb_id: String,
    pub release_date: String,
    pub vote_average: f32,
    pub vote_count: u32,
    pub cast: Vec<TmdbCastMember>,
    pub crew: Vec<TmdbCastMember>,
    pub trailers: Vec<TmdbTrailer>,
    pub posters: Vec<TmdbPoster>,
    /// The movie's collection / movie-set (TMDB `belongs_to_collection`).
    /// `None` when the movie is not part of a known collection.
    pub collection: Option<TmdbCollection>,
}

/// A TMDB movie collection (a "movie set" / franchise). Mirrors
/// `org.tinymediamanager.scraper.tmdb.entities.Collection`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmdbCollection {
    /// The TMDB collection id.
    pub collection_id: i64,
    pub name: String,
    pub overview: String,
    /// The release date of the latest part (ISO string, e.g. `"2019-05-01"`).
    pub release_date: String,
    /// Poster file path (relative, e.g. `/abc.jpg`).
    pub poster_path: String,
    /// Backdrop file path (relative, e.g. `/def.jpg`).
    pub backdrop_path: String,
}

// ---------------------------------------------------------------- raw API

#[derive(Deserialize, Clone)]
pub(crate) struct SearchResponse {
    #[serde(default)]
    pub(crate) results: Vec<SearchResult>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct SearchResult {
    #[serde(rename = "id")]
    pub(crate) tmdb_id: i64,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) original_title: String,
    // TMDB returns `null` for `release_date`/`poster_path` when absent
    // (e.g. titles without a US release date or artwork), so accept both.
    #[serde(default)]
    pub(crate) release_date: Option<String>,
    #[serde(default)]
    pub(crate) vote_average: f32,
    #[serde(default)]
    pub(crate) vote_count: u32,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default)]
    pub(crate) poster_path: Option<String>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct DetailsResponse {
    #[serde(rename = "id")]
    pub(crate) tmdb_id: i64,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) original_title: String,
    #[serde(default)]
    pub(crate) tagline: String,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default)]
    pub(crate) runtime: u32,
    #[serde(default)]
    pub(crate) genres: Vec<Named>,
    #[serde(default)]
    pub(crate) production_companies: Vec<Named>,
    #[serde(default)]
    pub(crate) spoken_languages: Vec<Lang>,
    // TMDB returns `null` (not `"N/A"`) when no IMDB id / release date exists.
    #[serde(default)]
    pub(crate) imdb_id: Option<String>,
    #[serde(default)]
    pub(crate) release_date: Option<String>,
    #[serde(default)]
    pub(crate) vote_average: f32,
    #[serde(default)]
    pub(crate) vote_count: u32,
    pub(crate) credits: Option<Credits>,
    pub(crate) videos: Option<Videos>,
    pub(crate) images: Option<Images>,
    #[serde(default, rename = "belongs_to_collection")]
    pub(crate) collection: Option<ApiCollection>,
}

/// The `belongs_to_collection` object in a TMDB movie-details response.
#[derive(Deserialize, Clone, Default)]
pub(crate) struct ApiCollection {
    #[serde(default)]
    pub(crate) id: i64,
    #[serde(default)]
    pub(crate) name: String,
}

/// A TMDB `/collection/{id}` response (a movie set / franchise).
#[derive(Deserialize, Clone, Debug, Default)]
pub(crate) struct CollectionResponse {
    #[serde(default)]
    pub(crate) id: i64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default, rename = "release_date")]
    pub(crate) release_date: String,
    #[serde(default, rename = "poster_path")]
    pub(crate) poster_path: String,
    #[serde(default, rename = "backdrop_path")]
    pub(crate) backdrop_path: String,
}

impl From<CollectionResponse> for TmdbCollection {
    fn from(v: CollectionResponse) -> Self {
        Self {
            collection_id: v.id,
            name: v.name,
            overview: v.overview,
            release_date: v.release_date,
            poster_path: v.poster_path,
            backdrop_path: v.backdrop_path,
        }
    }
}

#[derive(Deserialize, Clone)]
pub(crate) struct Named {
    #[serde(default)]
    pub(crate) name: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Lang {
    #[serde(rename = "english_name", default)]
    pub(crate) english_name: String,
    #[serde(rename = "iso_639_1", default)]
    pub(crate) iso: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Credits {
    #[serde(default)]
    pub(crate) cast: Vec<ApiCast>,
    #[serde(default)]
    pub(crate) crew: Vec<ApiCrew>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ApiCast {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) character: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ApiCrew {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) job: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Videos {
    #[serde(default)]
    pub(crate) results: Vec<ApiVideo>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ApiVideo {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) key: String,
    #[serde(default)]
    pub(crate) site: String,
    #[serde(default)]
    pub(crate) r#type: String,
    #[serde(default)]
    pub(crate) file: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Images {
    #[serde(default)]
    pub(crate) posters: Vec<ApiImage>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ApiImage {
    #[serde(default)]
    pub(crate) file_path: String,
    #[serde(default)]
    pub(crate) width: u32,
    #[serde(default)]
    pub(crate) height: u32,
}

impl From<DetailsResponse> for TmdbMovieDetails {
    fn from(v: DetailsResponse) -> Self {
        Self {
            tmdb_id: v.tmdb_id,
            title: v.title,
            original_title: v.original_title,
            tagline: v.tagline,
            overview: v.overview,
            runtime: v.runtime,
            genres: v.genres.into_iter().map(|g| g.name).collect(),
            production_companies: v.production_companies.into_iter().map(|c| c.name).collect(),
            spoken_languages: v
                .spoken_languages
                .into_iter()
                .map(|l| {
                    if l.english_name.is_empty() {
                        l.iso
                    } else {
                        l.english_name
                    }
                })
                .collect(),
            imdb_id: v.imdb_id.unwrap_or_default(),
            release_date: v.release_date.unwrap_or_default(),
            vote_average: v.vote_average,
            vote_count: v.vote_count,
            cast: Vec::new(),
            crew: Vec::new(),
            trailers: Vec::new(),
            posters: Vec::new(),
            collection: v.collection.filter(|c| c.id > 0).map(|c| TmdbCollection {
                collection_id: c.id,
                name: c.name,
                ..Default::default()
            }),
        }
    }
}

// ---------------------------------------------------------------- TV shows

/// A search result from TMDB `/search/tv`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TmdbShowSearchResult {
    pub tmdb_id: i64,
    #[serde(default, rename = "name")]
    pub title: String,
    #[serde(default)]
    pub first_air_date: String,
    #[serde(default)]
    pub vote_average: f32,
    #[serde(default)]
    pub vote_count: u32,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub poster_path: String,
}

impl TmdbShowSearchResult {
    /// The year extracted from the first-air date.
    pub fn year(&self) -> Option<i32> {
        self.first_air_date.get(..4).and_then(|y| y.parse().ok())
    }
}

/// A season entry with its episodes (from TMDB `/tv/{id}/season/{n}`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmdbSeason {
    pub season_number: u32,
    pub episode_count: u32,
    pub episodes: Vec<TmdbSeasonEpisode>,
}

/// A single episode (from a TMDB season response).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmdbSeasonEpisode {
    pub episode_number: u32,
    pub title: String,
    pub overview: String,
    pub air_date: String,
    pub runtime: u32,
}

/// Normalized TV-show details (details + external_ids + credits + videos +
/// images), mirroring tinyMediaManager's `TmdbTvShowMetadataProvider`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TmdbShowDetails {
    pub tmdb_id: i64,
    pub imdb_id: String,
    pub title: String,
    pub original_title: String,
    pub first_air_date: String,
    pub tagline: String,
    pub overview: String,
    pub genres: Vec<String>,
    pub production_companies: Vec<String>,
    pub spoken_languages: Vec<String>,
    pub vote_average: f32,
    pub vote_count: u32,
    pub cast: Vec<TmdbCastMember>,
    pub creators: Vec<String>,
    pub posters: Vec<TmdbPoster>,
    pub backdrops: Vec<TmdbPoster>,
    pub logos: Vec<TmdbPoster>,
    /// Number of seasons reported by TMDB (`number_of_seasons`).
    pub season_count: u32,
}

// ---------------------------------------------------------------- raw API (TV)

#[derive(Deserialize, Clone)]
pub(crate) struct ShowSearchResponse {
    #[serde(default)]
    pub(crate) results: Vec<ShowSearchResult>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ShowSearchResult {
    #[serde(rename = "id")]
    pub(crate) tmdb_id: i64,
    #[serde(default, rename = "name")]
    pub(crate) title: String,
    // TMDB returns `null` for these when absent (no air date / no artwork).
    #[serde(default)]
    pub(crate) first_air_date: Option<String>,
    #[serde(default)]
    pub(crate) vote_average: f32,
    #[serde(default)]
    pub(crate) vote_count: u32,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default)]
    pub(crate) poster_path: Option<String>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ShowDetailsResponse {
    #[serde(rename = "id")]
    pub(crate) tmdb_id: i64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) original_name: String,
    #[serde(default)]
    pub(crate) tagline: String,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default)]
    pub(crate) first_air_date: String,
    #[serde(default)]
    pub(crate) number_of_seasons: u32,
    #[serde(default)]
    pub(crate) genres: Vec<Named>,
    #[serde(default)]
    pub(crate) production_companies: Vec<Named>,
    #[serde(default)]
    pub(crate) spoken_languages: Vec<Lang>,
    #[serde(default)]
    pub(crate) vote_average: f32,
    #[serde(default)]
    pub(crate) vote_count: u32,
    pub(crate) external_ids: Option<ExternalIds>,
    pub(crate) credits: Option<Credits>,
    #[allow(dead_code)] // part of the API response shape, not used directly
    pub(crate) videos: Option<Videos>,
    pub(crate) images: Option<ShowImages>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ExternalIds {
    #[serde(default)]
    pub(crate) imdb_id: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ShowImages {
    #[serde(default)]
    pub(crate) posters: Vec<ApiImage>,
    #[serde(default)]
    pub(crate) backdrops: Vec<ApiImage>,
    #[serde(default)]
    pub(crate) logos: Vec<ApiImage>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct SeasonResponse {
    #[serde(default)]
    pub(crate) season_number: u32,
    #[serde(default)]
    pub(crate) episodes: Vec<ApiSeasonEpisode>,
}

#[derive(Deserialize, Clone)]
pub(crate) struct ApiSeasonEpisode {
    #[serde(default)]
    pub(crate) episode_number: u32,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) overview: String,
    #[serde(default)]
    pub(crate) air_date: String,
    #[serde(default)]
    pub(crate) runtime: Option<u32>,
}

impl From<ShowSearchResult> for TmdbShowSearchResult {
    fn from(v: ShowSearchResult) -> Self {
        Self {
            tmdb_id: v.tmdb_id,
            title: v.title,
            first_air_date: v.first_air_date.unwrap_or_default(),
            vote_average: v.vote_average,
            vote_count: v.vote_count,
            overview: v.overview,
            poster_path: v.poster_path.unwrap_or_default(),
        }
    }
}

impl From<ShowDetailsResponse> for TmdbShowDetails {
    fn from(v: ShowDetailsResponse) -> Self {
        Self {
            tmdb_id: v.tmdb_id,
            imdb_id: v.external_ids.map(|e| e.imdb_id).unwrap_or_default(),
            title: v.name,
            original_title: v.original_name,
            first_air_date: v.first_air_date,
            tagline: v.tagline,
            overview: v.overview,
            genres: v.genres.into_iter().map(|g| g.name).collect(),
            production_companies: v
                .production_companies
                .into_iter()
                .map(|c| c.name)
                .collect(),
            spoken_languages: v
                .spoken_languages
                .into_iter()
                .map(|l| {
                    if l.english_name.is_empty() {
                        l.iso
                    } else {
                        l.english_name
                    }
                })
                .collect(),
            vote_average: v.vote_average,
            vote_count: v.vote_count,
            cast: Vec::new(),
            creators: Vec::new(),
            posters: Vec::new(),
            backdrops: Vec::new(),
            logos: Vec::new(),
            season_count: v.number_of_seasons,
        }
    }
}

impl From<SeasonResponse> for TmdbSeason {
    fn from(v: SeasonResponse) -> Self {
        let episodes: Vec<TmdbSeasonEpisode> = v
            .episodes
            .into_iter()
            .map(|e| TmdbSeasonEpisode {
                episode_number: e.episode_number,
                title: e.name,
                overview: e.overview,
                air_date: e.air_date,
                runtime: e.runtime.unwrap_or(0),
            })
            .collect();
        Self {
            season_number: v.season_number,
            episode_count: episodes.len() as u32,
            episodes,
        }
    }
}

impl From<SearchResult> for TmdbMovieSearchResult {
    fn from(v: SearchResult) -> Self {
        Self {
            tmdb_id: v.tmdb_id,
            title: v.title,
            original_title: v.original_title,
            release_date: v.release_date.unwrap_or_default(),
            vote_average: v.vote_average,
            vote_count: v.vote_count,
            overview: v.overview,
            poster_path: v.poster_path.unwrap_or_default(),
        }
    }
}

impl From<ApiVideo> for TmdbTrailer {
    fn from(v: ApiVideo) -> Self {
        Self {
            name: v.name,
            key: v.key,
            site: v.site,
            r#type: v.r#type,
            file: v.file,
        }
    }
}
