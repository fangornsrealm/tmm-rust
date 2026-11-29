//! Full-fidelity TV show NFO parser (Kodi `<tvshow>`).
//!
//! Port of `org.tinymediamanager.core.tvshow.connector.TvShowNfoParser`.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use tmm_core::movie::MediaIds;
use tmm_core::tvshow::{AiredStatus, EpisodeNumber, Person, PersonType, Season, TvShow};

use crate::common::dom::{self, Element};
use crate::common::parsing as p;

/// Parsed TV show NFO.
#[derive(Debug, Default, Clone)]
pub struct TvShowNfo {
    pub title: String,
    pub original_title: String,
    pub english_title: String,
    pub sort_title: String,
    pub show_title: String,
    pub year: i32,
    pub top250: i64,
    pub plot: String,
    pub outline: String,
    pub tagline: String,
    pub runtime: i64,
    pub certification: String,
    pub release_date: Option<DateTime<Utc>>,
    pub status: AiredStatus,
    pub watched: bool,
    pub playcount: i64,
    pub user_note: String,
    pub tmm_locked: bool,

    pub ids: BTreeMap<String, String>,
    pub ratings: BTreeMap<String, p::NfoRating>,

    pub posters: Vec<String>,
    pub season_titles: BTreeMap<u32, String>,
    pub season_plots: BTreeMap<u32, String>,
    pub season_posters: BTreeMap<u32, Vec<String>>,
    pub season_banners: BTreeMap<u32, Vec<String>>,
    pub season_thumbs: BTreeMap<u32, Vec<String>>,
    pub banners: Vec<String>,
    pub cleararts: Vec<String>,
    pub clearlogos: Vec<String>,
    pub discarts: Vec<String>,
    pub thumbs: Vec<String>,
    pub keyarts: Vec<String>,
    pub logos: Vec<String>,
    pub characterarts: Vec<String>,
    pub squarearts: Vec<String>,
    pub fanarts: Vec<String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub countries: Vec<String>,
    pub tags: Vec<String>,
    pub directors: Vec<p::NfoPerson>,
    pub credits: Vec<p::NfoPerson>,
    pub crew: Vec<p::NfoPerson>,
    pub actors: Vec<p::NfoPerson>,

    /// Episode groups: active group id + name, and per-group (season, episode).
    pub episode_group_active: Option<String>,
    pub episode_groups: Vec<EpisodeNumber>,

    pub trailer: String,
    pub lastplayed: Option<DateTime<Utc>>,
    pub code: String,
    pub dateadded: Option<DateTime<Utc>>,
    pub episodeguide: String,
    pub enddate: String,

    pub unsupported_elements: Vec<String>,
    pub valid: bool,
}

