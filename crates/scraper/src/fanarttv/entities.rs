//! Fanart.tv API response entities and the artwork mapping.
//!
//! Mirrors what the Java `FanartTvMetadataProvider` / `FanartTvMovieArtworkProvider` /
//! `FanartTvTvShowArtworkProvider` consume from `webservice.fanart.tv/v3.2/`
//! (`GET movies/{id}` and `GET tv/{id}`).

use serde::Deserialize;

use tmm_core::movie::{Artwork, ArtworkKind};

/// A single image as returned by the Fanart.tv API
/// (mirrors `org.tinymediamanager.scraper.fanarttv.entities.Image`).
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct FanartTvImage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    /// Language code; `"00"` means language-neutral (used for keyarts).
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub likes: i32,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    /// Season number as a string — `"all"` for season-wide images.
    #[serde(default)]
    pub season: String,
    #[serde(default)]
    pub disc: i32,
    #[serde(default, rename = "disc_type")]
    pub disc_type: String,
}

impl FanartTvImage {
    /// `true` when the image has no language text (empty or `"00"`).
    pub fn is_language_neutral(&self) -> bool {
        self.lang.trim().is_empty() || self.lang == "00"
    }
}

/// All images for one movie / TV show (mirrors `entities.Images`).
///
/// The Fanart.tv API returns all of these keys (empty lists when missing)
/// for both `movies/{id}` and `tv/{id}` lookups.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct FanartTvImages {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "tmdb_id")]
    pub tmdb_id: Option<String>,
    #[serde(default, rename = "imdb_id")]
    pub imdb_id: Option<String>,

    // movies
    #[serde(default)]
    pub hdmovielogo: Vec<FanartTvImage>,
    #[serde(default)]
    pub moviedisc: Vec<FanartTvImage>,
    #[serde(default)]
    pub movielogo: Vec<FanartTvImage>,
    #[serde(default)]
    pub movieposter: Vec<FanartTvImage>,
    #[serde(default)]
    pub hdmovieclearart: Vec<FanartTvImage>,
    #[serde(default)]
    pub movieart: Vec<FanartTvImage>,
    #[serde(default)]
    pub moviebackground: Vec<FanartTvImage>,
    #[serde(default)]
    pub moviebanner: Vec<FanartTvImage>,
    #[serde(default)]
    pub moviethumb: Vec<FanartTvImage>,
    #[serde(default)]
    pub moviesquare: Vec<FanartTvImage>,

    // tv shows
    #[serde(default)]
    pub clearlogo: Vec<FanartTvImage>,
    #[serde(default)]
    pub hdtvlogo: Vec<FanartTvImage>,
    #[serde(default)]
    pub clearart: Vec<FanartTvImage>,
    #[serde(default)]
    pub showbackground: Vec<FanartTvImage>,
    #[serde(default)]
    pub tvthumb: Vec<FanartTvImage>,
    #[serde(default)]
    pub hdclearart: Vec<FanartTvImage>,
    #[serde(default)]
    pub tvbanner: Vec<FanartTvImage>,
    #[serde(default)]
    pub tvposter: Vec<FanartTvImage>,
    #[serde(default)]
    pub seasonposter: Vec<FanartTvImage>,
    #[serde(default)]
    pub seasonthumb: Vec<FanartTvImage>,
    #[serde(default)]
    pub seasonbanner: Vec<FanartTvImage>,
    #[serde(default)]
    pub characterart: Vec<FanartTvImage>,
    #[serde(default)]
    pub tvsquare: Vec<FanartTvImage>,
}

impl FanartTvImages {
    /// `true` when at least one image list contains a usable URL.
    pub fn has_any_images(&self) -> bool {
        let any = |list: &[FanartTvImage]| list.iter().any(|i| !i.url.trim().is_empty());
        [
            &self.hdmovielogo,
            &self.moviedisc,
            &self.movielogo,
            &self.movieposter,
            &self.hdmovieclearart,
            &self.movieart,
            &self.moviebackground,
            &self.moviebanner,
            &self.moviethumb,
            &self.moviesquare,
            &self.clearlogo,
            &self.hdtvlogo,
            &self.clearart,
            &self.showbackground,
            &self.tvthumb,
            &self.hdclearart,
            &self.tvbanner,
            &self.tvposter,
            &self.seasonposter,
            &self.seasonthumb,
            &self.seasonbanner,
            &self.characterart,
            &self.tvsquare,
        ]
        .iter()
        .any(|list| any(list))
    }
}

/// Swap the `/fanart/` path segment for `/preview/` to get the
/// low-resolution preview image (Java: `image.url.replace("/fanart/", "/preview/")`).
pub fn preview_url(url: &str) -> String {
    url.replace("/fanart/", "/preview/")
}

