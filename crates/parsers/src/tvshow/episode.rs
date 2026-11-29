//! TV show *episode* NFO parser (Kodi `<episodedetails>` and NextPVR `<recording>`).
//!
//! Port of `org.tinymediamanager.core.tvshow.connector.TvShowEpisodeNfoParser`.
//! A single NFO file may contain several `<episodedetails>` blocks.

use std::path::Path;

use chrono::{DateTime, Utc};
use tmm_core::movie::{MediaIds, Rating};
use tmm_core::tvshow::{Episode, EpisodeNumber, Person, PersonType};

use crate::common::dom::{self, Element};
use crate::common::parsing as p;

/// Parsed episode NFO (Kodi `<episodedetails>` or NextPVR `<recording>`).
#[derive(Debug, Default, Clone)]
pub struct EpisodeNfoItem {
    pub title: String,
    pub original_title: String,
    pub english_title: String,
    pub show_title: String,
    pub season: i32,
    pub episode: i32,
    pub display_season: i32,
    pub display_episode: i32,
    pub plot: String,
    pub outline: String,
    pub tagline: String,
    pub runtime: i64,
    pub certification: String,
    pub release_date: Option<DateTime<Utc>>,
    pub watched: bool,
    pub playcount: i64,
    pub source: String,
    pub edition: String,
    pub user_note: String,
    pub original_filename: String,

    pub ids: std::collections::BTreeMap<String, String>,
    pub ratings: std::collections::BTreeMap<String, p::NfoRating>,

    pub thumbs: Vec<String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub tags: Vec<String>,
    pub actors: Vec<p::NfoPerson>,
    pub directors: Vec<p::NfoPerson>,
    pub credits: Vec<p::NfoPerson>,
    pub crew: Vec<p::NfoPerson>,

    pub episode_numbers: Vec<EpisodeNumber>,

    pub year: i32,
    pub top250: i64,
    pub trailer: String,
    pub epbookmark: String,
    pub lastplayed: Option<DateTime<Utc>>,
    pub code: String,
    pub dateadded: Option<DateTime<Utc>>,
    pub episodenumberend: String,

    pub fileinfo_video_codecs: Vec<String>,
    pub fileinfo_audio_codecs: Vec<String>,
    pub fileinfo_subtitle_langs: Vec<String>,

    pub unsupported_elements: Vec<String>,
}

/// A parsed episode NFO file (one or more episodes).
#[derive(Debug, Default, Clone)]
pub struct EpisodeNfo {
    pub episodes: Vec<EpisodeNfoItem>,
}

/// Parse episode NFO XML content (Kodi `<episodedetails>` or NextPVR `<recording>`).
pub fn parse_nfo_content(content: &str) -> EpisodeNfo {
    let doc = dom::parse(content);
    let Some(root) = doc.root else {
        return EpisodeNfo::default();
    };

    match root.name.as_str() {
        "episodedetails" => EpisodeNfo {
            episodes: vec![parse_kodi_episode(&root)],
        },
        "recording" => EpisodeNfo {
            episodes: vec![parse_nextpvr_episode(&root)],
        },
        // Some files wrap several episodes in another root element.
        _ => EpisodeNfo {
            episodes: root
                .child_elements("episodedetails")
                .iter()
                .map(|e| parse_kodi_episode(e))
                .collect(),
        },
    }
}

/// Parse an episode NFO from a file.
pub fn parse_nfo_file(path: &Path) -> std::io::Result<EpisodeNfo> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_nfo_content(&content))
}

/// `isValidNfo()`: first episode has a title; if >1 episode, episode# mandatory.
impl EpisodeNfo {
    pub fn valid(&self) -> bool {
        if self.episodes.is_empty() {
            return false;
        }
        if self.episodes[0].title.trim().is_empty() {
            return false;
        }
        if self.episodes.len() > 1 && self.episodes[0].episode < 0 {
            return false;
        }
        true
    }

    /// Map the first parsed episode onto a core `Episode`.
    pub fn to_core_episode(&self) -> Option<Episode> {
        let e = self.episodes.first()?;
        Some(to_core_episode(e))
    }