/// Parse TV show NFO XML content (`<tvshow>`).
pub fn parse_nfo_content(content: &str) -> TvShowNfo {
    let doc = dom::parse(content);
    let Some(root) = doc.root else {
        return TvShowNfo::default();
    };
    if root.name != "tvshow" {
        return TvShowNfo::default();
    }

    let mut nfo = TvShowNfo::default();
    nfo.year = -1;

    if let Some(el) = root.single_child("title") {
        nfo.title = el.own_text();
    }
    if let Some(el) = root.single_child("originaltitle") {
        nfo.original_title = el.own_text();
    }
    if let Some(el) = root.single_child("english_title") {
        nfo.english_title = el.own_text();
    }
    if let Some(el) = root.single_child("sorttitle") {
        nfo.sort_title = el.own_text();
    }
    if let Some(el) = root.single_child("showtitle") {
        nfo.show_title = el.own_text();
    }
    if let Some(el) = root.single_child("year") {
        nfo.year = p::parse_int(&el.own_text()).unwrap_or(-1) as i32;
    }
    if let Some(el) = root.single_child("top250") {
        nfo.top250 = p::parse_int(&el.own_text()).unwrap_or(0);
    }
    if let Some(el) = root.single_child("plot") {
        nfo.plot = el.whole_text();
    }
    if let Some(el) = root.single_child("outline") {
        nfo.outline = el.whole_text();
    }
    if let Some(el) = root.single_child("tagline") {
        nfo.tagline = el.whole_text();
    }
    if let Some(el) = root.single_child("runtime") {
        nfo.runtime = p::parse_int(&el.own_text()).unwrap_or(0);
    }
    if let Some(el) = root.single_child("status") {
        nfo.status = parse_aired_status(&el.own_text());
    }
    // certification | mpaa
    let cert = root
        .single_child("certification")
        .filter(|e| !e.own_text().is_empty())
        .or_else(|| root.single_child("mpaa"));
    if let Some(el) = cert {
        nfo.certification = el.own_text();
    }
    // premiered | aired
    for tag in ["premiered", "aired"] {
        if nfo.release_date.is_some() {
            break;
        }
        if let Some(el) = root.single_child(tag) {
            if let Some(d) = p::parse_date(&el.own_text()) {
                nfo.release_date = Some(d);
            }
        }
    }
    // watched (+ playcount only when watched tag present, per Java)
    if let Some(el) = root.single_child("watched") {
        nfo.watched = el.own_text().eq_ignore_ascii_case("true");
        if let Some(pc) = root.single_child("playcount") {
            nfo.playcount = p::parse_int(&pc.own_text()).unwrap_or(0);
        }
    }
    if let Some(el) = root.single_child("user_note") {
        nfo.user_note = el.whole_text();
    }
    if let Some(el) = root.single_child("tmm_locked") {
        nfo.tmm_locked = el.own_text().eq_ignore_ascii_case("true");
    }
    if let Some(el) = root.single_child("trailer") {
        nfo.trailer = el.own_text();
    }
    if let Some(el) = root.single_child("lastplayed") {
        nfo.lastplayed = p::parse_date(&el.own_text());
    }
    if let Some(el) = root.single_child("code") {
        nfo.code = el.own_text();
    }
    if let Some(el) = root.single_child("dateadded") {
        nfo.dateadded = p::parse_date(&el.own_text());
    }
    if let Some(el) = root.single_child("episodeguide") {
        if el.has_children() {
            nfo.episodeguide = el
                .children()
                .iter()
                .map(|c| format!("<{}/>", c.name))
                .collect::<Vec<_>>()
                .join(" ");
        } else {
            nfo.episodeguide = el.own_text();
        }
    }
    if let Some(el) = root.single_child("enddate") {
        nfo.enddate = el.own_text();
    }

    nfo.ratings = p::parse_ratings(&root);

    // ids
    if let Some(el) = root.single_child("id") {
        if let Some(n) = p::parse_int(&el.own_text()) {
            nfo.ids.insert("tvdb".into(), n.to_string());
        }
    }
    for el in root.child_elements("uniqueid") {
        let key = el.attr("type");
        let value = el.own_text();
        if !key.is_empty() && !value.is_empty() {
            if key == "unknown" && !nfo.ids.contains_key("tvdb") {
                if let Some(n) = p::parse_int(&value) {
                    nfo.ids.insert("tvdb".into(), n.to_string());
                }
            } else {
                nfo.ids.insert(key, value);
            }
        }
    }
    for tag in ["imdb", "imdbid"] {
        if let Some(el) = root.single_child(tag) {
            let v = el.own_text();
            if p::is_valid_imdb_id(&v) {
                nfo.ids.insert("imdb".into(), v);
            }
        }
    }
    if let Some(el) = root.single_child("tmdbId") {
        if let Some(n) = p::parse_int(&el.own_text()) {
            nfo.ids.insert("tmdb".into(), n.to_string());
        }
    }
    if let Some(ids_el) = root.single_child("ids") {
        for entry in ids_el.child_elements("entry") {
            let key = entry.single_child("key").map(|e| e.own_text());
            let value = entry.single_child("value").map(|e| e.own_text());
            if let (Some(k), Some(v)) = (key, value) {
                if !k.is_empty() && !v.is_empty() {
                    nfo.ids.insert(k, v);
                }
            }
        }
        for entry in ids_el.children() {
            if entry.name == "entry" {
                continue;
            }
            if !entry.own_text().is_empty() {
                nfo.ids.insert(entry.name.clone(), entry.own_text());
            }
        }
    }

    // thumbs → posters / banners / ... / season artwork
    for el in root.child_elements("thumb") {
        let url = el.own_text();
        if url.is_empty() || !p::is_url(&url) {
            continue;
        }
        let aspect = el.attr("aspect");
        let t = el.attr("type");
        let season_attr = el.attr("season");

        // season artwork: <thumb aspect="poster" type="season" season="1">
        if t == "season" {
            if let Some(n) = season_attr.parse::<u32>().ok() {
                match aspect.as_str() {
                    "poster" => nfo
                        .season_posters
                        .entry(n)
                        .or_default()
                        .push(url.clone()),
                    "banner" => nfo
                        .season_banners
                        .entry(n)
                        .or_default()
                        .push(url.clone()),
                    "thumb" => nfo
                        .season_thumbs
                        .entry(n)
                        .or_default()
                        .push(url.clone()),
                    _ => {}
                }
            }
            continue;
        }

        if !aspect.is_empty() {
            match aspect.as_str() {
                "poster" => {
                    if !nfo.posters.contains(&url) {
                        nfo.posters.push(url);
                    }
                }
                "banner" => nfo.banners.push(url),
                "clearart" => nfo.cleararts.push(url),
                "clearlogo" => nfo.clearlogos.push(url),
                "discart" => nfo.discarts.push(url),
                "landscape" => nfo.thumbs.push(url),
                "keyart" => nfo.keyarts.push(url),
                "characterart" => nfo.characterarts.push(url),
                "logo" => nfo.logos.push(url),
                "squareart" => nfo.squarearts.push(url),
                _ => {}
            }
        } else {
            // no aspect attribute → poster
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

    // namedseason / seasonplot
    for el in root.child_elements("namedseason") {
        if let Some(n) = el.attr("number").parse::<u32>().ok() {
            if !el.own_text().is_empty() {
                nfo.season_titles.insert(n, el.own_text());
            }
        }
    }
    for el in root.child_elements("seasonplot") {
        if let Some(n) = el.attr("number").parse::<u32>().ok() {
            if !el.whole_text().is_empty() {
                nfo.season_plots.insert(n, el.whole_text());
            }
        }
    }

    // genres
    let genre_els: Vec<&Element> = if let Some(genres_el) = root.single_child("genres") {
        genres_el.child_elements("genre")
    } else {
        root.child_elements("genre")
    };
    for genre in genre_els {
        if genre.own_text().is_empty() {
            continue;
        }
        for sp in genre.own_text().split('/') {
            if !sp.trim().is_empty() {
                nfo.genres.push(sp.trim().to_string());
            }
        }
    }

    // studios
    let studios = root.child_elements("studio");
    if studios.len() == 1 {
        nfo.studios = p::split_comma_or_slash(&studios[0].own_text());
    } else {
        for el in studios {
            if !el.own_text().is_empty() {
                nfo.studios.push(el.own_text());
            }
        }
    }
    // countries
    let countries = root.child_elements("country");
    if countries.len() == 1 {
        nfo.countries = p::split_comma_or_slash(&countries[0].own_text());
    } else {
        for el in countries {
            if !el.own_text().is_empty() {
                nfo.countries.push(el.own_text());
            }
        }
    }

    // tags
    for el in root.child_elements("tag") {
        if !el.own_text().is_empty() {
            nfo.tags.push(el.own_text());
        }
    }

    // people
    p::parse_person_list_into(&root, "credits", &mut nfo.credits);
    p::parse_person_list_into(&root, "director", &mut nfo.directors);
    for el in root.child_elements("crew") {
        if let Some(member) = p::parse_crew_member(el) {
            nfo.crew.push(member);
        }
    }
    for el in root.child_elements("actor") {
        if let Some(actor) = p::parse_actor(el) {
            nfo.actors.push(actor);
        }
    }

    // episode groups
    if let Some(eg_el) = root.single_child("episode_groups") {
        for group in eg_el.children() {
            let id = group.attr("id");
            let name = group.attr("name");
            if id.is_empty() {
                continue;
            }
            let season = group.attr("season").parse::<i32>().unwrap_or(-1);
            let episode = group.attr("episode").parse::<i32>().unwrap_or(-1);
            if season > 0 || episode > 0 {
                nfo.episode_groups.push(EpisodeNumber {
                    group: if name.is_empty() { id.clone() } else { name },
                    season,
                    episode,
                });
            }
            if group.attr("active").eq_ignore_ascii_case("true") {
                nfo.episode_group_active = Some(id);
            }
        }
    }

    // unsupported elements
    const IGNORE: &[&str] = &["epbookmark", "resume"];
    const SUPPORTED: &[&str] = &[
        "title", "originaltitle", "english_title", "sorttitle", "showtitle",
        "rating", "userrating", "ratings", "votes", "year", "top250", "plot",
        "outline", "tagline", "runtime", "status", "thumb", "fanart",
        "namedseason", "seasonplot", "certification", "mpaa", "id", "imdb",
        "imdbid", "tmdbid", "ids", "uniqueid", "premiered", "aired",
        "watched", "playcount", "genres", "genre", "studio", "country",
        "credits", "director", "crew", "actor", "trailer", "lastplayed",
        "code", "dateadded", "episodeguide", "enddate", "user_note",
        "episode_groups", "tmm_locked", "lockdata", "tag", "season",
    ];
    for el in root.children() {
        let name = el.name.to_lowercase();
        if !IGNORE.contains(&name.as_str()) && !SUPPORTED.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            nfo.unsupported_elements.push(el.to_xml());
        }
    }

    nfo.valid = !nfo.title.trim().is_empty();
    nfo
}

/// Parse a TV show NFO from a file.
pub fn parse_nfo_file(path: &Path) -> std::io::Result<TvShowNfo> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_nfo_content(&content))
}