/// Map a Fanart.tv `Images` payload to TMM core `Artwork` values of a given
/// `ArtworkKind`, mirroring the `getArtwork(Images, MediaArtworkType)` switch
/// of the Java `FanartTvMetadataProvider`:
///
/// | ArtworkKind   | fanart.tv sources                                        |
/// |---------------|----------------------------------------------------------|
/// | `Poster`      | `movieposter`, `tvposter`                                |
/// | `Fanart`      | `moviebackground`, `showbackground`                      |
/// | `Banner`      | `moviebanner`, `tvbanner`, `seasonbanner`                |
/// | `Clearart`    | `hdmovieclearart`, `hdclearart`                          |
/// | `Disc`        | `moviedisc`                                              |
/// | `Clearlogo`/`Logo` | `hdmovielogo`, `hdtvlogo` (legacy `clearlogo`/`movielogo` excluded) |
/// | `Thumb`       | `moviethumb`, `tvthumb`, `seasonthumb`                   |
/// | `Keyart`      | `movieposter`/`tvposter` with `lang == "00"` (no text)   |
/// | `Squareart`   | `moviesquare`, `tvsquare`                                |
/// | `Characterart`| `characterart`                                           |
pub fn artworks_for(images: &FanartTvImages, kind: ArtworkKind) -> Vec<Artwork> {
    let mut out: Vec<Artwork> = Vec::new();
    let add = |out: &mut Vec<Artwork>, list: &[FanartTvImage], kind: &ArtworkKind| {
        for img in list {
            if !img.url.trim().is_empty() {
                out.push(Artwork { kind: kind.clone(), url: img.url.clone() });
            }
        }
    };

    match kind {
        ArtworkKind::Poster => {
            add(&mut out, &images.movieposter, &kind);
            add(&mut out, &images.tvposter, &kind);
        }
        ArtworkKind::Fanart => {
            add(&mut out, &images.moviebackground, &kind);
            add(&mut out, &images.showbackground, &kind);
        }
        ArtworkKind::Banner => {
            add(&mut out, &images.moviebanner, &kind);
            add(&mut out, &images.tvbanner, &kind);
            add(&mut out, &images.seasonbanner, &kind);
        }
        ArtworkKind::Clearart => {
            add(&mut out, &images.hdmovieclearart, &kind);
            add(&mut out, &images.hdclearart, &kind);
        }
        ArtworkKind::Disc => {
            add(&mut out, &images.moviedisc, &kind);
        }
        ArtworkKind::Clearlogo | ArtworkKind::Logo => {
            add(&mut out, &images.hdmovielogo, &kind);
            add(&mut out, &images.hdtvlogo, &kind);
        }
        ArtworkKind::Thumb => {
            add(&mut out, &images.moviethumb, &kind);
            add(&mut out, &images.tvthumb, &kind);
            add(&mut out, &images.seasonthumb, &kind);
        }
        ArtworkKind::Keyart => {
            // keyart is actually a poster with the language '00' (no text)
            for img in images.movieposter.iter().chain(images.tvposter.iter()) {
                if img.lang == "00" && !img.url.trim().is_empty() {
                    out.push(Artwork { kind: kind.clone(), url: img.url.clone() });
                }
            }
        }
        ArtworkKind::Squareart => {
            add(&mut out, &images.moviesquare, &kind);
            add(&mut out, &images.tvsquare, &kind);
        }
        ArtworkKind::Characterart => {
            add(&mut out, &images.characterart, &kind);
        }
        ArtworkKind::Actor => {}
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const MOVIE_IMAGES_JSON: &str = r#"{
      "name": "The Dark Knight",
      "tmdb_id": "155",
      "imdb_id": "tt0468569",
      "hdmovielogo": [
        {"id": "l1", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/hdmovielogo.jpg", "lang": "en", "likes": 12, "width": 800, "height": 310}
      ],
      "movieposter": [
        {"id": "p1", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/poster00.jpg", "lang": "00", "likes": 100, "width": 1000, "height": 1426},
        {"id": "p2", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/posterde.jpg", "lang": "de", "likes": 50, "width": 1000, "height": 1426}
      ],
      "moviebackground": [
        {"id": "b1", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/background.jpg", "lang": "00", "likes": 40, "width": 1920, "height": 1080}
      ],
      "moviedisc": [
        {"id": "d1", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/disc.jpg", "lang": "", "likes": 5, "width": 1000, "height": 1000}
      ],
      "moviebanner": [
        {"id": "n1", "url": "https://assets.fanart.tv/legacy/thumbs/movies/155/banner.jpg", "lang": "en", "likes": 7, "width": 1000, "height": 185}
      ]
    }"#;

    pub const TV_IMAGES_JSON: &str = r#"{
      "name": "Breaking Bad",
      "tmdb_id": "1396",
      "imdb_id": "tt0903747",
      "hdtvlogo": [
        {"id": "tl1", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/hdtvlogo.jpg", "lang": "en", "likes": 33, "width": 800, "height": 310}
      ],
      "tvposter": [
        {"id": "tp1", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/poster00.jpg", "lang": "00", "likes": 90, "width": 1000, "height": 1426}
      ],
      "showbackground": [
        {"id": "sb1", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/background.jpg", "lang": "00", "likes": 60, "width": 1920, "height": 1080}
      ],
      "seasonposter": [
        {"id": "sp1", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/season01.jpg", "lang": "00", "likes": 10, "width": 1000, "height": 1426, "season": "1"},
        {"id": "sp2", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/seasonall.jpg", "lang": "00", "likes": 10, "width": 1000, "height": 1426, "season": "all"}
      ],
      "characterart": [
        {"id": "ca1", "url": "https://assets.fanart.tv/legacy/thumbs/tv/1396/walterwhite.jpg", "lang": "en", "likes": 20, "width": 512, "height": 512}
      ]
    }"#;

    #[test]
    fn parse_movie_images() {
        let i: FanartTvImages = serde_json::from_str(MOVIE_IMAGES_JSON).unwrap();
        assert_eq!(i.name, "The Dark Knight");
        assert_eq!(i.tmdb_id.as_deref(), Some("155"));
        assert_eq!(i.imdb_id.as_deref(), Some("tt0468569"));
        assert_eq!(i.movieposter.len(), 2);
        assert_eq!(i.movieposter[0].lang, "00");
        assert_eq!(i.movieposter[0].likes, 100);
        assert_eq!(i.moviedisc[0].url, "https://assets.fanart.tv/legacy/thumbs/movies/155/disc.jpg");
    }

    #[test]
    fn parse_tv_images_includes_season_field() {
        let i: FanartTvImages = serde_json::from_str(TV_IMAGES_JSON).unwrap();
        assert_eq!(i.name, "Breaking Bad");
        assert_eq!(i.seasonposter.len(), 2);
        assert_eq!(i.seasonposter[0].season, "1");
        assert_eq!(i.seasonposter[1].season, "all");
        assert!(i.seasonposter[1].is_language_neutral());
        // missing lists deserialize as empty, not as an error
        assert!(i.movieposter.is_empty());
        assert!(i.moviedisc.is_empty());
    }

    #[test]
    fn posters_include_all_languages() {
        let i: FanartTvImages = serde_json::from_str(MOVIE_IMAGES_JSON).unwrap();
        let a = artworks_for(&i, ArtworkKind::Poster);
        assert_eq!(a.len(), 2);
        assert!(a.iter().all(|x| x.kind == ArtworkKind::Poster));
        assert_eq!(a[0].url, "https://assets.fanart.tv/legacy/thumbs/movies/155/poster00.jpg");
    }

    #[test]
    fn keyart_only_picks_language_neutral_posters() {
        let i: FanartTvImages = serde_json::from_str(MOVIE_IMAGES_JSON).unwrap();
        let a = artworks_for(&i, ArtworkKind::Keyart);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, ArtworkKind::Keyart);
        assert!(a[0].url.ends_with("poster00.jpg"));
    }

    #[test]
    fn backgrounds_map_to_fanart_kind() {
        let i: FanartTvImages = serde_json::from_str(MOVIE_IMAGES_JSON).unwrap();
        let a = artworks_for(&i, ArtworkKind::Fanart);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, ArtworkKind::Fanart);
        assert!(a[0].url.ends_with("background.jpg"));
    }

    #[test]
    fn other_kinds_map_correctly() {
        let i: FanartTvImages = serde_json::from_str(MOVIE_IMAGES_JSON).unwrap();
        assert_eq!(artworks_for(&i, ArtworkKind::Disc).len(), 1);
        assert_eq!(artworks_for(&i, ArtworkKind::Banner).len(), 1);
        assert_eq!(artworks_for(&i, ArtworkKind::Clearlogo).len(), 1);
        assert!(artworks_for(&i, ArtworkKind::Clearart).is_empty());
        assert!(artworks_for(&i, ArtworkKind::Thumb).is_empty());
        assert!(artworks_for(&i, ArtworkKind::Squareart).is_empty());
        assert!(artworks_for(&i, ArtworkKind::Characterart).is_empty());
    }

    #[test]
    fn preview_url_swaps_fanart_for_preview() {
        assert_eq!(
            preview_url("https://assets.fanart.tv/legacy/fanart/movies/155/x.jpg"),
            "https://assets.fanart.tv/legacy/preview/movies/155/x.jpg"
        );
        assert_eq!(preview_url("https://x/asset.jpg"), "https://x/asset.jpg");
    }
}
