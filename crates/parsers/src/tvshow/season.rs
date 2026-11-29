//! TV show *season* NFO parser (Kodi `<season>`).
//!
//! Port of `org.tinymediamanager.core.tvshow.connector.TvShowSeasonNfoParser`.

use std::path::Path;

use tmm_core::movie::{Artwork, ArtworkKind};
use tmm_core::tvshow::Season;

use crate::common::dom;
use crate::common::parsing as p;

/// Parsed season NFO.
#[derive(Debug, Default, Clone)]
pub struct SeasonNfo {
    pub season: i32,
    pub title: String,
    pub sort_title: String,
    pub plot: String,
    pub user_note: String,
    pub posters: Vec<String>,
    pub banners: Vec<String>,
    pub thumbs: Vec<String>,
    pub fanarts: Vec<String>,
    pub unsupported_elements: Vec<String>,
    pub valid: bool,
}

/// Parse season NFO XML content (`<season>`).
pub fn parse_nfo_content(content: &str) -> SeasonNfo {
    let doc = dom::parse(content);
    let Some(root) = doc.root else {
        return SeasonNfo::default();
    };
    if root.name != "season" {
        return SeasonNfo::default();
    }

    let mut nfo = SeasonNfo::default();
    nfo.season = -1;

    if let Some(el) = root.single_child("seasonnumber") {
        nfo.season = p::parse_int(&el.own_text()).unwrap_or(-1) as i32;
    }
    if let Some(el) = root.single_child("title") {
        nfo.title = el.own_text();
    }
    if let Some(el) = root.single_child("sorttitle") {
        nfo.sort_title = el.own_text();
    }
    if let Some(el) = root.single_child("plot") {
        nfo.plot = el.whole_text();
    }
    if let Some(el) = root.single_child("user_note") {
        nfo.user_note = el.whole_text();
    }

    // thumbs → posters / banners / thumbs
    for el in root.child_elements("thumb") {
        let url = el.own_text();
        if url.is_empty() || !p::is_url(&url) {
            continue;
        }
        let aspect = el.attr("aspect");
        if !aspect.is_empty() {
            match aspect.as_str() {
                "poster" => {
                    if !nfo.posters.contains(&url) {
                        nfo.posters.push(url);
                    }
                }
                "banner" => nfo.banners.push(url),
                "landscape" => nfo.thumbs.push(url),
                _ => {}
            }
        } else {
            if !nfo.posters.contains(&url) {
                nfo.posters.push(url);
            }
        }
    }

    // fanart (with optional url prefix)
    if let Some(fanart) = root.single_child("fanart") {
        let prefix = fanart.attr("url");
        let thumb = fanart.child_elements("thumb");
        if !thumb.is_empty() {
            for el in thumb {
                let url = el.own_text();
                if !url.is_empty() && p::is_url(&url) {
                    nfo.fanarts.push(url);
                } else if !url.is_empty() && p::is_url(&prefix) {
                    nfo.fanarts.push(format!("{prefix}{url}"));
                }
            }
        } else if !fanart.own_text().is_empty() && p::is_url(&fanart.own_text()) {
            nfo.fanarts.push(fanart.own_text());
        } else if !fanart.own_text().is_empty() && p::is_url(&prefix) {
            nfo.fanarts.push(format!("{prefix}{}", fanart.own_text()));
        }
    }

    const SUPPORTED: &[&str] = &[
        "seasonnumber", "title", "sorttitle", "plot", "user_note", "thumb",
        "fanart", "lockdata", "uniqueid", "tvdbid", "imdbid", "tmdbid",
        "year", "showtitle", "premiered",
    ];
    for el in root.children() {
        let name = el.name.to_lowercase();
        if !SUPPORTED.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            nfo.unsupported_elements.push(el.to_xml());
        }
    }

    nfo.valid = nfo.season > -1;
    nfo
}

/// Parse a season NFO from a file.
pub fn parse_nfo_file(path: &Path) -> std::io::Result<SeasonNfo> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_nfo_content(&content))
}

impl SeasonNfo {
    /// Map the parsed NFO onto a core `Season`.
    pub fn to_core_season(&self) -> Season {
        let mut season = Season::new(self.season.max(0) as u32);
        season.title = (!self.title.is_empty()).then(|| self.title.clone());
        season.plot = (!self.plot.is_empty()).then(|| self.plot.clone());
        season.note = (!self.user_note.is_empty()).then(|| self.user_note.clone());
        season.sort_title = (!self.sort_title.is_empty()).then(|| self.sort_title.clone());

        for url in &self.posters {
            season.artwork.push(Artwork { kind: ArtworkKind::Poster, url: url.clone() });
        }
        for url in &self.banners {
            season.artwork.push(Artwork { kind: ArtworkKind::Banner, url: url.clone() });
        }
        for url in &self.thumbs {
            season.artwork.push(Artwork { kind: ArtworkKind::Thumb, url: url.clone() });
        }
        for url in &self.fanarts {
            season.artwork.push(Artwork { kind: ArtworkKind::Fanart, url: url.clone() });
        }
        season
    }
}