fn parse_aired_status(s: &str) -> AiredStatus {
    match s.to_lowercase().as_str() {
        "continuing" => AiredStatus::Continuing,
        "ended" => AiredStatus::Ended,
        "cancelled" => AiredStatus::Cancelled,
        "returning" => AiredStatus::Returning,
        "planned" => AiredStatus::Planned,
        _ => AiredStatus::Unknown,
    }
}

impl TvShowNfo {
    /// Map the parsed NFO onto a core `TvShow`, storing every parsed field.
    pub fn to_core_tvshow(&self) -> TvShow {
        let mut show = TvShow::new();
        show.title = self.title.clone();
        if !self.original_title.is_empty() {
            show.original_title = Some(self.original_title.clone());
        }
        if !self.english_title.is_empty() {
            show.english_title = Some(self.english_title.clone());
        }
        show.sort_title = self.sort_title.clone();
        if !self.show_title.is_empty() {
            show.show_title = Some(self.show_title.clone());
        }
        if self.year > -1 {
            show.year = Some(self.year as i32);
        }
        show.top250 = self.top250 as i32;
        show.plot = (!self.plot.is_empty()).then(|| self.plot.clone());
        show.outline = (!self.outline.is_empty()).then(|| self.outline.clone());
        show.tagline = (!self.tagline.is_empty()).then(|| self.tagline.clone());
        if self.runtime > 0 {
            show.runtime = Some(self.runtime as u32);
        }
        if !self.certification.is_empty() {
            show.mpaa = Some(self.certification.clone());
        }
        show.release_date = self.release_date;
        if self.status != AiredStatus::Unknown {
            show.status = Some(self.status.clone());
        }
        show.watched = self.watched;
        show.play_count = self.playcount.max(0) as u32;
        show.last_played = self.lastplayed;
        if self.dateadded.is_some() {
            show.date_added = self.dateadded.unwrap();
        }
        if !self.user_note.is_empty() {
            show.note = Some(self.user_note.clone());
        }
        show.locked = self.tmm_locked;
        if !self.episodeguide.is_empty() {
            show.episode_guide = Some(self.episodeguide.clone());
        }
        if !self.enddate.is_empty() {
            show.end_date = Some(self.enddate.clone());
        }
        // episode groups (active group + all numbered groups)
        show.episode_group = self.episode_group_active.clone();
        show.episode_groups = self.episode_groups.clone();
        if !self.trailer.is_empty() {
            if let Some(url) = p::normalize_trailer_show(&self.trailer) {
                show.trailers.push(tmm_core::movie::Trailer {
                    url,
                    name: Some("fromNFO".into()),
                    provider: Some("from NFO".into()),
                    quality: Some("unknown".into()),
                    in_nfo: true,
                });
            }
        }

        // ids
        let mut ids = MediaIds::default();
        for (k, v) in &self.ids {
            let v = v.trim();
            match k.as_str() {
                "imdb" | "imdbid" => ids.imdb_id = Some(v.to_string()),
                "tmdb" => {
                    if let Some(n) = v.parse::<i64>().ok() {
                        ids.tmdb_id = Some(n);
                    }
                }
                "tvdb" => {
                    if let Some(n) = v.parse::<i64>().ok() {
                        ids.tvdb_id = Some(n);
                    }
                }
                _ => {
                    ids.extra.insert(k.clone(), v.to_string());
                }
            }
        }
        show.ids = ids;

        // ratings
        for (source, r) in &self.ratings {
            show.ratings.push(tmm_core::movie::Rating {
                source: source.clone(),
                value: r.rating,
                votes: (r.votes.max(0) as u32).try_into().ok(),
                user: source == "user",
                max_value: r.max_value,
            });
        }
        if let Some(r) = show.ratings.first().cloned() {
            show.rating = Some(r);
        }

        // genres / countries / studio / tags
        show.genres = self.genres.clone();
        show.countries = self.countries.clone();
        if !self.studios.is_empty() {
            show.studio = Some(self.studios.join(" / "));
        }
        show.tags = self.tags.clone();

        // people
        for actor in &self.actors {
            let mut person: Person = person_from_nfo(actor);
            if actor.guest_star {
                person.person_type = PersonType::Guest;
            }
            show.actors.push(person);
        }
        if !self.crew.is_empty() {
            for member in &self.crew {
                let mut person: Person = person_from_nfo(member);
                person.person_type = tmm_core::movie::PersonType::Crew;
                person.role = Some(member.type_.clone());
                show.crew.push(person);
            }
        } else {
            for director in &self.directors {
                let mut person: Person = person_from_nfo(director);
                person.person_type = PersonType::Director;
                if person.role.is_none() {
                    person.role = Some("Director".into());
                }
                show.crew.push(person);
            }
            for writer in &self.credits {
                let mut person: Person = person_from_nfo(writer);
                person.person_type = PersonType::Writer;
                if person.role.is_none() {
                    person.role = Some("Writer".into());
                }
                show.crew.push(person);
            }
        }

        // artwork
        for url in &self.posters {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Poster, url: url.clone() });
        }
        for url in &self.banners {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Banner, url: url.clone() });
        }
        for url in &self.cleararts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Clearart, url: url.clone() });
        }
        for url in &self.clearlogos {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Clearlogo, url: url.clone() });
        }
        for url in &self.discarts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Disc, url: url.clone() });
        }
        for url in &self.thumbs {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Thumb, url: url.clone() });
        }
        for url in &self.keyarts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Keyart, url: url.clone() });
        }
        for url in &self.logos {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Logo, url: url.clone() });
        }
        for url in &self.characterarts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Characterart, url: url.clone() });
        }
        for url in &self.squarearts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Squareart, url: url.clone() });
        }
        for url in &self.fanarts {
            show.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Fanart, url: url.clone() });
        }

        // seasons from namedseason / seasonplot / season artwork
        let mut season_numbers: std::collections::BTreeSet<u32> = self
            .season_titles
            .keys()
            .chain(self.season_plots.keys())
            .chain(self.season_posters.keys())
            .chain(self.season_banners.keys())
            .chain(self.season_thumbs.keys())
            .copied()
            .collect();
        if season_numbers.is_empty() {
            season_numbers = show
                .episodes
                .iter()
                .map(|e| e.season_number)
                .collect();
        }
        for n in season_numbers {
            let mut season = Season::new(n);
            if let Some(t) = self.season_titles.get(&n) {
                season.title = Some(t.clone());
            }
            if let Some(p) = self.season_plots.get(&n) {
                season.plot = Some(p.clone());
            }
            if let Some(list) = self.season_posters.get(&n) {
                if let Some(first) = list.first() {
                    season.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Poster, url: first.clone() });
                }
            }
            if let Some(list) = self.season_banners.get(&n) {
                if let Some(first) = list.first() {
                    season.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Banner, url: first.clone() });
                }
            }
            if let Some(list) = self.season_thumbs.get(&n) {
                if let Some(first) = list.first() {
                    season.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Thumb, url: first.clone() });
                }
            }
            if let Some(existing) = show.seasons.iter_mut().find(|s| s.season_number == n) {
                if existing.title.is_none() {
                    existing.title = season.title;
                }
                if existing.plot.is_none() {
                    existing.plot = season.plot;
                }
                existing.artwork.extend(season.artwork);
            } else {
                show.seasons.push(season);
            }
        }

        show
    }
}

fn person_from_nfo(p: &p::NfoPerson) -> Person {
    let mut person = Person::new(p.name.clone());
    person.role = (!p.role.is_empty()).then(|| p.role.clone());
    person.thumb_url = (!p.thumb.is_empty()).then(|| p.thumb.clone());
    person.profile_url = (!p.profile.is_empty()).then(|| p.profile.clone());
    person.tmdb_id = p.tmdb_id.trim().parse::<i64>().ok().filter(|n| *n > 0);
    person.imdb_id = (!p.imdb_id.is_empty()).then(|| p.imdb_id.clone());
    person.tvdb_id = p.tvdb_id.trim().parse::<i64>().ok().filter(|n| *n > 0);
    person
}
