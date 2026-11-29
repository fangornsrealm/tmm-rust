//! Full-fidelity movie NFO parser.
//!
//! Port of `org.tinymediamanager.core.movie.connector.MovieNfoParser` —
//! parses the Kodi/XBMC `<movie>` NFO and the NextPVR `<recording>` NFO the
//! same way the Java code does, and stores *every* parsed field in the core
//! `tmm_core::movie::Movie` entity.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use tmm_core::movie::{
    Artwork, ArtworkKind, MediaIds, Movie, Person, PersonType, Rating, Trailer,
};

use crate::common::dom::{self, Element};
use crate::common::parsing as p;

/// Parsed movie NFO (Kodi or NextPVR style).
#[derive(Debug, Default, Clone)]
pub struct MovieNfo {
    pub title: String,
    pub originaltitle: String,
    pub sorttitle: String,
    pub year: i32,
    pub top250: i64,
    pub plot: String,
    pub outline: String,
    pub tagline: String,
    pub runtime: i64,
    pub certification: String,
    pub release_date: Option<DateTime<Utc>>,
    pub watched: bool,
    pub playcount: i64,
    pub languages: String,
    pub source: String,
    pub edition: String,
    pub original_filename: String,
    pub user_note: String,
    pub english_title: String,
    pub tmm_locked: bool,

    pub ids: BTreeMap<String, String>,
    pub ratings: BTreeMap<String, p::NfoRating>,

    pub sets: Vec<p::NfoSet>,
    pub posters: Vec<String>,
    pub banners: Vec<String>,
    pub cleararts: Vec<String>,
    pub clearlogos: Vec<String>,
    pub discarts: Vec<String>,
    pub thumbs: Vec<String>,
    pub keyarts: Vec<String>,
    pub logos: Vec<String>,
    pub squarearts: Vec<String>,
    pub fanarts: Vec<String>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub studios: Vec<String>,
    pub tags: Vec<String>,
    pub actors: Vec<p::NfoPerson>,
    pub producers: Vec<p::NfoPerson>,
    pub directors: Vec<p::NfoPerson>,
    pub credits: Vec<p::NfoPerson>,
    pub crew: Vec<p::NfoPerson>,
    pub showlinks: Vec<String>,
    pub trailers: Vec<String>,

    /// XBMC-related tags parsed but not used internally.
    pub fileinfo_video_codecs: Vec<String>,
    pub fileinfo_audio_codecs: Vec<String>,
    pub fileinfo_subtitle_langs: Vec<String>,
    pub epbookmark: String,
    pub lastplayed: Option<DateTime<Utc>>,
    pub status: String,
    pub code: String,
    pub dateadded: Option<DateTime<Utc>>,

    pub unsupported_elements: Vec<String>,
    /// Whether the NFO was valid (non-blank title, Java `isValidNfo`).
    pub valid: bool,
}

/// Parse movie NFO XML content (Kodi `<movie>` or NextPVR `<recording>`).
pub fn parse_nfo_content(content: &str) -> MovieNfo {
    let doc = dom::parse(content);
    let root = match doc.root {
        Some(r) => r,
        None => return MovieNfo::default(),
    };

    let is_kodi = root.name == "movie";
    if !is_kodi && root.name != "recording" {
        return MovieNfo::default();
    }

    let mut nfo = MovieNfo::default();
    nfo.year = -1;

    parse_common_text(&root, &mut nfo);
    nfo.ratings = p::parse_ratings(&root);

    if is_kodi {
        parse_kodi_fields(&root, &mut nfo);
    } else {
        parse_nextpvr_fields(&root, &mut nfo);
    }

    nfo.valid = !nfo.title.trim().is_empty();
    nfo
}

/// Parse a movie NFO from a file.
pub fn parse_nfo_file(path: &Path) -> std::io::Result<MovieNfo> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_nfo_content(&content))
}