    /// Map all parsed episodes onto core `Episode`s.
    pub fn to_core_episodes(&self) -> Vec<Episode> {
        self.episodes.iter().map(to_core_episode).collect()
    }
}

fn parse_kodi_episode(root: &Element) -> EpisodeNfoItem {
    let mut nfo = EpisodeNfoItem::default();
    nfo.season = -1;
    nfo.episode = -1;
    nfo.display_season = -1;
    nfo.display_episode = -1;

    if let Some(el) = root.single_child("title") {
        nfo.title = el.own_text();
    }
    if let Some(el) = root.single_child("originaltitle") {
        nfo.original_title = el.own_text();
    }
    if let Some(el) = root.single_child("english_title") {
        nfo.english_title = el.own_text();
    }
    if let Some(el) = root.single_child("showtitle") {
        nfo.show_title = el.own_text();
    }
    if let Some(el) = root.single_child("season") {
        nfo.season = el.own_text().parse().unwrap_or(-1);
    }
    if let Some(el) = root.single_child("episode") {
        nfo.episode = el.own_text().parse().unwrap_or(-1);
    }
    if let Some(el) = root.single_child("displayseason") {
        nfo.display_season = el.own_text().parse().unwrap_or(-1);
    }
    if let Some(el) = root.single_child("displayepisode") {
        nfo.display_episode = el.own_text().parse().unwrap_or(-1);
    }
    if let Some(el) = root.single_child("year") {
        nfo.year = p::parse_int(&el.own_text()).unwrap_or(0) as i32;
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
    let cert = root
        .single_child("certification")
        .filter(|e| !e.own_text().is_empty())
        .or_else(|| root.single_child("mpaa"));
    if let Some(el) = cert {
        nfo.certification = el.own_text();
    }
    // aired | premiered
    for tag in ["aired", "premiered"] {
        if nfo.release_date.is_some() {
            break;
        }
        if let Some(el) = root.single_child(tag) {
            if let Some(d) = p::parse_date(&el.own_text()) {
                nfo.release_date = Some(d);
            }
        }
    }
    // watched + playcount
    if let Some(el) = root.single_child("watched") {
        nfo.watched = el.own_text().eq_ignore_ascii_case("true");
    }
    if let Some(el) = root.single_child("playcount") {
        nfo.playcount = p::parse_int(&el.own_text()).unwrap_or(0);
        if nfo.playcount > 0 {
            nfo.watched = true;
        }
    }
    if let Some(el) = root.single_child("source") {
        nfo.source = el.own_text();
    }
    if let Some(el) = root.single_child("edition") {
        if !el.own_text().is_empty() {
            nfo.edition = el.own_text();
        }
    }
    if let Some(el) = root.single_child("original_filename") {
        nfo.original_filename = el.own_text();
    }
    if let Some(el) = root.single_child("user_note") {
        nfo.user_note = el.whole_text();
    }
    if let Some(el) = root.single_child("trailer") {
        nfo.trailer = el.own_text();
    }
    if let Some(el) = root.single_child("epbookmark") {
        nfo.epbookmark = el.own_text();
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
    if let Some(el) = root.single_child("episodenumberend") {
        nfo.episodenumberend = el.own_text();
    }

    nfo.ratings = p::parse_ratings(root);

    // ids
    if let Some(el) = root.single_child("id") {
        if let Some(n) = p::parse_int(&el.own_text()) {
            nfo.ids.insert("tvdb".into(), n.to_string());
        }
    }
    if let Some(el) = root.single_child("uniqueid") {
        if !nfo.ids.contains_key("tvdb") {
            if let Some(n) = p::parse_int(&el.own_text()) {
                nfo.ids.insert("tvdb".into(), n.to_string());
            }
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
    if let Some(el) = root.single_child("imdb") {
        let v = el.own_text();
        if p::is_valid_imdb_id(&v) {
            nfo.ids.insert("imdb".into(), v);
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

    // thumbs (single)
    if let Some(el) = root.single_child("thumb") {
        let url = el.own_text();
        if p::is_url(&url) {
            nfo.thumbs.push(url);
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
        for sp in genre.own_text().split(['/', '&']) {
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

    // tags
    for el in root.child_elements("tag") {
        if !el.own_text().is_empty() {
            nfo.tags.push(el.own_text());
        }
    }

    // people
    p::parse_person_list_into(root, "credits", &mut nfo.credits);
    p::parse_person_list_into(root, "director", &mut nfo.directors);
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

    // fileinfo
    if let Some(fileinfo) = root.single_child("fileinfo") {
        if let Some(streamdetails) = fileinfo.single_child("streamdetails") {
            for child in streamdetails.children() {
                match child.name.to_lowercase().as_str() {
                    "video" => {
                        if let Some(codec) = child.single_child("codec") {
                            nfo.fileinfo_video_codecs.push(codec.own_text());
                        }
                    }
                    "audio" => {
                        if let Some(codec) = child.single_child("codec") {
                            nfo.fileinfo_audio_codecs.push(codec.own_text());
                        }
                    }
                    "subtitle" => {
                        if let Some(lang) = child.single_child("language") {
                            nfo.fileinfo_subtitle_langs.push(lang.own_text());
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // episode groups
    if let Some(eg_el) = root.single_child("episode_groups") {
        for group in eg_el.children() {
            let id = group.attr("id");
            if id.is_empty() {
                continue;
            }
            let season = group.attr("season").parse::<i32>().unwrap_or(-1);
            let episode = group.attr("episode").parse::<i32>().unwrap_or(-1);
            if season > 0 || episode > 0 {
                nfo.episode_numbers.push(EpisodeNumber {
                    group: id,
                    season,
                    episode,
                });
            }
        }
    }

    const IGNORE: &[&str] = &["set", "status"];
    const SUPPORTED: &[&str] = &[
        "title", "originaltitle", "english_title", "showtitle", "season",
        "episode", "displayseason", "displayepisode", "rating", "userrating",
        "ratings", "votes", "year", "top250", "plot", "outline", "tagline",
        "runtime", "thumb", "certification", "mpaa", "id", "imdb", "tmdbid",
        "ids", "uniqueid", "aired", "premiered", "watched", "playcount",
        "genres", "genre", "studio", "credits", "director", "crew", "tag",
        "actor", "fileinfo", "source", "edition", "trailer", "epbookmark",
        "lastplayed", "code", "episodenumberend", "dateadded",
        "original_filename", "user_note", "episode_groups", "lockdata",
    ];
    for el in root.children() {
        let name = el.name.to_lowercase();
        if !IGNORE.contains(&name.as_str()) && !SUPPORTED.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            nfo.unsupported_elements.push(el.to_xml());
        }
    }

    nfo
}

fn parse_nextpvr_episode(root: &Element) -> EpisodeNfoItem {
    let mut nfo = EpisodeNfoItem::default();
    nfo.season = -1;
    nfo.episode = -1;
    nfo.display_season = -1;
    nfo.display_episode = -1;

    // title comes in the subtitle tag for nextpvr
    if let Some(el) = root.single_child("subtitle") {
        nfo.title = el.own_text();
    }
    if let Some(el) = root.single_child("description") {
        nfo.plot = el.whole_text();
    }
    // certification in rating tag
    if let Some(el) = root.single_child("rating") {
        nfo.certification = el.own_text();
    }
    // original_air_date
    if let Some(el) = root.single_child("original_air_date") {
        nfo.release_date = p::parse_date(&el.own_text());
    }

    // genres
    let genre_els: Vec<&Element> = if let Some(genres_el) = root.single_child("genres") {
        genres_el.child_elements("genre")
    } else {
        root.child_elements("genre")
    };
    for genre in genre_els {
        if !genre.own_text().is_empty() {
            nfo.genres.push(genre.own_text().trim().to_string());
        }
    }

    // fix the case where the title is in the description
    if nfo.title.trim().is_empty() && !nfo.plot.trim().is_empty() {
        nfo.title = nfo.plot.clone();
    }

    nfo
}

fn to_core_episode(e: &EpisodeNfoItem) -> Episode {
    let mut ep = Episode::default();
    ep.title = e.title.clone();
    ep.season_number = e.season.max(0) as u32;
    ep.episode_number = e.episode.max(0) as u32;
    ep.display_season = (e.display_season > 0).then_some(e.display_season as u32);
    ep.display_episode = (e.display_episode > 0).then_some(e.display_episode as u32);
    ep.original_title = (!e.original_title.is_empty()).then(|| e.original_title.clone());
    ep.english_title = (!e.english_title.is_empty()).then(|| e.english_title.clone());
    ep.show_title = (!e.show_title.is_empty()).then(|| e.show_title.clone());
    ep.plot = (!e.plot.is_empty()).then(|| e.plot.clone());
    ep.outline = (!e.outline.is_empty()).then(|| e.outline.clone());
    ep.tagline = (!e.tagline.is_empty()).then(|| e.tagline.clone());
    if e.runtime > 0 {
        ep.runtime = Some(e.runtime as u32);
    }
    if !e.certification.is_empty() {
        ep.mpaa = Some(e.certification.clone());
    }
    ep.release_date = e.release_date;
    ep.watched = e.watched;
    ep.play_count = e.playcount.max(0) as u32;
    ep.last_played = e.lastplayed;
    if e.dateadded.is_some() {
        ep.date_added = e.dateadded;
    }
    if !e.source.is_empty() {
        ep.source = Some(e.source.clone());
    }
    if !e.edition.is_empty() {
        ep.edition = Some(e.edition.clone());
    }
    if !e.original_filename.is_empty() {
        ep.original_filename = Some(e.original_filename.clone());
    }
    if !e.user_note.is_empty() {
        ep.note = Some(e.user_note.clone());
    }
    if !e.trailer.is_empty() {
        if let Some(url) = p::normalize_trailer_show(&e.trailer) {
            ep.trailer = Some(url);
        }
    }
    ep.top250 = e.top250 as i32;
    ep.year = e.year;
    ep.tags = e.tags.clone();
    if !e.studios.is_empty() {
        ep.studio = Some(e.studios.join(" / "));
    }

    // episode numbers
    if !e.episode_numbers.is_empty() {
        ep.episode_numbers = e.episode_numbers.clone();
    } else {
        ep.episode_numbers = vec![
            EpisodeNumber { group: "aired".into(), season: e.season, episode: e.episode },
            EpisodeNumber {
                group: "display".into(),
                season: e.display_season,
                episode: e.display_episode,
            },
        ];
    }

    // ratings
    for (source, r) in &e.ratings {
        ep.ratings.push(Rating {
            source: source.clone(),
            value: r.rating,
            votes: (r.votes.max(0) as u32).try_into().ok(),
            user: source == "user",
            max_value: r.max_value,
        });
    }
    if let Some(r) = ep.ratings.first().cloned() {
        ep.rating = Some(r);
    }

    // people
    for actor in &e.actors {
        let mut person: Person = person_from_nfo(actor);
        if actor.guest_star {
            person.person_type = PersonType::Guest;
        }
        ep.guest_stars.push(person);
    }
    if !e.crew.is_empty() {
        for member in &e.crew {
            let mut person: Person = person_from_nfo(member);
            person.person_type = PersonType::Crew;
            person.role = Some(member.type_.clone());
            ep.crew.push(person);
        }
    } else {
        for director in &e.directors {
            let mut person: Person = person_from_nfo(director);
            person.person_type = PersonType::Director;
            if person.role.is_none() {
                person.role = Some("Director".into());
            }
            ep.directors.push(person);
        }
        for writer in &e.credits {
            let mut person: Person = person_from_nfo(writer);
            person.person_type = PersonType::Writer;
            if person.role.is_none() {
                person.role = Some("Writer".into());
            }
            ep.writers.push(person);
        }
    }

    // artwork
    for url in &e.thumbs {
        ep.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Thumb, url: url.clone() });
    }

    // trailer (also as a Trailer entry)
    if !e.trailer.is_empty() {
        if let Some(url) = p::normalize_trailer_show(&e.trailer) {
            ep.trailer = Some(url);
        }
    }

    // ids
    let mut ids = MediaIds::default();
    for (k, v) in &e.ids {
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
    ep.ids = ids;

    ep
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