fn parse_common_text(root: &Element, nfo: &mut MovieNfo) {
    if let Some(el) = root.single_child("title") {
        nfo.title = el.own_text();
    }
    if let Some(el) = root.single_child("originaltitle") {
        nfo.originaltitle = el.own_text();
    }
    if let Some(el) = root.single_child("sorttitle") {
        nfo.sorttitle = el.own_text();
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
    if let Some(el) = root.single_child("description") {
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
    // certification or mpaa
    let cert = root
        .single_child("certification")
        .filter(|e| !e.own_text().is_empty())
        .or_else(|| root.single_child("mpaa"));
    if let Some(el) = cert {
        nfo.certification = el.own_text();
    }
    // premiered | aired | releasedate
    for tag in ["premiered", "aired", "releasedate"] {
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
    // language(s)
    if let Some(el) = root.single_child("languages").or_else(|| root.single_child("language")) {
        nfo.languages = el.own_text();
    }
    // source
    if let Some(el) = root.single_child("source") {
        nfo.source = el.own_text();
    }
    // edition
    if let Some(el) = root.single_child("edition") {
        if !el.own_text().is_empty() {
            nfo.edition = el.own_text();
        }
    }
    // original_filename / user_note / english_title / tmm_locked
    if let Some(el) = root.single_child("original_filename") {
        nfo.original_filename = el.own_text();
    }
    if let Some(el) = root.single_child("user_note") {
        nfo.user_note = el.whole_text();
    }
    if let Some(el) = root.single_child("english_title") {
        nfo.english_title = el.own_text();
    }
    if let Some(el) = root.single_child("tmm_locked") {
        nfo.tmm_locked = el.own_text().eq_ignore_ascii_case("true");
    }
    // epbookmark / status / code
    if let Some(el) = root.single_child("epbookmark") {
        nfo.epbookmark = el.own_text();
    }
    if let Some(el) = root.single_child("status") {
        nfo.status = el.own_text();
    }
    if let Some(el) = root.single_child("code") {
        nfo.code = el.own_text();
    }
    // lastplayed / dateadded
    if let Some(el) = root.single_child("lastplayed") {
        nfo.lastplayed = p::parse_date(&el.own_text());
    }
    if let Some(el) = root.single_child("dateadded") {
        nfo.dateadded = p::parse_date(&el.own_text());
    }
}

const KODI_SUPPORTED: &[&str] = &[
    "title", "originaltitle", "sorttitle", "rating", "userrating", "ratings",
    "votes", "criticrating", "sets", "set", "collectionnumber", "year",
    "top250", "plot", "outline", "tagline", "runtime", "thumb", "fanart",
    "certification", "mpaa", "id", "imdb", "imdbid", "tmdbid", "ids",
    "tmdbCollectionId", "uniqueid", "country", "premiered", "aired",
    "releasedate", "watched", "playcount", "genres", "genre", "studio",
    "credits", "director", "crew", "tag", "actor", "producer", "fileinfo",
    "languages", "language", "source", "edition", "trailer", "showlink",
    "epbookmark", "lastplayed", "status", "code", "dateadded",
    "original_filename", "user_note", "english_title", "tmm_locked", "lockdata",
];

fn parse_unsupported(root: &Element, nfo: &mut MovieNfo, supported: &[&str]) {
    for el in root.children() {
        if !supported.iter().any(|s| s.eq_ignore_ascii_case(&el.name)) {
            nfo.unsupported_elements.push(el.to_xml());
        }
    }
}

fn parse_kodi_fields(root: &Element, nfo: &mut MovieNfo) {
    parse_ids_kodi(root, nfo);
    parse_sets(root, nfo);
    parse_thumbs(root, nfo);
    parse_fanart(root, nfo);
    parse_genres(root, nfo);
    parse_studios(root, nfo);
    p::parse_person_list_into(root, "credits", &mut nfo.credits);
    p::parse_person_list_into(root, "director", &mut nfo.directors);
    parse_crew(root, nfo);
    parse_tags(root, nfo);
    parse_actors(root, nfo);
    parse_producers(root, nfo);
    parse_fileinfo(root, nfo);
    parse_trailers(root, nfo);
    parse_showlinks(root, nfo);
    parse_unsupported(root, nfo, KODI_SUPPORTED);
}

fn parse_nextpvr_fields(root: &Element, nfo: &mut MovieNfo) {
    parse_ids_kodi(root, nfo);
    parse_genres(root, nfo);
    // NextPVR: the certification comes in the rating tag (Java
    // parseCertificationInRating — handled separately to avoid clashing with
    // the numeric Kodi ratings).
    if let Some(el) = root.single_child("rating") {
        let value = el.own_text();
        if value.parse::<f32>().is_err() {
            nfo.certification = value;
        }
    }
    parse_unsupported(root, nfo, NEXTPVR_SUPPORTED);
}

const NEXTPVR_SUPPORTED: &[&str] =
    &["title", "description", "rating", "genres", "genre", "lockdata"];

// ── ids ────────────────────────────────────────────────────────────────

/// Movie ids: `<id>`/`<imdb>` (valid IMDB pattern), `<tmdbId>`,
/// `<uniqueid type>`, `<ids>` entry/new-style, `<tmdbCollectionId>`.
fn parse_ids_kodi(root: &Element, nfo: &mut MovieNfo) {
    // id tag & check against imdb pattern
    if let Some(el) = root.single_child("id") {
        let v = el.own_text();
        if p::is_valid_imdb_id(&v) {
            nfo.ids.insert("imdb".into(), v);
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
    // tmdbId tag
    if let Some(el) = root.single_child("tmdbId") {
        if let Some(n) = p::parse_int(&el.own_text()) {
            nfo.ids.insert("tmdb".into(), n.to_string());
        }
    }
    // uniqueid tags
    for el in root.child_elements("uniqueid") {
        let key = el.attr("type");
        let value = el.own_text();
        if !key.is_empty() && !value.is_empty() {
            nfo.ids.insert(key, value);
        }
    }
    // internal id store (old JAXB style: <ids><entry><key/><value/></entry></ids>)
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
        // internal id store (new style: <ids><tmdb>1</tmdb></ids>)
        for entry in ids_el.children() {
            if entry.name == "entry" {
                continue;
            }
            if !entry.own_text().is_empty() {
                nfo.ids.insert(entry.name.clone(), entry.own_text());
            }
        }
    }
    // tmdb collection id
    if let Some(el) = root.single_child("tmdbCollectionId") {
        if let Some(n) = p::parse_int(&el.own_text()) {
            nfo.ids.insert("tmdbset".into(), n.to_string());
        }
    }
}

// ── sets ───────────────────────────────────────────────────────────────

fn parse_sets(root: &Element, nfo: &mut MovieNfo) {
    // old mp style: <sets><set order="1">name</set></sets>
    if let Some(sets_el) = root.single_child("sets") {
        for child in sets_el.child_elements("set") {
            if !child.own_text().is_empty() {
                nfo.sets.push(p::NfoSet { name: child.own_text(), ..Default::default() });
            }
        }
        return;
    }
    // <set> variants
    for child in root.child_elements("set") {
        if child.has_children() {
            // new kodi style: <set><name>..</name><overview>..</overview></set>
            let mut set = p::NfoSet::default();
            if let Some(v) = child.attr("tmdbcolid").as_str().parse::<i64>().ok() {
                set.tmdb_id = v;
            }
            for set_child in child.children() {
                match set_child.name.as_str() {
                    "name" | "setname" => set.name = set_child.own_text(),
                    "overview" | "setdescription" => set.overview = set_child.whole_text(),
                    _ => {}
                }
            }
            if !set.name.is_empty() {
                nfo.sets.push(set);
            }
        } else if !child.own_text().is_empty() {
            // old kodi/xbmc or new mediaportal style or emby style
            let mut set = p::NfoSet::default();
            set.name = child.own_text();
            if let Some(v) = child.attr("tmdbcolid").as_str().parse::<i64>().ok() {
                set.tmdb_id = v;
            }
            nfo.sets.push(set);
        }
    }
    // Jellyfin style: <collectionnumber>123</collectionnumber>
    if let Some(el) = root.single_child("collectionnumber") {
        let mut set = p::NfoSet::default();
        set.tmdb_id = p::parse_int(&el.own_text()).unwrap_or(0);
        nfo.sets.push(set);
    }
}

// ── artwork ────────────────────────────────────────────────────────────

fn parse_thumbs(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("thumb") {
        let aspect = el.attr("aspect");
        let url = el.own_text();
        if url.is_empty() || !p::is_url(&url) {
            continue;
        }
        if aspect.is_empty() {
            nfo.posters.push(url);
        } else {
            match aspect.as_str() {
                "poster" => nfo.posters.push(url),
                "banner" => nfo.banners.push(url),
                "clearart" => nfo.cleararts.push(url),
                "clearlogo" => nfo.clearlogos.push(url),
                "discart" => nfo.discarts.push(url),
                "landscape" => nfo.thumbs.push(url),
                "keyart" => nfo.keyarts.push(url),
                "squareart" => nfo.squarearts.push(url),
                "logo" => nfo.logos.push(url),
                _ => {}
            }
        }
    }
}

fn parse_fanart(root: &Element, nfo: &mut MovieNfo) {
    let Some(fanart) = root.single_child("fanart") else {
        return;
    };
    let prefix = fanart.attr("url");
    let thumb = fanart.child_elements("thumb");
    // thumb children available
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

fn parse_genres(root: &Element, nfo: &mut MovieNfo) {
    let elements: Vec<&Element> = if let Some(genres_el) = root.single_child("genres") {
        genres_el.child_elements("genre")
    } else {
        root.child_elements("genre")
    };
    for genre in elements {
        if genre.own_text().is_empty() {
            continue;
        }
        // old style - single tag with delimiter
        for sp in p::split_list(&genre.own_text()) {
            nfo.genres.push(sp.trim().to_string());
        }
    }
}

fn parse_studios(root: &Element, nfo: &mut MovieNfo) {
    let elements = root.child_elements("studio");
    if elements.len() == 1 {
        nfo.studios = p::split_comma_or_slash(&elements[0].own_text());
    } else {
        for el in elements {
            if !el.own_text().is_empty() {
                nfo.studios.push(el.own_text());
            }
        }
    }
    // country
    let countries = root.child_elements("country");
    if countries.len() == 1 {
        nfo.countries = p::split_list(&countries[0].own_text());
    } else {
        for el in countries {
            if !el.own_text().is_empty() {
                nfo.countries.push(el.own_text());
            }
        }
    }
}

fn parse_crew(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("crew") {
        if let Some(member) = p::parse_crew_member(el) {
            nfo.crew.push(member);
        }
    }
}

fn parse_tags(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("tag") {
        if !el.own_text().is_empty() {
            nfo.tags.push(el.own_text());
        }
    }
}

fn parse_actors(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("actor") {
        if let Some(actor) = p::parse_actor(el) {
            nfo.actors.push(actor);
        }
    }
}

fn parse_producers(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("producer") {
        let mut person = p::NfoPerson::default();
        for child in el.children() {
            match child.name.as_str() {
                "name" => person.name = child.own_text(),
                "role" => person.role = child.own_text(),
                "thumb" => person.thumb = child.own_text(),
                _ => {}
            }
        }
        if !person.name.is_empty() {
            nfo.producers.push(person);
        }
    }
}

// ── fileinfo ───────────────────────────────────────────────────────────

fn parse_fileinfo(root: &Element, nfo: &mut MovieNfo) {
    let Some(fileinfo) = root.single_child("fileinfo") else {
        return;
    };
    let Some(streamdetails) = fileinfo.single_child("streamdetails") else {
        return;
    };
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

// ── trailers / showlinks ───────────────────────────────────────────────

fn parse_trailers(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("trailer") {
        if let Some(url) = p::normalize_trailer_movie(&el.own_text()) {
            nfo.trailers.push(url);
        }
    }
}

fn parse_showlinks(root: &Element, nfo: &mut MovieNfo) {
    for el in root.child_elements("showlink") {
        nfo.showlinks.push(el.own_text());
    }
}

impl MovieNfo {
    /// Map the parsed NFO onto a core `Movie`, storing every parsed field.
    pub fn to_core_movie(&self) -> Movie {
        let mut movie = Movie::new();
        movie.title = self.title.clone();
        if !self.originaltitle.is_empty() {
            movie.original_title = Some(self.originaltitle.clone());
        }
        movie.sort_title = self.sorttitle.clone();
        if !self.english_title.is_empty() {
            movie.english_title = Some(self.english_title.clone());
        }
        if self.year > -1 {
            movie.year = Some(self.year);
        }
        movie.top250 = self.top250 as i32;
        movie.plot = (!self.plot.is_empty()).then(|| self.plot.clone());
        movie.outline = (!self.outline.is_empty()).then(|| self.outline.clone());
        movie.tagline = (!self.tagline.is_empty()).then(|| self.tagline.clone());
        if self.runtime > 0 {
            movie.runtime = Some(self.runtime as u32);
        }
        if !self.certification.is_empty() {
            movie.mpaa = Some(self.certification.clone());
        }
        movie.release_date = self.release_date;
        movie.watched = self.watched;
        movie.play_count = self.playcount.max(0) as u32;
        movie.last_played = self.lastplayed;
        if self.dateadded.is_some() {
            movie.date_added = self.dateadded.unwrap();
        }
        if !self.languages.is_empty() {
            movie.language = Some(self.languages.clone());
        }
        if !self.source.is_empty() {
            movie.source = Some(self.source.clone());
        }
        if !self.edition.is_empty() {
            movie.edition = Some(self.edition.clone());
        }
        if !self.original_filename.is_empty() {
            movie.original_filename = Some(self.original_filename.clone());
        }
        if !self.user_note.is_empty() {
            movie.note = Some(self.user_note.clone());
        }
        movie.locked = self.tmm_locked;
        movie.showlinks = self.showlinks.clone();

        // ids
        let mut ids = MediaIds::default();
        for (k, v) in &self.ids {
            let v = v.trim();
            match k.as_str() {
                "imdb" | "imdbid" => {
                    ids.imdb_id = Some(v.to_string());
                }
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
                "tmdbset" => {
                    if let Some(n) = v.parse::<i64>().ok() {
                        movie.set_tmdb_id = Some(n);
                    }
                }
                _ => {
                    ids.extra.insert(k.clone(), v.to_string());
                }
            }
        }
        movie.ids = ids;

        // ratings
        for (source, r) in &self.ratings {
            movie.ratings.push(Rating {
                source: source.clone(),
                value: r.rating,
                votes: (r.votes.max(0) as u32).try_into().ok(),
                user: source == "user",
                max_value: r.max_value,
            });
        }

        // sets (best set = the one with a TMDB collection id, else first)
        let best_set = self
            .sets
            .iter()
            .find(|s| s.tmdb_id > 0)
            .or_else(|| self.sets.first());
        if let Some(set) = best_set {
            if !set.name.is_empty() {
                movie.set = Some(set.name.clone());
            }
            if set.tmdb_id > 0 {
                movie.set_tmdb_id = Some(set.tmdb_id);
            }
        }

        // genres / countries / studio
        movie.genres = self.genres.clone();
        movie.countries = self.countries.clone();
        if !self.studios.is_empty() {
            movie.studio = Some(self.studios.join(" / "));
        }
        movie.tags = self.tags.clone();

        // people
        for actor in &self.actors {
            movie.actors.push(to_core_person(actor, PersonType::Actor));
        }
        if !self.crew.is_empty() {
            for member in &self.crew {
                let ptype = person_type_from_string(&member.type_);
                movie.crew.push(to_core_person(member, ptype));
            }
        } else {
            for producer in &self.producers {
                movie.crew.push(to_core_person(producer, PersonType::Producer));
            }
            for director in &self.directors {
                let mut person = to_core_person(director, PersonType::Director);
                if person.role.is_none() {
                    person.role = Some("Director".into());
                }
                movie.crew.push(person.clone());
                movie.directors.push(person);
            }
            for writer in &self.credits {
                let mut person = to_core_person(writer, PersonType::Writer);
                if person.role.is_none() {
                    person.role = Some("Writer".into());
                }
                movie.crew.push(person.clone());
                movie.writers.push(person);
            }
        }

        // artwork
        for url in &self.posters {
            movie.artwork.push(Artwork { kind: ArtworkKind::Poster, url: url.clone() });
        }
        for url in &self.banners {
            movie.artwork.push(Artwork { kind: ArtworkKind::Banner, url: url.clone() });
        }
        for url in &self.cleararts {
            movie.artwork.push(Artwork { kind: ArtworkKind::Clearart, url: url.clone() });
        }
        for url in &self.clearlogos {
            movie.artwork.push(Artwork { kind: ArtworkKind::Clearlogo, url: url.clone() });
        }
        for url in &self.discarts {
            movie.artwork.push(Artwork { kind: ArtworkKind::Disc, url: url.clone() });
        }
        for url in &self.thumbs {
            movie.artwork.push(Artwork { kind: ArtworkKind::Thumb, url: url.clone() });
        }
        for url in &self.keyarts {
            movie.artwork.push(Artwork { kind: ArtworkKind::Keyart, url: url.clone() });
        }
        for url in &self.logos {
            movie.artwork.push(Artwork { kind: ArtworkKind::Logo, url: url.clone() });
        }
        for url in &self.squarearts {
            movie.artwork.push(Artwork { kind: ArtworkKind::Squareart, url: url.clone() });
        }
        for url in &self.fanarts {
            movie.artwork.push(Artwork { kind: ArtworkKind::Fanart, url: url.clone() });
        }

        // trailers
        for url in &self.trailers {
            movie.trailers.push(Trailer {
                url: url.clone(),
                name: Some("fromNFO".into()),
                provider: Some("from NFO".into()),
                quality: Some("unknown".into()),
                in_nfo: true,
            });
        }

        movie
    }
}

fn to_core_person(p: &p::NfoPerson, ptype: PersonType) -> Person {
    let mut person = Person::new(p.name.clone());
    person.role = (!p.role.is_empty()).then(|| p.role.clone());
    person.person_type = ptype;
    person.thumb_url = (!p.thumb.is_empty()).then(|| p.thumb.clone());
    person.profile_url = (!p.profile.is_empty()).then(|| p.profile.clone());
    person.tmdb_id = p.tmdb_id.trim().parse::<i64>().ok().filter(|n| *n > 0);
    person.imdb_id = (!p.imdb_id.is_empty()).then(|| p.imdb_id.clone());
    person.tvdb_id = p.tvdb_id.trim().parse::<i64>().ok().filter(|n| *n > 0);
    person
}

fn person_type_from_string(s: &str) -> PersonType {
    let lower = s.to_lowercase();
    if lower.contains("director") {
        PersonType::Director
    } else if lower.contains("writer") {
        PersonType::Writer
    } else if lower.contains("producer") {
        PersonType::Producer
    } else if lower.contains("actor") || lower.contains("cast") {
        PersonType::Actor
    } else if lower.contains("guest") {
        PersonType::Guest
    } else {
        PersonType::Crew
    }
}
